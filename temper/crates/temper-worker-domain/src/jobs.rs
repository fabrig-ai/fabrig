//! The job capability beside smith and the checkout: routing and translation
//! and temper's own prepare, head, write and trial jobs (temper/docs/design/domain/worker/jobs.md).

pub(crate) mod finish;
mod head;
pub(crate) mod land;
pub(crate) mod output;
mod pre_merge;
mod prepare;
pub mod trial;
pub mod warm;
mod write;

use alloc::boxed::Box;
use jig_domain_host as host;
use jig_domain_link::JobKind;
use skein_lib::{Decimal, Duration, Env, Queue, Time, Token, Writer};

use crate::checkout;
use crate::workspace::{self, Write};
use crate::{Domain, Limits, Request, route, tooling, wire};

/// The engine identity keeps the decoded spec through workspace preparation.
#[derive(Debug)]
pub(crate) struct Spec {
    title: Box<[u8]>,
    own: Option<Own>,
    result: Option<(Box<[u8]>, u8)>,
    ceiling: u32,
    finish: Option<finish::Finish>,
    land: Option<Box<land::Job>>,
    trial: Option<trial::Trial>,
    warm: Option<Box<warm::Job>>,
    deadline: Duration,
    attempt_deadline: Time,
    pre_merge: Option<Box<[u8]>>,
    output: Box<output::Job>,
    value: Option<wire::JobSpec>,
}

impl Spec {
    pub(crate) const fn output_owner(&self) -> Option<Token> {
        self.output.owner()
    }
}

#[derive(Debug)]
enum Own {
    Prepare(Box<prepare::Request>),
    Head(Box<head::Request>),
    Write(Box<checkout::write::Request>),
    PublishWays { base: checkout::git::Commit, branch: Box<[u8]>, request: Box<checkout::write::Request> },
}

/// Bounded by hosted slots and the entering assignment; consumed by the service, never a fact.
#[derive(Debug)]
pub(crate) struct Evidence {
    pub(crate) kind: JobKind,
    pub(crate) why: Option<Box<[u8]>>,
    pub(crate) cut: Option<Box<[u8]>>,
    pub(crate) noted: bool,
    /// A receipt stays beside the hub's retained answer until acknowledgement.
    pub(crate) publication: Option<wire::Publication>,
}

#[expect(clippy::too_many_lines, reason = "admit all job kinds before staging the hub's assignment")]
pub(crate) fn assign(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut job: host::JobAssignment,
    items: Result<wire::Workspace, wire::Undecodable>,
    spec: Result<wire::JobSpec, wire::Undecodable>,
    out: &mut Queue<Request>,
) {
    let (run, attempt) = (job.run, job.attempt);
    if domain.host.is_hosting(run, attempt) {
        return;
    }
    // Unhosted refusals from a preceding entry point no longer own a slot.
    let mut stale = skein_lib::List::with_capacity(domain.job_evidence.capacity());
    for (identity, _) in &domain.job_evidence {
        if !domain.host.is_hosting(identity.0, identity.1) {
            stale.push(*identity).expect("bounded evidence identities");
        }
    }
    for identity in &stale {
        domain.job_evidence.remove(identity);
    }
    domain
        .job_evidence
        .insert((run, attempt), Evidence { kind: job.kind, why: None, cut: None, noted: false, publication: None })
        .expect("hosted slots and the entering assignment bound operator evidence");
    let items = match items {
        Ok(items) => items,
        Err(wire::Undecodable) => return refuse(domain, run, attempt, b"workspace items", env, out),
    };
    if let Err(why) = check_items(job.kind, job.workspace.is_some(), &items, &env.limits) {
        return refuse(domain, run, attempt, why, env, out);
    }
    let Ok(mut spec) = spec else {
        // The wire boundary also decodes the typed requests for finish and write.
        let why: &[u8] = match job.kind {
            tooling::FINISH_KIND => b"finish job spec",
            tooling::LAND_KIND => b"land job spec",
            tooling::TRIAL_KIND => b"trial job spec",
            JobKind(tooling::WARM_KIND) => b"warm job spec or request",
            tooling::WRITE_KIND | tooling::PUBLISH_WAYS_KIND => b"write request",
            JobKind(_) => b"job spec",
        };
        return refuse(domain, run, attempt, why, env, out);
    };
    let warm = if job.kind == JobKind(tooling::WARM_KIND) {
        match warm::stage(&mut spec, &items) {
            Ok(warm) => Some(warm),
            Err(why) => return refuse(domain, run, attempt, why, env, out),
        }
    } else {
        None
    };
    let own = match own_job(job.kind, &mut spec, &items, &env.limits) {
        Ok(own) => own,
        Err(why) => return refuse(domain, run, attempt, why, env, out),
    };
    if crate::assignment::has_prefixes(&items) {
        match &own {
            Some(Own::Prepare(_)) => {}
            Some(Own::Head(_) | Own::Write(_) | Own::PublishWays { .. }) | None => {
                return refuse(domain, run, attempt, b"prefixes require temper prepare", env, out);
            }
        }
    }
    let finish = if job.kind == tooling::FINISH_KIND {
        match finish::admit(&spec, &items) {
            Ok(finish) => Some(finish),
            Err(why) => return refuse(domain, run, attempt, why, env, out),
        }
    } else {
        None
    };
    let land = if job.kind == tooling::LAND_KIND {
        match land::admit(&mut spec, &items, &env.limits) {
            Ok(land) => Some(Box::new(land)),
            Err(why) => return refuse(domain, run, attempt, why, env, out),
        }
    } else {
        None
    };
    let ceiling = items.hook_timeout_max_seconds;
    let trial = match trial::stage(&job, &mut spec, &items) {
        Ok(trial) => trial,
        Err(why) => return refuse(domain, run, attempt, why, env, out),
    };
    if domain.job_specs.len() == domain.job_specs.capacity() {
        refused(domain, run, attempt, host::JobRefusal::Busy, out);
        return;
    }
    if warm.is_some() {
        // Jig reports update failures as Unprepared. Its Prepare will drive the
        // base update directly; none of the repository items go to the cache.
        job.workspace = Some(host::Workspace { workstream: 0, items: Token::new(0) });
    } else if workspace::stage_job(domain, &mut job, items).is_none() {
        refused(domain, run, attempt, host::JobRefusal::Busy, out);
        return;
    }
    let title = commit_title(job.kind, &spec.request);
    let result = match &own {
        Some(Own::Head(_) | Own::Write(_) | Own::PublishWays { .. }) => Some((Box::from(b"".as_slice()), 0)),
        Some(Own::Prepare(_)) | None => None,
    };
    let prior = domain
        .job_specs
        .insert(
            (run, attempt),
            Spec {
                title,
                own,
                result,
                ceiling,
                deadline: job.deadline,
                finish,
                land,
                trial,
                warm,
                pre_merge: None,
                output: Box::new(output::Job::new(env.limits.tooling.output)),
                value: Some(spec),
                attempt_deadline: env.now.saturating_add(job.deadline),
            },
        )
        .expect("one staged spec per hosted slot and the entering assignment");
    assert!(prior.is_none(), "wire retries were dropped");
    route::host_step(domain, env, host::Event::Down(host::LinkDown::AssignJob { job }));
}

fn check_items(kind: JobKind, workspace: bool, items: &wire::Workspace, limits: &Limits) -> Result<(), &'static [u8]> {
    if items.documents.is_some() {
        Err(b"documents require a hosted run")
    } else if items.files.is_some() {
        Err(b"chat files require a hosted run")
    } else if kind != tooling::PUBLISH_WAYS_KIND
        && kind != JobKind(tooling::WARM_KIND)
        && crate::assignment::has_publication(items)
    {
        Err(b"create-only access requires publish ways")
    } else if kind != JobKind(tooling::WARM_KIND) && !items.repositories.is_empty() && !workspace {
        Err(b"workstream")
    } else {
        crate::assignment::check(items, limits)
    }
}

fn own_job(
    kind: JobKind,
    spec: &mut wire::JobSpec,
    items: &wire::Workspace,
    limits: &Limits,
) -> Result<Option<Own>, &'static [u8]> {
    match kind {
        JobKind(1) => {
            if !spec.command.is_empty() {
                return Err(b"prepare command");
            }
            let request = prepare::decode(&spec.request).ok_or(b"prepare request".as_slice())?;
            if !prepare::check(&request, items, limits) {
                return Err(b"prepare items");
            }
            Ok(Some(Own::Prepare(Box::new(request))))
        }
        tooling::HEAD_KIND => {
            if !spec.command.is_empty() {
                return Err(b"head command");
            }
            let request = head::decode(&spec.request).ok_or(b"head request".as_slice())?;
            head::check(items, &request, limits)?;
            Ok(Some(Own::Head(Box::new(request))))
        }
        tooling::WRITE_KIND | tooling::PUBLISH_WAYS_KIND => {
            if !spec.command.is_empty() {
                return Err(b"write command");
            }
            let request = spec.write.take().ok_or(b"write request".as_slice())?;
            if kind == tooling::PUBLISH_WAYS_KIND {
                let (base, branch) = write::publication(items, &request, limits)?;
                return Ok(Some(Own::PublishWays { base, branch, request }));
            }
            write::check(items, &request, limits)?;
            Ok(Some(Own::Write(request)))
        }
        JobKind(_) => Ok(None),
    }
}

fn refuse(domain: &mut Domain, run: Token, attempt: Token, why: &[u8], env: &Env<Limits>, out: &mut Queue<Request>) {
    let most = usize::try_from(env.limits.host.detail_bytes).expect("a u32 fits usize");
    let why = Box::from(why.get(..why.len().min(most)).expect("bounded refusal"));
    refused(domain, run, attempt, host::JobRefusal::Invalid(host::JobInvalid::Start { why }), out);
}

fn refused(domain: &mut Domain, run: Token, attempt: Token, refusal: host::JobRefusal, out: &mut Queue<Request>) {
    let answer = host::JobEnding::Refused(refusal);
    domain.job_evidence.get_mut(&(run, attempt)).expect("the entering assignment keeps its kind").why =
        Some(job_reason(&answer));
    out.push(Request::JobAnswer {
        run,
        attempt,
        answer,
        work: wire::Work {
            unhanded: Box::new([]),
            unhanded_more: 0,
            documents: None,
            landed: Box::new([]),
            saved: None,
            replayed: Box::new([]),
        },
        preparation: None,
        publication: None,
    });
}

pub(crate) fn run(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    kind: JobKind,
    deadline: Duration,
    workspace: Option<Token>,
    out: &mut Queue<Request>,
) {
    if kind == JobKind(tooling::WARM_KIND) {
        return warm::run(domain, env, owner, workspace.expect("the update just settled"));
    }
    let hosting = domain.host.hosting(owner).expect("the hub starts an admitted job");
    let spec = domain.job_specs.get_mut(&(hosting.run, hosting.attempt)).expect("an admitted job has a staged spec");
    let own = spec.own.is_some();
    let ceiling = spec.ceiling;
    let attempt_deadline = spec.attempt_deadline;
    let result = spec.result.take();
    if own && result.is_none() {
        return start_refused(domain, env, owner, b"built-in job result");
    }
    let spec = spec.value.take().expect("a job starts once");
    let Some(workspace) = workspace else {
        return start_refused(domain, env, owner, b"job workspace");
    };
    domain.jobs.insert(owner, workspace).expect("one job per hosted slot");
    if kind == tooling::TRIAL_KIND {
        return trial::run(domain, env, owner, workspace, out);
    }
    if kind == tooling::FINISH_KIND {
        return finish::run(domain, env, owner, workspace, deadline, ceiling, out);
    }
    if kind == tooling::LAND_KIND {
        return land::run(domain, env, owner, workspace, attempt_deadline, out);
    }
    let (directory, _) = workspace::job_directory(domain, workspace);
    let number = Decimal::of(directory.raw());
    let mut path = Writer::new(b"workspaces/".len().checked_add(number.as_bytes().len()).expect("bounded directory"));
    path.put(b"workspaces/").expect("directory prefix");
    path.put(number.as_bytes()).expect("directory token");
    step(
        domain,
        env,
        tooling::Event::Run {
            owner,
            kind,
            spec: tooling::Spec {
                command: spec.command,
                request: spec.request,
                refusal: spec.refusal,
                result: spec.result,
                outdated: spec.outdated,
                hooks: tooling::Hooks::for_kind(kind, ceiling),
            },
            deadline,
            directory: path.finish(),
        },
    );
    if let Some((result, code)) = result {
        step(domain, env, tooling::Event::Prepared { owner, result, code });
    }
}

fn start_refused(domain: &mut Domain, env: &Env<Limits>, owner: Token, why: &[u8]) {
    route::host_step(domain, env, host::Event::Job(host::FromJob::StartRefused { owner, why: Box::from(why) }));
}

pub(crate) fn step(domain: &mut Domain, env: &Env<Limits>, event: tooling::Event) {
    let env = env.with(env.limits.tooling.clone());
    tooling::step(&mut domain.tooling, &env, event, &mut domain.tooling_out);
}

/// The outer owner routes the terminal; the inner owner must name that job.
pub(crate) fn event(domain: &mut Domain, env: &Env<Limits>, owner: Token, event: tooling::Event) {
    let inner = match &event {
        tooling::Event::Run { owner, .. }
        | tooling::Event::Prepared { owner, .. }
        | tooling::Event::Stop { owner }
        | tooling::Event::Written { owner, .. }
        | tooling::Event::Spawned { owner }
        | tooling::Event::Exited { owner, .. }
        | tooling::Event::CheckExited { owner, .. }
        | tooling::Event::TimeCut { owner, .. }
        | tooling::Event::Read { owner, .. }
        | tooling::Event::Gone { owner } => *owner,
    };
    if owner == inner && domain.jobs.contains_key(&owner) {
        match event {
            tooling::Event::Run { .. } | tooling::Event::Prepared { .. } | tooling::Event::Stop { .. } => {}
            tooling::Event::TimeCut { line, .. } => {
                let hosting = domain.host.hosting(owner).expect("an active job has its identity");
                domain.job_evidence.get_mut(&(hosting.run, hosting.attempt)).expect("job evidence").cut = Some(line);
            }
            event @ (tooling::Event::Written { .. }
            | tooling::Event::Spawned { .. }
            | tooling::Event::Exited { .. }
            | tooling::Event::CheckExited { .. }
            | tooling::Event::Read { .. }
            | tooling::Event::Gone { .. }) => step(domain, env, event),
        }
    }
}

pub(crate) fn up(domain: &mut Domain, env: &Env<Limits>, request: tooling::Request, out: &mut Queue<Request>) {
    let event = match request {
        op @ tooling::Request::Spawn { .. } => return spawn(domain, env, op, out),
        op @ (tooling::Request::Write { owner, .. }
        | tooling::Request::Kill { owner }
        | tooling::Request::Read { owner, .. }) => return out.push(Request::Job { owner, op }),
        tooling::Request::Started { owner } => host::FromJob::Started { owner },
        tooling::Request::StartRefused { owner, why } => {
            domain.jobs.remove(&owner);
            host::FromJob::StartRefused { owner, why }
        }
        tooling::Request::Ended { owner, end } => {
            let Some(end) = finish::hook_end(domain, owner, end) else { return };
            let end = match end {
                tooling::End::Checked { .. } => unreachable!("checked ends are for finish jobs"),
                tooling::End::Finished { result, deliver } => finished(domain, env, owner, result, deliver),
                tooling::End::Absent => {
                    let hosting = domain.host.hosting(owner).expect("an absent hook has a job");
                    let kind = domain.job_evidence.get(&(hosting.run, hosting.attempt)).expect("job kind").kind;
                    let workspace = *domain.jobs.get(&owner).expect("discovery has a checkout");
                    let clean_merge = kind == JobKind(3) && !workspace::job_has_conflicts(domain, workspace);
                    let result = if clean_merge {
                        b"{\"settled\":[]}".as_slice()
                    } else {
                        b"{\"settled\":[],\"hook\":\"none\"}".as_slice()
                    };
                    finished(domain, env, owner, result.into(), clean_merge)
                }
                tooling::End::Failed { detail } => host::JobEnd::Failed { detail },
                tooling::End::Deadline => host::JobEnd::Deadline,
            };
            host::FromJob::Ended { owner, end }
        }
        tooling::Request::Gone { owner, detail } => {
            if finish::hook_gone(domain, env, owner, out) {
                return;
            }
            return output::gone(domain, env, owner, detail);
        }
    };
    route::host_step(domain, env, host::Event::Job(event));
}

fn spawn(domain: &mut Domain, env: &Env<Limits>, mut op: tooling::Request, out: &mut Queue<Request>) {
    let tooling::Request::Spawn { owner, program, dir, hooks, .. } = &mut op else {
        unreachable!("called for a job's spawn request");
    };
    let owner = *owner;
    if let Some(workspace) = domain.jobs.get(&owner)
        && let Some(command) = in_directory(program, dir)
        && let Some((repository, hook)) = tooling::hook_path(command)
    {
        let conflict = workspace::job_command_conflict(domain, *workspace, repository, hook);
        if let Some(conflict) = conflict
            && !hooks.find
        {
            let tail = tooling::hook_failure(hook, conflict.why());
            step(domain, env, tooling::Event::Exited { owner, exit: tooling::Exit::NotRun, tail });
            step(domain, env, tooling::Event::Gone { owner });
            return;
        }
        hooks.conflict = conflict;
    }
    out.push(Request::Job { owner, op });
}

fn in_directory<'a>(program: &'a [u8], directory: &[u8]) -> Option<&'a [u8]> {
    program.strip_prefix(directory)?.strip_prefix(b"/")
}

fn finished(domain: &Domain, env: &Env<Limits>, owner: Token, result: Box<[u8]>, deliver: bool) -> host::JobEnd {
    let result = pre_merge::with_note(domain, owner, result);
    if deliver {
        match delivery(domain, owner, env.limits.host.detail_bytes) {
            Ok(delivery) => host::JobEnd::Finished { result, delivery: Some(delivery) },
            Err(detail) => host::JobEnd::Failed { detail },
        }
    } else {
        host::JobEnd::Finished { result, delivery: None }
    }
}

fn delivery(domain: &Domain, owner: Token, detail_bytes: u32) -> Result<Box<[u8]>, Box<[u8]>> {
    let most = usize::try_from(detail_bytes).expect("a u32 fits usize");
    let Some(workspace) = domain.jobs.get(&owner) else {
        let why = b"no unique writable repository: no checkout";
        return Err(Box::from(why.get(..why.len().min(most)).expect("bounded missing checkout detail")));
    };
    if let Some(writable) = workspace::job_directory(domain, *workspace).1 {
        return Ok(writable);
    }
    Err(repository_detail(workspace::job_roots(domain, *workspace), most))
}

fn repository_access(root: &workspace::Root) -> &[u8] {
    if root.writable { b" writable" } else { b" read-only" }
}

fn repositories_more(left: usize) -> Box<[u8]> {
    if left == 0 {
        return Box::new([]);
    }
    let number = Decimal::of(u64::try_from(left).expect("the admitted repository count fits u64"));
    skein_lib::bytes::concat(&[b", and ", number.as_bytes(), b" more"])
}

/// Keep the cause's beginning: the hub keeps the tail of an oversized detail.
fn repository_detail(roots: &[workspace::Root], most: usize) -> Box<[u8]> {
    let prefix = b"no unique writable repository: saw ";
    if most < prefix.len() {
        return Box::from(prefix.get(..most).expect("bounded repository detail prefix"));
    }
    let mut keep = 0;
    let mut size = prefix.len();
    let omitted = repositories_more(roots.len());
    let all_omitted = size.checked_add(omitted.len()).expect("bounded count suffix");
    if all_omitted <= most {
        size = all_omitted;
    }
    let mut length = prefix.len();
    for (index, root) in roots.iter().enumerate() {
        let entries = index.checked_add(1).expect("admitted repository count");
        let left = roots.len().checked_sub(entries).expect("a prefix of the roots");
        let separator = if index == 0 { 0 } else { 2 };
        length = length
            .checked_add(separator)
            .expect("bounded repository separator")
            .checked_add(root.name.len())
            .expect("admitted repository names")
            .checked_add(repository_access(root).len())
            .expect("bounded repository access words");
        let candidate = length.checked_add(repositories_more(left).len()).expect("bounded count suffix");
        if candidate <= most {
            keep = entries;
            size = candidate;
        }
    }
    let mut text = Writer::new(size);
    text.put(prefix).expect("repository detail prefix fits");
    for (index, root) in roots.get(..keep).expect("selected whole roots").iter().enumerate() {
        if index != 0 {
            text.put(b", ").expect("measured repository separator");
        }
        text.put(&root.name).expect("measured repository name");
        text.put(repository_access(root)).expect("measured repository access");
    }
    if size > text.written() {
        let left = roots.len().checked_sub(keep).expect("selected roots are a prefix");
        text.put(&repositories_more(left)).expect("measured omitted repositories");
    }
    text.finish()
}

pub(crate) fn deliver(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: Token, delivery: &[u8]) {
    let (_, writable) = workspace::job_directory(domain, workspace);
    if writable.as_deref() != Some(delivery) {
        route::host_step(
            domain,
            env,
            host::Event::Delivered {
                owner,
                delivery: host::Delivery { outcome: host::DeliveryOutcome::Refused, changed: false, left: workspace },
            },
        );
        return;
    }
    let identity = workspace::job_run(domain, workspace);
    let job = domain.job_specs.get_mut(&identity).expect("job metadata lives through delivery");
    if let Some(land) = &mut job.land {
        let (outcome, left) = match land::delivery(land) {
            land::Delivery::Pushed(commit) => {
                (host::DeliveryOutcome::Delivered, workspace::job_pushed(domain, workspace, commit))
            }
            land::Delivery::Unchanged => (host::DeliveryOutcome::Nothing, workspace),
            land::Delivery::Refused => (host::DeliveryOutcome::Refused, workspace),
        };
        let delivery = host::Delivery { outcome, changed: outcome == host::DeliveryOutcome::Delivered, left };
        route::host_step(domain, env, host::Event::Delivered { owner, delivery });
        return;
    }
    let title = job.title.clone();
    workspace::write(domain, env, owner, workspace, Write::Job { title });
}

/// Close titles name the goal in the canonical request (temper/docs/design/protocol/tooling.md, 4.2).
pub(crate) fn commit_title(kind: JobKind, request: &[u8]) -> Box<[u8]> {
    if kind == JobKind(4)
        && let Some(goal) = close_goal(request)
    {
        return skein_lib::bytes::concat(&[b"Settle goal ", goal, b"'s status"]);
    }
    let number = Decimal::of(u64::from(kind.0));
    skein_lib::bytes::concat(&[b"job ", number.as_bytes()])
}

fn close_goal(request: &[u8]) -> Option<&[u8]> {
    let rest = request.strip_prefix(b"{\"version\":1,\"goal\":")?;
    for (index, byte) in rest.iter().enumerate() {
        if *byte == b',' && (1..=20).contains(&index) {
            return rest.get(..index);
        }
        if index == 20 || !byte.is_ascii_digit() {
            return None;
        }
    }
    None
}

pub(crate) fn answered(
    domain: &mut Domain,
    run: Token,
    attempt: Token,
    mut answer: host::JobEnding,
    detail_bytes: u32,
    out: &mut Queue<Request>,
) {
    let (work, preparation) = workspace::job_parts(domain, &answer);
    if domain.job_specs.remove(&(run, attempt)).is_some() {
        let evidence = domain.job_evidence.get_mut(&(run, attempt)).expect("an admitted job keeps its kind");
        evidence.why = match &answer {
            host::JobEnding::Failed { failure: host::JobFailure::Undelivered(_), .. } => {
                let outcome = job_reason(&answer);
                let why = match evidence.why.take() {
                    Some(why) => {
                        let size = outcome
                            .len()
                            .checked_add(2)
                            .expect("closed delivery outcome")
                            .checked_add(why.len())
                            .expect("bounded push diagnostic");
                        let mut text = Writer::new(size);
                        for part in [outcome.as_ref(), b": ", why.as_ref()] {
                            text.put(part).expect("measured worker delivery why");
                        }
                        text.finish()
                    }
                    None => outcome,
                };
                Some(why)
            }
            host::JobEnding::Failed { .. } | host::JobEnding::Refused(_) => Some(job_reason(&answer)),
            host::JobEnding::Finished { .. } => None,
        };
        if let Some(line) = &evidence.cut
            && let Some(why) = &mut evidence.why
        {
            *why = tooling::tail_after_line(line, why, detail_bytes);
        }
    }
    if let host::JobEnding::Failed { detail, .. } = &mut answer
        && let Some(evidence) = domain.job_evidence.get(&(run, attempt))
        && let Some(why) = evidence.why.as_deref()
    {
        let start = why.len().saturating_sub(usize::try_from(detail_bytes).expect("u32 bound"));
        *detail = Box::from(why.get(start..).expect("bounded job cause"));
    }
    match &answer {
        host::JobEnding::Refused(_) => workspace::forget(domain, run, attempt),
        host::JobEnding::Finished { .. } | host::JobEnding::Failed { .. } => {}
    }
    let publication = if let host::JobEnding::Finished { .. } = &answer
        && let Some(evidence) = domain.job_evidence.get(&(run, attempt))
    {
        evidence.publication
    } else {
        None
    };
    out.push(Request::JobAnswer { run, attempt, answer, work, preparation, publication });
}

/// The create-only hold has no ordinary work parts or later push destination.
/// Interpret only the two definite terminals as receipts.
pub(crate) fn published(
    domain: &mut Domain,
    owner: Token,
    outcome: &checkout::Outcome,
) -> Option<host::DeliveryOutcome> {
    let hosting = domain.host.hosting(owner)?;
    let evidence = domain.job_evidence.get_mut(&(hosting.run, hosting.attempt))?;
    if evidence.kind != tooling::PUBLISH_WAYS_KIND {
        return None;
    }
    let (result, delivery) = match outcome {
        checkout::Outcome::Pushed { landings, documents: None } => match landings.as_ref() {
            [checkout::Landing::Landed { commit }] => {
                (Some(wire::Publication::Pushed { commit: commit.raw() }), host::DeliveryOutcome::Delivered)
            }
            [checkout::Landing::Moved] => (Some(wire::Publication::Exists), host::DeliveryOutcome::Nothing),
            [checkout::Landing::Unadmitted { .. }] => (None, host::DeliveryOutcome::Refused),
            // Lost or unrecognized Create receipts must not look like collisions.
            [
                checkout::Landing::Failed
                | checkout::Landing::Explained { .. }
                | checkout::Landing::Aborted
                | checkout::Landing::Unchanged
                | checkout::Landing::Refused
                | checkout::Landing::CaughtUp { .. }
                | checkout::Landing::CaughtUpSaved { .. }
                | checkout::Landing::CaughtUpConflict { .. }
                | checkout::Landing::DesignMerged { .. }
                | checkout::Landing::DesignConflict { .. }
                | checkout::Landing::DesignCode { .. }
                | checkout::Landing::DesignMoving
                | checkout::Landing::DesignUnchecked
                | checkout::Landing::Conflicted { .. }
                | checkout::Landing::Prefixes { .. }
                | checkout::Landing::Offered { .. }
                | checkout::Landing::OfferStanding { .. },
            ]
            | []
            | [_, _, ..] => (None, host::DeliveryOutcome::Failed),
        },
        checkout::Outcome::Refused { .. } => (None, host::DeliveryOutcome::Refused),
        checkout::Outcome::Pushed { documents: Some(_), .. } => (None, host::DeliveryOutcome::Failed),
    };
    evidence.publication = result;
    Some(delivery)
}

/// Keep only the job's delivery evidence; agent deliveries already have their own feedback.
pub(crate) fn delivered(domain: &mut Domain, owner: Token, outcome: &checkout::Outcome) {
    let Some(hosting) = domain.host.hosting(owner) else { return };
    let Some(evidence) = domain.job_evidence.get_mut(&(hosting.run, hosting.attempt)) else { return };
    evidence.why = delivery_why(outcome);
}

fn delivery_why(outcome: &checkout::Outcome) -> Option<Box<[u8]>> {
    use checkout::{Landing, Outcome, Refusal};
    let landings = match outcome {
        Outcome::Refused { refusal: Refusal::Full } => return Some(Box::from(b"checkout full".as_slice())),
        Outcome::Refused { refusal: Refusal::Busy } => return Some(Box::from(b"checkout busy".as_slice())),
        Outcome::Refused { refusal: Refusal::Invalid } => return Some(Box::from(b"invalid push".as_slice())),
        Outcome::Pushed { landings, .. } => landings,
    };
    for landing in landings {
        let why = match landing {
            Landing::CaughtUpSaved { .. }
            | Landing::Landed { .. }
            | Landing::Prefixes { .. }
            | Landing::DesignMerged { .. }
            | Landing::Offered { .. }
            | Landing::OfferStanding { .. }
            | Landing::Unchanged => {
                continue;
            }
            Landing::Moved => Box::from(b"branch moved".as_slice()),
            Landing::CaughtUpConflict { .. } | Landing::Conflicted { .. } | Landing::DesignConflict { .. } => {
                Box::from(b"unresolved conflict markers".as_slice())
            }
            Landing::Failed => Box::from(b"push failed".as_slice()),
            Landing::CaughtUp { .. }
            | Landing::DesignCode { .. }
            | Landing::DesignMoving
            | Landing::DesignUnchecked
            | Landing::Refused => Box::from(b"push refused".as_slice()),
            Landing::Aborted => Box::from(b"push aborted".as_slice()),
            Landing::Unadmitted { words } => words.clone(),
            Landing::Explained { fault, diagnostic } => {
                let prefix = b"push: ".as_slice();
                let size = prefix
                    .len()
                    .checked_add(fault.name().len())
                    .expect("fixed fault words")
                    .checked_add(2)
                    .expect("separator")
                    .checked_add(diagnostic.output().len())
                    .expect("bounded git output");
                let mut text = Writer::new(size);
                for part in [prefix, fault.name(), b": ", diagnostic.output()] {
                    text.put(part).expect("measured delivery diagnostic");
                }
                text.finish()
            }
        };
        return Some(why);
    }
    None
}

/// Operator-only fallback for endings whose hub answer carries no detail (domain/worker/jobs.md).
fn job_reason(answer: &host::JobEnding) -> Box<[u8]> {
    use host::{DeliveryOutcome, JobFailure, JobInvalid, JobRefusal, Reason};
    let why: &[u8] = match answer {
        host::JobEnding::Refused(JobRefusal::Untranslated(_)) => unreachable!("untranslated is local to the engine"),
        host::JobEnding::Failed { detail, .. } if !detail.is_empty() => return detail.clone(),
        host::JobEnding::Failed { failure, .. } => match failure {
            JobFailure::Unprepared(_) => b"workspace preparation failed",
            JobFailure::Failed => b"command failed",
            JobFailure::Deadline => b"deadline passed",
            JobFailure::Result => b"result missing or past its bound",
            JobFailure::Unstarted => b"process could not be started",
            JobFailure::Undelivered(DeliveryOutcome::Stale) => b"delivery Stale",
            JobFailure::Undelivered(DeliveryOutcome::Refused) => b"delivery Refused",
            JobFailure::Undelivered(DeliveryOutcome::Failed) => b"delivery Failed",
            JobFailure::Undelivered(DeliveryOutcome::Delivered | DeliveryOutcome::Nothing) => {
                unreachable!("successful delivery does not fail a job")
            }
            JobFailure::Cancelled(Reason::Engine) => b"cancelled by engine",
            JobFailure::Cancelled(Reason::Contact) => b"contact lost",
            JobFailure::Cancelled(Reason::Shutdown) => b"worker shutting down",
        },
        host::JobEnding::Refused(JobRefusal::Busy) => b"host busy",
        host::JobEnding::Refused(JobRefusal::Invalid(invalid)) => match invalid {
            JobInvalid::Kind => b"kind not declared",
            JobInvalid::Spec => b"spec past its bound",
            JobInvalid::Deadline => b"deadline past its bound",
            JobInvalid::Grants => b"invalid grants",
            JobInvalid::Start { why } => return why.clone(),
        },
        host::JobEnding::Finished { .. } => unreachable!("finished jobs have no operator failure line"),
    };
    Box::from(why)
}

/// A built-in job supplies its checkout start after admission; only a merge job enables pre-merge.
pub(crate) fn checkout_spec(domain: &Domain, owner: Token, spec: &mut checkout::Spec) -> bool {
    let Some(hosting) = domain.host.hosting(owner) else { return false };
    let Some(job) = domain.job_specs.get(&(hosting.run, hosting.attempt)) else { return false };
    let kind = domain.job_evidence.get(&(hosting.run, hosting.attempt)).expect("job evidence").kind;
    // Only a close job's repository is copied from its base, as a run's is (domain/worker/jobs.md, 2, kind 4).
    spec.bases = kind == JobKind(4);
    if let Some(own) = &job.own {
        let repository = spec.repositories.first_mut().expect("a built-in job has one repository");
        repository.start = match own {
            Own::Prepare(request) => prepare::start(request, job.attempt_deadline, job.ceiling),
            Own::Head(request) => checkout::Start::Head {
                branch: repository.push.clone().expect("a head job is writable"),
                request: Box::new(checkout::HeadSpec {
                    source: request.source,
                    base: request.base,
                    title: request.title.clone(),
                }),
            },
            Own::PublishWays { base, branch, request } => {
                checkout::Start::PublishWays { base: *base, branch: branch.clone(), request: request.clone() }
            }
            Own::Write(request) => checkout::Start::Write {
                branch: repository.push.clone().expect("a write job is writable"),
                request: request.clone(),
            },
        };
    }
    if job.land.is_some() {
        let repository = spec.repositories.first_mut().expect("a land job has one repository");
        repository.start = checkout::Start::Land;
    }
    let [repo] = spec.repositories.as_ref() else { return false };
    kind == JobKind(3) && repo.landing.is_none() && is_merge(&repo.start)
}

fn is_merge(start: &checkout::Start) -> bool {
    use checkout::Start;
    match start {
        Start::Merge { .. } => true,
        Start::Base { .. }
        | Start::Branch { .. }
        | Start::Commit { .. }
        | Start::Head { .. }
        | Start::Write { .. }
        | Start::PublishWays { .. }
        | Start::Land
        | Start::Saved { .. }
        | Start::Prepare { .. }
        | Start::Replay { .. }
        | Start::Merged { .. } => false,
    }
}

pub(crate) use pre_merge::{note as pre_merge_note, request as pre_merge};

pub(crate) fn candidate(domain: &mut Domain, owner: Token, outcome: &checkout::Candidate) {
    let hosting = domain.host.hosting(owner).expect("a job prepared a candidate");
    let job = domain.job_specs.get_mut(&(hosting.run, hosting.attempt)).expect("own request lives through preparation");
    let Some(Own::Prepare(_)) = &job.own else { unreachable!("a candidate belongs to temper's prepare") };
    job.result = Some(prepare::result(outcome, 4_096).expect("an empty conflict result fits the prepare bound"));
}

fn commit(bytes: &[u8]) -> Option<checkout::git::Commit> {
    if bytes.len() != 40 && bytes.len() != 64 {
        return None;
    }
    let mut raw = [0; 32];
    for (pair, byte) in bytes.as_chunks::<2>().0.iter().zip(raw.iter_mut()) {
        let high = char::from(*pair.first()?).to_digit(16)?;
        let low = char::from(*pair.get(1)?).to_digit(16)?;
        *byte = u8::try_from(high.checked_mul(16)?.checked_add(low)?).ok()?;
    }
    Some(checkout::git::Commit::new(raw))
}
