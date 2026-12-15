//! CI: statuses per repository, commit and context. When a commit becomes a
//! branch's or a pull request's head, each context of the repository's checks
//! is pending at once, then passes or fails after a drawn latency, or never
//! reports, by the repository's chances; or, where a cue is configured, as the
//! commit's file content or message says (skein/docs/design/testing/fakes/forge.md,
//! 2.3). Pull-file and declared cues start a new run when a push head becomes a pull
//! head, binding its number; other CI runs once per commit and repository. A
//! context that reported may be run again once, by the repository's chance:
//! pending again at once, then a verdict drawn again, so a head's CI can
//! move after it settled. Users with write permission report statuses of
//! their own. An optional sequence starts each job only after its predecessor
//! ends, drawing its own latency (skein/docs/design/testing/fakes/forge-ci-sequences.md, 1).
//!
//! As on Forgejo, a status is the commit's, and moves no pull request's
//! updated time, unless the configuration says otherwise.

use alloc::boxed::Box;

use skein_lib::bytes::{copy_of, find};
use skein_lib::{Duration, Env, Id, List, Map, Time, usize_of};

use crate::api::{Answer, Check, Checks, Cue, Ended, Error, JobWait, Permission, What};
use crate::domain::{self, Alarm, Config, Domain};
use crate::faults;
use crate::fell::Fault;
use crate::hooks::Hook;
use crate::observe::Observation;
use crate::store::{Repository, Status, fits};

/// Validate the sequence at admission without changing the parallel policy.
pub(crate) fn validate_sequence(checks: &Checks, limits: &crate::Limits) -> Result<(), Error> {
    let Some(sequence) = &checks.sequence else {
        return if checks.head_pace.is_empty() { Ok(()) } else { Err(Error::Refused) };
    };
    if checks.head_pace.len() > usize_of(crate::api::HEAD_PACES) {
        return Err(Error::TooLarge);
    }
    for (index, rule) in checks.head_pace.iter().enumerate() {
        fits(&rule.path, limits.name_bytes)?;
        if !valid_range(rule.min, rule.max) {
            return Err(Error::Refused);
        }
        for previous in checks.head_pace.iter().take(index) {
            if previous.path == rule.path {
                return Err(Error::Refused);
            }
        }
    }
    crate::store::fit_names(&checks.contexts, limits.contexts, limits)?;
    if sequence.len() != checks.contexts.len() || checks.reruns != 0 || checks.latency_min > checks.latency_max {
        return Err(Error::Refused);
    }
    for (index, range) in sequence.iter().enumerate() {
        let (min, max) = range.unwrap_or((checks.latency_min, checks.latency_max));
        if !valid_range(min, max) {
            return Err(Error::Refused);
        }
        let name = checks.contexts.get(index).expect("one range per context");
        for previous in checks.contexts.iter().take(index) {
            if previous == name {
                return Err(Error::Refused);
            }
        }
    }
    Ok(())
}

fn valid_range(min: Duration, max: Duration) -> bool {
    min <= max && max <= Duration::from_secs(60)
}

/// CI starts on `commit`, which became a head in the repository `id`, unless
/// it ran on it already with the same pull binding.
pub(crate) fn start(domain: &mut Domain, env: &Env<Config>, id: Id<Repository>, commit: u64, user: u64) {
    let limits = &env.limits.limits;
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    let pull = repository.heads(commit).as_slice().first().copied();
    let sequenced = repository.checks.sequence.is_some();
    let Some(first) = repository.checks.contexts.first() else {
        return;
    };
    if let Some(statuses) = repository.statuses.get(&commit)
        && statuses.contains_key(&**first)
    {
        let changed = match repository.runs.get(&commit) {
            Some(run) => run.pull != pull,
            None => false,
        };
        let mut templated = false;
        for context in &repository.checks.contexts {
            match cue(&repository.checks, context) {
                Some(Cue::PullFile { .. } | Cue::Declared { .. }) => templated = true,
                Some(Cue::File { .. } | Cue::Message { .. } | Cue::Tests { .. }) | None => {}
            }
        }
        if !changed || !templated {
            return;
        }
    }
    if let Some(statuses) = repository.statuses.get(&commit) {
        if sequenced {
            let mut needed = 0u32;
            for name in &repository.checks.contexts {
                if !statuses.contains_key(&**name) {
                    needed = needed.saturating_add(1);
                }
            }
            // Never install a sequence that cannot publish every pending status.
            if needed > statuses.capacity().saturating_sub(statuses.len()) {
                domain.tally.unreported = domain.tally.unreported.saturating_add(1);
                return;
            }
        }
    } else {
        if !room(domain, id) {
            domain.tally.unreported = domain.tally.unreported.saturating_add(1);
            return;
        }
        let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
        repository.statuses.insert(commit, Map::with_capacity(limits.contexts)).expect("room was made");
    }
    let at = domain::clock(env).max(domain.floor);
    crate::actions::start(domain, id, commit, user, pull, at);
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    let contexts = u32::try_from(repository.checks.contexts.len()).expect("contexts within the limits");
    for context in 0..contexts {
        domain.timers.cancel(Alarm::Check { repository: id, commit, context });
        domain.timers.cancel(Alarm::Rerun { repository: id, commit, context });
        let Some(name) = name(domain, id, context) else {
            break;
        };
        let repository = domain.repositories.get(id).expect("CI repository");
        let pending = job_status(repository, commit, &name, Check::Pending, env.limits.ci, at);
        if !set(domain, id, commit, &name, pending) {
            domain.tally.unreported = domain.tally.unreported.saturating_add(1);
            return;
        }
        reported(domain, env, id, commit, name, Check::Pending, Reporter::Pending);
        if !sequenced {
            schedule(domain, env, id, commit, context, true);
        }
    }
    if sequenced {
        schedule(domain, env, id, commit, 0, true);
    }
}

/// Cancel a commit's in-flight CI, leaving completed jobs alone (testing/fakes/forge.md, 2.3).
pub(crate) fn cancel(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    commit: u64,
) -> Result<Answer, Error> {
    let repository = domain.repositories.get_mut(id).expect("CI repository");
    let kept = repository.runs.get_mut(&commit).expect("CI run");
    if kept.run.state == crate::api::RunState::Completed {
        return Err(Error::Refused);
    }
    let mut cancelled = List::with_capacity(kept.jobs.len());
    for job in kept.jobs.iter_mut() {
        domain.timers.cancel(Alarm::Check { repository: id, commit, context: job.index });
        domain.timers.cancel(Alarm::Rerun { repository: id, commit, context: job.index });
        if job.state == crate::api::RunState::Completed {
            continue;
        }
        job.state = crate::api::RunState::Completed;
        job.conclusion = Some(crate::api::Conclusion::Cancelled);
        job.wait = None;
        cancelled.push(copy_of(&job.name)).expect("one cancelled context per job");
    }
    kept.run.cancelled_by = Some(user);
    crate::actions::complete(kept);
    let mut remaining = cancelled.len();
    for context in cancelled.into_boxed() {
        remaining = remaining.checked_sub(1).expect("one cancelled job reported");
        let repository = domain.repositories.get_mut(id).expect("CI repository");
        let status = repository.statuses.get_mut(&commit).expect("CI statuses").get_mut(&context).expect("CI context");
        status.state = Check::Failed;
        status.at = domain::clock(env).max(domain.floor);
        status.description = copy_of(b"CI cancelled");
        status.rerun = true;
        reported(domain, env, id, commit, context, Check::Failed, Reporter::Job { last_in_batch: remaining == 0 });
    }
    crate::queue::verdict(domain, env, id, commit);
    Ok(Answer::Done)
}

/// A check's timer: CI reports the context `context` on `commit`, as cued
/// by the commit's file content or message, or by chance.
pub(crate) fn report(domain: &mut Domain, env: &Env<Config>, id: Id<Repository>, commit: u64, context: u32) {
    let Some(name) = name(domain, id, context) else {
        unreachable!("a check's context is one of its repository's");
    };
    let repository = domain.repositories.get(id).expect("a CI repository");
    let kept = repository.runs.get(&commit).expect("a CI run");
    if kept.jobs.get(context).expect("a CI job").wait == Some(JobWait::Runner) {
        let phases = phases(domain, commit, cue(&repository.checks, &name), &env.limits.limits);
        run_phase(domain, env, id, commit, context, phases.run, true);
        return;
    }
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    let pull = repository.runs.get(&commit).expect("a CI run").pull;
    let checks = &repository.checks;
    let state = match cue(checks, &name) {
        Some(Cue::Declared { path }) => declared(domain, commit, &name, path, pull, &env.limits.limits).0,
        Some(Cue::PullFile { path, no_pull, .. }) => pull_file(domain, commit, path, pull, *no_pull),
        Some(Cue::Tests { path }) => {
            let object = domain.object(commit).expect("CI commit");
            match object.tree.get(&**path) {
                Some(bytes) => {
                    if crate::reports::lines(bytes, &env.limits.limits).expect("bounded cue").is_empty() {
                        Check::Passed
                    } else {
                        Check::Failed
                    }
                }
                None => Check::Passed,
            }
        }
        Some(Cue::File { path, green }) => {
            let tree = &domain.commits.get(&commit).expect("a commit of the store").tree;
            let green = match tree.get(&**path) {
                Some(file) => find(file, green).is_some(),
                None => false,
            };
            if green { Check::Passed } else { Check::Failed }
        }
        Some(Cue::Message { fail }) => {
            let message = &domain.commits.get(&commit).expect("a commit of the store").message;
            if find(message, fail).is_some() { Check::Failed } else { Check::Passed }
        }
        None => {
            let passes = checks.passes;
            if domain.rng.chance(passes) { Check::Passed } else { Check::Failed }
        }
    };
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    let reruns = repository.checks.reruns;
    let (min, max) = (repository.checks.latency_min, repository.checks.latency_max);
    let sequenced = repository.checks.sequence.is_some();
    let rerun = match repository.statuses.get(&commit) {
        Some(statuses) => match statuses.get(&*name) {
            Some(status) => status.rerun,
            None => false,
        },
        None => false,
    };
    let at = domain::clock(env).max(domain.floor);
    let mut status = job_status(repository, commit, &name, state, env.limits.ci, at);
    status.rerun = rerun;
    let repository = domain.repositories.get_mut(id).expect("a CI repository");
    crate::actions::verdict(repository, commit, context, state);
    let kept = set(domain, id, commit, &name, status);
    assert!(kept, "a pending status is replaced");
    domain.tally.verdicts = domain.tally.verdicts.saturating_add(1);
    reported(domain, env, id, commit, name, state, Reporter::Job { last_in_batch: true });
    if sequenced {
        let next = context.checked_add(1).expect("one more than a bounded context");
        let repository = domain.repositories.get(id).expect("CI repository");
        let kept = repository.runs.get(&commit).expect("CI run");
        if let Some(job) = kept.jobs.get(next)
            && job.wait == Some(JobWait::Needs)
        {
            schedule(domain, env, id, commit, next, true);
        }
    } else if !rerun && domain.rng.chance(reruns) {
        let run = domain.repositories.get(id).expect("CI repository").runs.get(&commit).expect("CI run").run.id;
        domain.ci_fell(env.now, Fault::Rerun, id, commit, run);
        let span = faults::draw(domain, min, max);
        let alarm = Alarm::Rerun { repository: id, commit, context };
        domain.timers.arm(alarm, env.now.saturating_add(span)).expect("a timer per context of a commit with statuses");
    }
    crate::queue::verdict(domain, env, id, commit);
}

/// A re-run's timer: CI runs the context `context` on `commit` again, once:
/// pending at once, and a verdict after a drawn latency.
pub(crate) fn rerun(domain: &mut Domain, env: &Env<Config>, id: Id<Repository>, commit: u64, context: u32) {
    let Some(name) = name(domain, id, context) else {
        unreachable!("a re-run's context is one of its repository's");
    };
    crate::actions::rerun(domain, id, commit, context);
    let mut pending = Status {
        state: Check::Pending,
        author: env.limits.ci,
        at: domain::clock(env).max(domain.floor),
        rerun: true,
        description: copy_of(b"CI pending"),
        link: Box::new([]),
        job: crate::actions::ci_reference(domain.repositories.get(id).expect("CI repository"), commit, &name),
    };
    pending.link = crate::actions::link(domain.repositories.get(id).expect("CI repository"), commit, &name);
    let kept = set(domain, id, commit, &name, pending);
    assert!(kept, "a context reported is replaced");
    reported(domain, env, id, commit, name, Check::Pending, Reporter::Pending);
    schedule(domain, env, id, commit, context, false);
}

fn range(domain: &Domain, checks: &Checks, commit: u64, context: u32) -> (Duration, Duration) {
    if !checks.head_pace.is_empty() {
        let head = domain.object(commit).expect("CI commit");
        if let Some(parent) = head.merge_parent.or(head.parent) {
            let parent = domain.object(parent).expect("CI commit's parent");
            for rule in &checks.head_pace {
                if head.tree.get(&*rule.path) != parent.tree.get(&*rule.path) {
                    return (rule.min, rule.max);
                }
            }
        }
    }
    let inherited = (checks.latency_min, checks.latency_max);
    match &checks.sequence {
        Some(sequence) => sequence.get(usize_of(context)).expect("one range per context").unwrap_or(inherited),
        None => inherited,
    }
}

/// Arms the wait or run phase. Parallel starts and reruns keep their draws.
fn schedule(domain: &mut Domain, env: &Env<Config>, id: Id<Repository>, commit: u64, context: u32, silence: bool) {
    let repository = domain.repositories.get(id).expect("a CI repository");
    let name = repository.checks.contexts.get(usize_of(context)).expect("a CI context");
    let phases = phases(domain, commit, cue(&repository.checks, name), &env.limits.limits);
    if phases.wait == Duration::ZERO {
        run_phase(domain, env, id, commit, context, phases.run, silence);
    } else {
        waiting(domain, id, commit, context, Some(JobWait::Runner));
        arm(domain, env, id, commit, context, phases.wait);
    }
}

fn run_phase(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    commit: u64,
    context: u32,
    run: Option<Duration>,
    silence: bool,
) {
    let repository = domain.repositories.get(id).expect("CI repository");
    let silent = repository.checks.silent;
    waiting(domain, id, commit, context, None);
    if silence && domain.rng.chance(silent) {
        domain.tally.silent = domain.tally.silent.saturating_add(1);
        let run = domain.repositories.get(id).expect("CI repository").runs.get(&commit).expect("CI run").run.id;
        domain.ci_fell(env.now, Fault::Silent, id, commit, run);
        return;
    }
    let span = match run {
        Some(span) => span,
        None => {
            let repository = domain.repositories.get(id).expect("CI repository");
            let (min, max) = range(domain, &repository.checks, commit, context);
            faults::draw(domain, min, max)
        }
    };
    arm(domain, env, id, commit, context, span);
}

pub(crate) fn arm(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    commit: u64,
    context: u32,
    span: Duration,
) {
    domain
        .timers
        .arm(Alarm::Check { repository: id, commit, context }, env.now.saturating_add(span))
        .expect("a timer per CI job");
}

pub(crate) fn waiting(domain: &mut Domain, id: Id<Repository>, commit: u64, context: u32, wait: Option<JobWait>) {
    let repository = domain.repositories.get_mut(id).expect("a CI repository");
    let kept = repository.runs.get_mut(&commit).expect("a CI run");
    kept.jobs.get_mut(context).expect("a CI job").wait = wait;
    crate::actions::complete(kept);
}

/// Reports `state` of `context` on `commit`, as `user`.
#[expect(clippy::too_many_arguments, reason = "a status carries the caller, context, verdict and text")]
pub(crate) fn status(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    user: u64,
    commit: u64,
    context: Box<[u8]>,
    state: Check,
    description: Box<[u8]>,
    link: Box<[u8]>,
) -> Result<Answer, Error> {
    let limits = &env.limits.limits;
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    repository.require(user, Permission::Write)?;
    fits(&context, limits.name_bytes)?;
    fits(&description, limits.body_bytes)?;
    fits(&link, limits.body_bytes.max(limits.name_bytes.saturating_add(51)))?;
    if !repository.has.contains(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    if !repository.statuses.contains_key(&commit) {
        if !room(domain, id) {
            return Err(Error::Full);
        }
        let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
        repository.statuses.insert(commit, Map::with_capacity(limits.contexts)).expect("room was made");
    }
    if !set(
        domain,
        id,
        commit,
        &context,
        Status {
            state,
            author: user,
            at: domain::clock(env).max(domain.floor),
            rerun: true,
            description,
            link,
            job: None,
        },
    ) {
        return Err(Error::Full);
    }
    reported(domain, env, id, commit, context, state, Reporter::Status(user));
    crate::queue::verdict(domain, env, id, commit);
    Ok(Answer::Done)
}

/// Whether the repository `id` has room for the statuses of one more
/// commit, making it if it must by forgetting those of the oldest commit
/// that is no longer any branch's head or any open pull request's, and its
/// pending checks with them. Forgejo keeps every status; a fake that keeps
/// a bounded number forgets only what no head shows.
pub(crate) fn room(domain: &mut Domain, id: Id<Repository>) -> bool {
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    if repository.statuses.len() < repository.statuses.capacity() {
        return true;
    }
    let mut stale = None;
    for (&commit, _) in &repository.statuses {
        if !repository.is_head(commit) {
            stale = Some(commit);
            break;
        }
    }
    let Some(commit) = stale else {
        return false;
    };
    let contexts = u32::try_from(repository.checks.contexts.len()).expect("contexts within the limits");
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    repository.statuses.remove(&commit);
    repository.runs.remove(&commit);
    for context in 0..contexts {
        domain.timers.cancel(Alarm::Check { repository: id, commit, context });
        domain.timers.cancel(Alarm::Rerun { repository: id, commit, context });
    }
    domain.tally.forgotten = domain.tally.forgotten.saturating_add(1);
    true
}

/// The name of the context `context` of the repository's checks.
fn name(domain: &Domain, id: Id<Repository>, context: u32) -> Option<Box<[u8]>> {
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    let index = usize::try_from(context).ok()?;
    Some(copy_of(repository.checks.contexts.get(index)?))
}

/// Sets the status of `context` on `commit`, which has statuses, or says
/// there is no room for it.
pub(crate) fn set(domain: &mut Domain, id: Id<Repository>, commit: u64, context: &[u8], status: Status) -> bool {
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    let statuses = repository.statuses.get_mut(&commit).expect("a commit with statuses");
    if let Some(kept) = statuses.get_mut(context) {
        *kept = status;
        return true;
    }
    statuses.insert(copy_of(context), status).is_ok()
}

enum Reporter {
    Job { last_in_batch: bool },
    Pending,
    Status(u64),
}

/// `context` on `commit` became `state`: observed and heard. Where the
/// configuration says so (Forgejo does not), the open pull requests whose
/// head it is are updated.
fn reported(
    domain: &mut Domain,
    env: &Env<Config>,
    id: Id<Repository>,
    commit: u64,
    context: Box<[u8]>,
    state: Check,
    reporter: Reporter,
) {
    let by = match reporter {
        Reporter::Job { .. } | Reporter::Pending => env.limits.ci,
        Reporter::Status(user) => user,
    };
    let repository = domain.repositories.get_mut(id).expect("a repository of the forge");
    if env.limits.status_updates {
        let heads = repository.heads(commit);
        for &number in &heads {
            repository.touch(number, domain::clock(env).max(domain.floor));
        }
    }
    let job = crate::actions::reference(repository, commit, &context);
    let observation = Observation::Reported { repository: copy_of(&repository.name), commit, context, state, by };
    if let Reporter::Job { last_in_batch } = reporter
        && let Some(job) = job
    {
        let suite_completed = last_in_batch && crate::actions::suite_idle(repository, commit);
        domain::changed(domain, env, id, observation, Hook::job(Ended { job, commit, state, suite_completed }, by));
    } else {
        domain.observations.push(observation);
    }
}

/// The status of a commit CI job, including its link and attempt.
pub(crate) fn job_status(
    repository: &Repository,
    commit: u64,
    context: &[u8],
    state: Check,
    author: u64,
    at: Time,
) -> Status {
    Status {
        state,
        author,
        at,
        rerun: false,
        description: description(state),
        link: crate::actions::link(repository, commit, context),
        job: crate::actions::ci_reference(repository, commit, context),
    }
}

pub(crate) fn description(state: Check) -> Box<[u8]> {
    copy_of(match state {
        Check::Pending => b"CI pending",
        Check::Skipped => b"CI skipped",
        Check::Passed => b"CI passed",
        Check::Failed => b"CI failed",
    })
}

/// A context inherits the repository cue only when it names none.
pub(crate) fn cue<'a>(checks: &'a Checks, context: &[u8]) -> Option<&'a Cue> {
    for entry in &checks.cues {
        if *entry.context == *context {
            return Some(&entry.cue);
        }
    }
    checks.cue.as_ref()
}

/// The maximum expanded length, including a full u64 pull number.
pub(crate) fn template_bound(bytes: &[u8]) -> u32 {
    let mut rest = bytes;
    let mut size = u32::try_from(bytes.len()).expect("bounded template");
    while let Some(index) = find(rest, b"{pull}") {
        size = size.checked_add(14).expect("bounded template expansion");
        rest = rest.get(index.checked_add(6).expect("template offset")..).expect("matched template");
    }
    size
}

pub(crate) fn template(bytes: &[u8], pull: Option<u64>) -> Box<[u8]> {
    let Some(number) = pull else { return copy_of(bytes) };
    let mut out = List::with_capacity(template_bound(bytes));
    let mut rest = bytes;
    while let Some(index) = find(rest, b"{pull}") {
        for &byte in rest.get(..index).expect("matched prefix") {
            out.push(byte).expect("expanded template capacity");
        }
        for &byte in skein_lib::Decimal::of(number).as_bytes() {
            out.push(byte).expect("expanded template capacity");
        }
        rest = rest.get(index.checked_add(6).expect("template offset")..).expect("matched template");
    }
    for &byte in rest {
        out.push(byte).expect("expanded template capacity");
    }
    out.into_boxed()
}

/// Resolves a head's declaration to its Actions failure cue.
pub(crate) fn effective(
    domain: &Domain,
    commit: u64,
    context: &[u8],
    cue: Option<&Cue>,
    pull: Option<u64>,
    limits: &crate::Limits,
) -> Option<Cue> {
    match cue {
        Some(Cue::Declared { path }) => declared(domain, commit, context, path, pull, limits).1,
        Some(Cue::PullFile { .. } | Cue::File { .. } | Cue::Message { .. } | Cue::Tests { .. }) => cue.cloned(),
        None => None,
    }
}

pub(crate) fn declared(
    domain: &Domain,
    commit: u64,
    context: &[u8],
    path: &[u8],
    pull: Option<u64>,
    limits: &crate::Limits,
) -> (Check, Option<Cue>) {
    let tree = &domain.object(commit).expect("CI commit").tree;
    let Some(file) = tree.get(path) else { return (Check::Passed, None) };
    if let Some((_, line)) = declaration(file, limits) {
        if line == b"pass" {
            return (Check::Passed, None);
        }
        if line == b"fail" {
            return (Check::Failed, None);
        }
        if let Some(template) = line.strip_prefix(b"pull-file ")
            && !template.is_empty()
            && template_bound(template) <= limits.name_bytes
        {
            let state = pull_file(domain, commit, template, pull, Check::Skipped);
            return (
                state,
                Some(Cue::PullFile {
                    path: copy_of(template),
                    no_pull: Check::Skipped,
                    step: copy_of(context),
                    log: skein_lib::bytes::concat(&[b"Missing ", template]),
                }),
            );
        }
    }
    (Check::Failed, Some(Cue::Declared { path: copy_of(path) }))
}

/// Declaration phases, read from the immutable commit (testing/fakes/forge.md, 2.3).
pub(crate) struct Phases {
    pub(crate) wait: Duration,
    pub(crate) run: Option<Duration>,
}

pub(crate) fn phases(domain: &Domain, commit: u64, cue: Option<&Cue>, limits: &crate::Limits) -> Phases {
    match cue {
        Some(Cue::Declared { path }) => {
            if let Some(file) = domain.object(commit).expect("CI commit").tree.get(&**path)
                && let Some((phases, _)) = declaration(file, limits)
            {
                return phases;
            }
        }
        Some(Cue::PullFile { .. } | Cue::File { .. } | Cue::Message { .. } | Cue::Tests { .. }) | None => {}
    }
    Phases { wait: Duration::ZERO, run: None }
}

fn declaration<'a>(file: &'a [u8], limits: &crate::Limits) -> Option<(Phases, &'a [u8])> {
    if file.len() > usize_of(limits.content_bytes) {
        return None;
    }
    let end = match find(file, b"\n") {
        Some(end) => end,
        None => file.len(),
    };
    let mut line = file.get(..end).expect("first line");
    let mut phases = Phases { wait: Duration::ZERO, run: None };
    if let Some(rest) = line.strip_prefix(b"wait ") {
        let (span, rest) = phase(rest)?;
        phases.wait = span;
        line = rest;
    }
    if let Some(rest) = line.strip_prefix(b"run ") {
        let (span, rest) = phase(rest)?;
        phases.run = Some(span);
        line = rest;
    }
    if line == b"pass" || line == b"fail" {
        return Some((phases, line));
    }
    if let Some(template) = line.strip_prefix(b"pull-file ")
        && !template.is_empty()
        && template_bound(template) <= limits.name_bytes
    {
        return Some((phases, line));
    }
    None
}

/// A declared span followed by a space and the rest of the line.
pub(crate) fn phase(bytes: &[u8]) -> Option<(Duration, &[u8])> {
    let end = find(bytes, b" ")?;
    let (unit, digits) = bytes.get(..end)?.split_last()?;
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    let mut value = 0_u64;
    for &digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(digit.checked_sub(b'0')?))?;
    }
    let scale = match unit {
        b's' => 1,
        b'm' => 60,
        b'h' => 3600,
        _ => return None,
    };
    let seconds = value.checked_mul(scale)?;
    if seconds > 86400 {
        return None;
    }
    Some((Duration::from_secs(seconds), bytes.get(end.checked_add(1)?..)?))
}

fn pull_file(domain: &Domain, commit: u64, path: &[u8], pull: Option<u64>, no_pull: Check) -> Check {
    match pull {
        Some(number) => {
            let path = template(path, Some(number));
            let tree = &domain.object(commit).expect("CI commit").tree;
            if tree.contains_key(&*path) { Check::Passed } else { Check::Failed }
        }
        None => no_pull,
    }
}
