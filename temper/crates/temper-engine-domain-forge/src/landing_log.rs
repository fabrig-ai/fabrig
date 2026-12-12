//! Pending landings and retained verdicts (temper/docs/design/domain/after-landing-storage.md, 1).
use crate::{
    ChecksRevision, Domain, Follows, Key, LandingLog, LoggedChange, LoggedLanding, LoggedTier, LoggedVerdict,
    RecentLanding, RecentMain, Request, Stored, TierAttempt, TierExecution,
};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, Queue, Wall};
pub use temper_engine_domain_forge_vocabulary::landing_log::*;

impl Domain {
    /// A repository's ring, oldest first.
    #[must_use]
    pub fn landing_log(&self, repository: Repository) -> Option<&LandingLog> {
        self.landing_logs.get(&repository)
    }

    /// The retained verdict entries at a commit, or none outside the log.
    #[must_use]
    pub fn logged_tiers(&self, repository: Repository, commit: Commit) -> &[LoggedTier] {
        match self.logged_landing(repository, commit) {
            Some(landing) => &landing.tiers,
            None => &[],
        }
    }

    #[expect(clippy::manual_find, reason = "step code scans the retained log without a closure")]
    pub(crate) fn logged_landing(&self, repository: Repository, commit: Commit) -> Option<&LoggedLanding> {
        for landing in &self.landing_log(repository)?.landings {
            if landing.commit == commit {
                return Some(landing);
            }
        }
        None
    }

    /// The kept attempts of a tier's run, oldest first.
    #[must_use]
    pub fn logged_attempts(&self, repository: Repository, tier: &[u8], run: u64) -> Box<[TierAttempt]> {
        let Some(log) = self.landing_log(repository) else { return Box::new([]) };
        let mut kept = List::with_capacity(RECENT_TIER_ATTEMPTS);
        for attempt in &log.attempts {
            if attempt.tier.as_ref() == tier && attempt.run == run {
                kept.push(attempt.clone()).expect("subset of the landing log");
            }
        }
        kept.into_boxed()
    }
}

fn empty(repository: Repository) -> LandingLog {
    LandingLog { repository, landings: Box::new([]), recent_main: None, attempts: Box::new([]) }
}

/// Keep a part observation without changing any landing's verdict.
pub(crate) fn keep_attempts(
    d: &mut Domain,
    repository: Repository,
    attempts: Box<[TierAttempt]>,
    out: &mut Queue<Request>,
) {
    let mut row = match d.landing_logs.remove(&repository) {
        Some(row) => row,
        None => empty(repository),
    };
    let mut new = List::with_capacity(ATTEMPTS_PER_READING);
    for attempt in attempts {
        if !has_attempt(&row.attempts, &attempt) && !has_attempt(new.as_slice(), &attempt) {
            new.push(attempt).expect("one bounded observation");
        }
    }
    if !new.is_empty() {
        let mut retained = List::with_capacity(RECENT_TIER_ATTEMPTS);
        let old_room = skein_lib::usize_of(RECENT_TIER_ATTEMPTS.saturating_sub(new.len()));
        let first = row.attempts.len().saturating_sub(old_room);
        for (at, attempt) in core::mem::replace(&mut row.attempts, Box::new([])).into_iter().enumerate() {
            if at >= first {
                retained.push(attempt).expect("room for retained attempts");
            }
        }
        for attempt in new.into_boxed() {
            retained.push(attempt).expect("room for new attempts");
        }
        row.attempts = retained.into_boxed();
        out.push(Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(row.clone()) });
    }
    d.landing_logs.insert(repository, row).expect("one log per adopted repository");
}

fn has_attempt(kept: &[TierAttempt], attempt: &TierAttempt) -> bool {
    for earlier in kept {
        if earlier.execution.run.id == attempt.execution.run.id
            && earlier.job.job == attempt.job.job
            && earlier.job.attempt == attempt.job.attempt
        {
            return true;
        }
    }
    false
}

/// Observe a held goal destination independently of the verification log.
pub(crate) fn observe_goal_branch(d: &mut Domain, task: u64, branch: &[u8], at: Wall, out: &mut Queue<Request>) {
    let Some(row) = d.changes.get(&task) else { return };
    if row.goal_branch_landing.is_some() {
        return;
    }
    let Some(repository) = d.repositories.get(&row.repository) else { return };
    if repository.landing.as_ref() == branch {
        return;
    }
    let Some(name) = crate::domain::writes::branch(&d.landing.limits, row.repository, branch) else { return };
    let Some(goal) = d.goal_branch_holder(&name) else { return };
    let row = d.changes.get_mut(&task).expect("observed change");
    row.goal_branch_landing = Some(crate::GoalBranchLanding { goal, at });
    let (_, hot) = row.clone().split();
    out.push(Request::Save { read_afresh: None, release: None, record: Stored::ChangeHot(Box::new(hot)) });
}

/// Log a change observed landing outside its train's record step.
pub(crate) fn landed(
    d: &mut Domain,
    now: Wall,
    commit: Commit,
    task: u64,
    signed: Box<[crate::SignOff]>,
    out: &mut Queue<Request>,
) {
    let Some(change) = d.changes.get(&task) else { return };
    let checks = d.checks_revision(change.repository);
    landed_with_checks(d, now, commit, task, signed, checks, out);
}

/// Log `task`'s landing at `commit`, in the decision that saw it.
pub(crate) fn landed_with_checks(
    d: &mut Domain,
    now: Wall,
    commit: Commit,
    task: u64,
    signed: Box<[crate::SignOff]>,
    checks: Option<ChecksRevision>,
    out: &mut Queue<Request>,
) {
    let Some(change) = d.changes.get(&task) else { return };
    let repository = change.repository;
    if !d.repositories.contains_key(&repository) {
        return;
    }
    crate::milestone_rows::landed(d, now, task, out);
    let change = d.changes.get(&task).expect("landed change");
    let follows = change.follows.clone();
    if let Some(follows) = follows {
        let project = d.repositories.get(&repository).expect("adopted landing").project;
        crate::follows::followed(d, project, follows.follow, &follows.commits, out);
    }
    let change = d.changes.get(&task).expect("landed change");
    let logged = logged_change(change, signed);
    let branch = change.base.clone();
    let adopted = d.repositories.get(&repository).expect("adopted landing");
    // Read the retained history before adding the change or evicting earlier landings.
    let into_base = branch == adopted.landing;
    let counts_main = into_base
        && match logged.goal {
            Some(goal) => !goal_landed_on_main(d, adopted.project, goal, repository, commit),
            None => true,
        };
    let tiers = logging_tiers(d, repository, &branch, into_base);
    let limits = &d.landing.limits;
    let mut row = match d.landing_logs.remove(&repository) {
        Some(row) => row,
        None => empty(repository),
    };
    let captured = into_base && capture_main(&mut row, &branch, now, commit, &logged);
    let mut found = false;
    let mut changed = false;
    for landing in &mut row.landings {
        if landing.commit != commit {
            continue;
        }
        found = true;
        let mut contains = false;
        for prior in &landing.changes {
            contains |= prior.task == task;
        }
        if !contains && landing.changes.len() < skein_lib::usize_of(limits.landing_members) {
            let mut members = List::from_boxed(core::mem::replace(&mut landing.changes, Box::new([])));
            members.raise(limits.landing_members);
            members.push(logged.clone()).expect("member room checked");
            landing.changes = members.into_boxed();
            changed = true;
        }
        break;
    }
    if !found {
        out.push(Request::CatchUpLanding { repository, branch: branch.clone() });
        let count = limits.landings_kept.checked_add(limits.landings_pending).expect("checked landing count");
        let mut landings = List::from_boxed(core::mem::replace(&mut row.landings, Box::new([])));
        landings.raise(count.checked_add(1).expect("one new landing"));
        let landing = LoggedLanding { commit, branch, at: now, changes: Box::new([logged]), tiers, checks };
        landings.push(landing).expect("ring room");
        row.landings = landings.into_boxed();
        retain(&mut row, limits);
        changed = true;
    }
    if changed {
        if into_base {
            out.push(Request::WorkLanded { change: task, merge: commit });
        }
        crate::status::landed(d, now, repository, counts_main, out);
    }
    if changed || captured {
        if let Some(subject) = crate::views::changes_mark(d, repository) {
            out.push(Request::Marked { tasks: Box::new(subject) });
        }
        out.push(Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(row.clone()) });
    }
    d.landing_logs.insert(repository, row).expect("one log per adopted repository");
}

/// Project a change into the retained landing history.
#[must_use]
pub fn logged_change(change: &crate::ChangeRow, signed: Box<[crate::SignOff]>) -> LoggedChange {
    LoggedChange {
        work: change.work.clone(),
        task: change.task,
        fixes: fixes(&change.claims),
        pull: change.pull,
        title: crate::text::fit(&change.title, LOGGED_TITLE_BYTES, b"..."),
        signed,
        goal: change.goal,
        milestone: change.milestone,
        person: change.person,
        goal_title: change.goal_title.clone(),
        draft: change.draft.clone(),
    }
}

fn logging_tiers(d: &Domain, repository: Repository, branch: &[u8], into_base: bool) -> Box<[LoggedTier]> {
    let mut tiers = List::with_capacity(d.landing.limits.tiers.tiers);
    for tier in crate::tiers::configured_all(d, repository) {
        let follows = match &tier.follows {
            Follows::Landing => into_base,
            Follows::Branch(followed) => followed.as_ref() == branch,
            Follows::Goals => false,
        };
        if follows {
            tiers
                .push(LoggedTier { tier: tier.name.clone(), verdict: LoggedVerdict::Verifying })
                .expect("configured tiers");
        }
    }
    tiers.into_boxed()
}

// Record the destination even if its commit already belongs to another branch's verdict log.
/// Record a landing in the retained display history of the adopted base.
#[must_use]
pub fn capture_main(row: &mut LandingLog, branch: &[u8], now: Wall, commit: Commit, logged: &LoggedChange) -> bool {
    if let Some(recent) = &row.recent_main
        && recent.branch.as_ref() == branch
    {
        for prior in &recent.changes {
            if prior.task == logged.task && prior.commit == commit {
                return false;
            }
        }
    }
    let mut observed = Some(RecentLanding {
        work: logged.work.clone(),
        task: logged.task,
        title: logged.title.clone(),
        at: now,
        commit,
        signed: logged.signed.clone(),
    });
    let mut kept = Queue::with_capacity(RECENT_LANDINGS);
    let mut branch = Box::from(branch);
    if let Some(recent) = row.recent_main.take()
        && recent.branch == branch
    {
        branch = recent.branch;
        for prior in recent.changes {
            if recent_at(prior.at, now) {
                // The wall clock may have moved backwards between observations.
                if prior.at > now
                    && let Some(change) = observed.take()
                {
                    keep_recent(&mut kept, change);
                }
                keep_recent(&mut kept, prior);
            }
        }
    }
    if let Some(change) = observed {
        keep_recent(&mut kept, change);
    }
    row.recent_main = Some(RecentMain { branch, changes: kept.into_boxed() });
    true
}

fn keep_recent(kept: &mut Queue<RecentLanding>, change: RecentLanding) {
    if kept.room() == 0 {
        let _oldest = kept.pop();
    }
    kept.push(change);
}

// A goal counts once across a project's landing branches (temper/docs/design/domain/forge/attention.md, 2).
fn goal_landed_on_main(d: &Domain, project: u32, goal: u64, repository: Repository, commit: Commit) -> bool {
    for (logged_repository, log) in &d.landing_logs {
        let Some(adopted) = d.repositories.get(logged_repository) else { continue };
        if adopted.project != project {
            continue;
        }
        for landing in &log.landings {
            if landing.branch != adopted.landing || (*logged_repository == repository && landing.commit == commit) {
                continue;
            }
            for change in &landing.changes {
                if change.goal == Some(goal) {
                    return true;
                }
            }
        }
    }
    false
}

fn fixes(claims: &[crate::ChangeClaim]) -> Box<[u32]> {
    let mut fixes = List::with_capacity(8);
    for claim in claims {
        fixes.push(claim.finding).expect("a row holds at most eight claims");
    }
    fixes.into_boxed()
}

pub(crate) fn erased(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    if d.landing_logs.remove(&repository).is_some() {
        out.push(Request::Erase { key: Key::LandingLog { repository } });
    }
}

fn pending(landing: &LoggedLanding) -> bool {
    for tier in &landing.tiers {
        if tier.verdict == LoggedVerdict::Verifying {
            return true;
        }
    }
    false
}

/// Pending and judged landings have independent bounds, preserving oldest-first order.
fn retain(row: &mut LandingLog, limits: &crate::Limits) {
    let mut awaiting = 0_u32;
    let mut judged = 0_u32;
    for landing in &row.landings {
        if pending(landing) {
            awaiting = awaiting.checked_add(1).expect("bounded log");
        } else {
            judged = judged.checked_add(1).expect("bounded log");
        }
    }
    let mut pending_drop = awaiting.saturating_sub(limits.landings_pending);
    let mut judged_drop = judged.saturating_sub(limits.landings_kept);
    if pending_drop == 0 && judged_drop == 0 {
        return;
    }
    let mut kept = List::with_capacity(limits.landings_kept.checked_add(limits.landings_pending).expect("checked log"));
    for landing in core::mem::replace(&mut row.landings, Box::new([])) {
        let drop = if pending(&landing) { &mut pending_drop } else { &mut judged_drop };
        if *drop > 0 {
            *drop = drop.checked_sub(1).expect("positive drop count");
        } else {
            kept.push(landing).expect("bounded retained log");
        }
    }
    row.landings = kept.into_boxed();
}

#[expect(clippy::too_many_arguments, reason = "the kept verdict and its whole execution are distinct facts")]
pub(crate) fn judged(
    d: &mut Domain,
    repository: Repository,
    tier: &[u8],
    verdict: &temper_engine_domain_forge_tiers::Verdict,
    landings: &[temper_engine_domain_forge_tiers::Landing],
    many: Option<&temper_engine_domain_forge_tiers::ManyTests>,
    whole: Option<&TierExecution>,
    out: &mut Queue<Request>,
) {
    use temper_engine_domain_forge_tiers::{Blame, Failures};
    let configured = Box::from(crate::tiers::configured_all(d, repository));
    let bound = d.landing.limits.tiers.tiers;
    let Some(row) = d.landing_logs.get_mut(&repository) else { return };
    let mut changed = false;
    for (landing, blame) in landings.iter().zip(&verdict.landings) {
        for logged in &mut row.landings {
            if logged.commit != landing.commit {
                continue;
            }
            let verdict = match blame {
                Blame::Cleared => LoggedVerdict::Cleared { run: verdict.number, whole: whole.cloned() },
                Blame::Owns(failures) | Blame::Suspect(failures) => {
                    let mut ids: Box<[temper_engine_domain_forge_tiers::TestId]> = Box::new([]);
                    let failing = match failures {
                        Failures::Many => None,
                        Failures::Tests(tests) => {
                            let mut distinct = List::with_capacity(u32::try_from(tests.len()).expect("bounded tests"));
                            for test in tests {
                                if !distinct.as_slice().contains(test) {
                                    distinct.push(test.clone()).expect("distinct subset");
                                }
                            }
                            let count = distinct.len();
                            let mut sorted = distinct.into_boxed();
                            sorted.sort();
                            ids = kept_tests(&sorted);
                            Some(count)
                        }
                    };
                    LoggedVerdict::Red {
                        run: verdict.number,
                        whole: whole.cloned(),
                        failing,
                        tests: ids,
                        many: if failing.is_none() { kept_many(many) } else { None },
                    }
                }
            };
            changed |= set_entry(logged, tier, verdict, &configured, bound);
        }
    }
    if changed {
        retain(row, &d.landing.limits);
        let row = row.clone();
        if let Some(subject) = crate::views::changes_mark(d, repository) {
            out.push(Request::Marked { tasks: Box::new(subject) });
        }
        out.push(Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(row) });
    }
}

fn named(configured: &[crate::Tier], name: &[u8]) -> bool {
    for tier in configured {
        if tier.name.as_ref() == name {
            return true;
        }
    }
    false
}

fn set_entry(
    logged: &mut LoggedLanding,
    tier: &[u8],
    verdict: LoggedVerdict,
    configured: &[crate::Tier],
    bound: u32,
) -> bool {
    let mut found = false;
    let mut removed = None;
    for (at, entry) in logged.tiers.iter().enumerate() {
        found |= entry.tier.as_ref() == tier;
        if removed.is_none() && entry.verdict != LoggedVerdict::Verifying && !named(configured, &entry.tier) {
            removed = Some(at);
        }
    }
    let drop = if !found && logged.tiers.len() >= skein_lib::usize_of(bound) {
        let Some(at) = removed else { return false };
        Some(at)
    } else {
        None
    };
    let mut entries = List::with_capacity(bound);
    for (at, entry) in logged.tiers.iter().enumerate() {
        if Some(at) == drop {
            continue;
        }
        let mut entry = entry.clone();
        if entry.tier.as_ref() == tier {
            entry.verdict = verdict.clone();
        }
        entries.push(entry).expect("retained logged tiers");
    }
    if !found {
        entries.push(LoggedTier { tier: tier.into(), verdict }).expect("room for judged tier");
    }
    logged.tiers = entries.into_boxed();
    true
}

fn kept_tests(tests: &[temper_engine_domain_forge_tiers::TestId]) -> Box<[temper_engine_domain_forge_tiers::TestId]> {
    let mut kept = List::with_capacity(crate::LOGGED_TESTS);
    for test in tests.iter().take(skein_lib::usize_of(crate::LOGGED_TESTS)) {
        kept.push(test.clone()).expect("logged id ceiling");
    }
    kept.into_boxed()
}

fn kept_many(
    many: Option<&temper_engine_domain_forge_tiers::ManyTests>,
) -> Option<temper_engine_domain_forge_tiers::ManyTests> {
    let many = many?;
    let mut sorted = many.tests.clone();
    sorted.sort();
    let tests = kept_tests(&sorted);
    let left = sorted.len().checked_sub(tests.len()).expect("kept prefix");
    Some(temper_engine_domain_forge_tiers::ManyTests {
        tests,
        more: many.more.saturating_add(u32::try_from(left).expect("bounded run names")),
        cut: many.cut,
    })
}

/// Earlier logs infer verifying entries from the tier records; removed tiers no longer keep them pending.
pub(crate) fn restored(d: &mut Domain, out: &mut Queue<Request>) {
    let mut repositories = List::with_capacity(d.landing_logs.len());
    for (repository, _) in &d.landing_logs {
        repositories.push(*repository).expect("retained repositories");
    }
    for repository in repositories.into_boxed() {
        let mut row = d.landing_logs.remove(&repository).expect("retained log");
        let before = row.clone();
        for landing in &mut row.landings {
            let mut entries = List::with_capacity(32);
            if landing.tiers.is_empty() {
                for ((repo, _), tier) in &d.tiers {
                    if *repo != repository {
                        continue;
                    }
                    let mut held = false;
                    for pending in &tier.pending {
                        held |= pending.commit == landing.commit;
                    }
                    let in_flight = match &tier.posting {
                        Some(posting) => posting.part != 0,
                        None => true,
                    };
                    if in_flight && let Some(run) = &tier.record.run {
                        for pending in &run.landings {
                            held |= pending.commit == landing.commit;
                        }
                    }
                    if held {
                        entries
                            .push(LoggedTier { tier: tier.tier.clone(), verdict: LoggedVerdict::Verifying })
                            .expect("restored tier bound");
                    }
                }
            } else {
                for entry in &landing.tiers {
                    entries.push(entry.clone()).expect("logged tier bound");
                }
            }
            let configured = crate::tiers::configured_all(d, repository);
            let mut active = List::with_capacity(32);
            for entry in entries.into_boxed() {
                if entry.verdict != LoggedVerdict::Verifying || named(configured, &entry.tier) {
                    active.push(entry).expect("retained tier entries");
                }
            }
            let bound = d.landing.limits.tiers.tiers;
            let mut drop = active.len().saturating_sub(bound);
            let mut kept = List::with_capacity(bound);
            for entry in active.into_boxed() {
                if drop > 0 && entry.verdict != LoggedVerdict::Verifying && !named(configured, &entry.tier) {
                    drop = drop.checked_sub(1).expect("positive excess entries");
                    continue;
                }
                kept.push(entry).expect("restored logged tiers within their bound");
            }
            landing.tiers = kept.into_boxed();
        }
        retain(&mut row, &d.landing.limits);
        if row != before {
            out.push(Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(row.clone()) });
        }
        d.landing_logs.insert(repository, row).expect("replaces restored log");
    }
}
