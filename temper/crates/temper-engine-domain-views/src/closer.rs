//! Assemble a closer's facts and report from the forge and kept task contexts (temper/docs/design/domain/forge/branches-closer.md, 1).
use alloc::boxed::Box;
use forge::closer_words::{append_ending, branch_reason};
use forge::routing::{append, decimal};
use jig_domain_contract::ops::{DueReason, GoalContext};
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_closer as c;

pub mod catch_up;

#[derive(Debug)]
pub struct Options {
    pub close_job: c::CloseJob,
    pub merge_job: bool,
    pub default_attempts: u8,
}

#[must_use]
pub fn live_closer_delegate(forge: &forge::Domain, row: &forge::CloserRow) -> bool {
    if let Some(running) = row.closer.running {
        match child(forge, running.change, running.step) {
            c::Child::Pending | c::Child::Idle { .. } => return true,
            c::Child::Done | c::Child::Outdated | c::Child::Ended { .. } => {}
        }
    }
    if let Some(task) = row.closer.landing {
        return child(forge, task, c::Step::Land) == c::Child::Pending;
    }
    false
}

#[must_use]
pub fn facts(
    task: &tasks::RunContext,
    forge: &forge::Domain,
    row: &forge::CloserRow,
    branch: Option<&[u8]>,
    landing: Option<c::LandingCheck>,
    report: c::ReportRead,
    options: Options,
) -> c::Facts {
    let subject = subject(task, row.goal);
    let acceptance = acceptance(forge, task.project, subject, row, branch, landing.as_ref());
    let mut landed = List::uncapped();
    for number in forge.change_tasks() {
        let change = forge.change(number).expect("enumerated change");
        if original(forge, subject, row, change)
            && branch == Some(change.base.as_ref())
            && ending(change) == Some(forge::Ending::Landed)
        {
            landed.push(number).expect("goal tree bounds landed changes");
        }
    }
    let pending = !task.pending.is_empty();
    let released = task.due_reason == DueReason::Released;
    let releasing_catch_up =
        if let Some(c::Hold::ClosingStep { step: c::Step::CatchUp, .. }) = &row.closer.hold { released } else { false };
    let running = match row.closer.running {
        Some(run) => child(forge, run.change, run.step),
        None => c::Child::Done,
    };
    let landing_child = match row.closer.landing {
        Some(task) => child(forge, task, c::Step::Land),
        None => c::Child::Done,
    };
    c::Facts {
        report,
        goal_branch: branch.is_some(),
        acceptance,
        landing_acceptance: if landing_child == c::Child::Pending {
            landing_acceptance(forge, task.project, subject, row)
        } else {
            None
        },
        land_made: !row.landing_changes.is_empty(),
        close_job: options.close_job,
        catch_up: if running == c::Child::Outdated || row.closer.retry == Some(c::Step::CatchUp) || releasing_catch_up {
            catch_up::observed(forge, options.merge_job, row, task)
        } else {
            None
        },
        pending,
        landed: landed.into_boxed(),
        landing,
        child: running,
        close_ended: ended_count(forge, row, c::Step::Close),
        land_ended: ended_count(forge, row, c::Step::Land),
        bound: attempt_bound(forge, task.project, options.default_attempts),
        landing_child,
        released,
    }
}

fn acceptance(
    forge: &forge::Domain,
    project: u32,
    subject: c::Subject,
    row: &forge::CloserRow,
    branch: Option<&[u8]>,
    landing: Option<&c::LandingCheck>,
) -> Option<c::Acceptance> {
    let c::Subject::Goal(goal) = subject else { return None };
    if row.closer.acceptance.stands == c::AcceptanceStands::Released {
        return None;
    }
    let head = if branch.is_some() { Some(landing?.head()?) } else { None };
    Some(judge_acceptance(forge, project, goal, head, None))
}

fn landing_acceptance(
    forge: &forge::Domain,
    project: u32,
    subject: c::Subject,
    row: &forge::CloserRow,
) -> Option<c::Acceptance> {
    let c::Subject::Goal(goal) = subject else { return None };
    let landing = forge.change(row.closer.landing?)?;
    let head = Some(landing.change.last_head?);
    if landing.frozen() || row.closer.acceptance.allows(head) {
        return None;
    }
    Some(judge_acceptance(forge, project, goal, head, Some(&row.closer.acceptance.set)))
}

fn judge_acceptance(
    forge: &forge::Domain,
    project: u32,
    goal: u64,
    head: Option<skein_forge::api::Commit>,
    fence: Option<&[u32]>,
) -> c::Acceptance {
    let forge::GoalAcceptance { set, left } = forge.goal_acceptance(project, goal, fence);
    let stands = if left.is_empty() { c::AcceptanceStands::Passed } else { c::AcceptanceStands::Held };
    c::Acceptance { stands, head, set, left }
}

#[must_use]
pub fn subject(context: &tasks::RunContext, task: u64) -> c::Subject {
    if let Some(row) = context.lineage.first()
        && row.task == task
        && tasks::gathering::executor(row.executor)
    {
        c::Subject::Milestone(task)
    } else {
        c::Subject::Goal(task)
    }
}

fn original(forge: &forge::Domain, subject: c::Subject, closer: &forge::CloserRow, row: &forge::ChangeRow) -> bool {
    if closer.close_changes.contains(&row.task)
        || closer.catch_up_changes.contains(&row.task)
        || closer.superseded.contains(&row.task)
        || closer.landing_changes.contains(&row.task)
    {
        return false;
    }
    match subject {
        c::Subject::Milestone(task) => row.milestone == Some(task),
        c::Subject::Goal(task) => match row.goal {
            Some(goal) => goal == task,
            None => {
                if let Some(context) = forge.procedure_context(row.task)
                    && let Some(goal) = &context.goal
                {
                    goal.task == task
                } else {
                    false
                }
            }
        },
    }
}

fn ending(row: &forge::ChangeRow) -> Option<forge::Ending> {
    if let Some(ending) = &row.ending {
        return Some(ending.clone());
    }
    match &row.change.state {
        temper_engine_domain_forge_change::State::Landed { .. }
        | temper_engine_domain_forge_change::State::Red { .. }
        | temper_engine_domain_forge_change::State::Cleared { .. }
        | temper_engine_domain_forge_change::State::Uncleared { .. } => Some(forge::Ending::Landed),
        temper_engine_domain_forge_change::State::NoChange { .. } => Some(forge::Ending::NoChange),
        temper_engine_domain_forge_change::State::Ended => Some(forge::Ending::Failed {
            line: c::first_line(row.producer_failure.as_deref().unwrap_or(b"change ended without an ending account"))
                .into(),
        }),
        temper_engine_domain_forge_change::State::Taking { .. }
        | temper_engine_domain_forge_change::State::Producing { .. }
        | temper_engine_domain_forge_change::State::Opening { .. }
        | temper_engine_domain_forge_change::State::Recreating { .. }
        | temper_engine_domain_forge_change::State::Reopening { .. }
        | temper_engine_domain_forge_change::State::Checking { .. }
        | temper_engine_domain_forge_change::State::Judging { .. }
        | temper_engine_domain_forge_change::State::Gating { .. }
        | temper_engine_domain_forge_change::State::CancellingGates { .. }
        | temper_engine_domain_forge_change::State::Ready { .. }
        | temper_engine_domain_forge_change::State::Preparing { .. }
        | temper_engine_domain_forge_change::State::Queued { .. }
        | temper_engine_domain_forge_change::State::First { .. }
        | temper_engine_domain_forge_change::State::Updating { .. }
        | temper_engine_domain_forge_change::State::WaitingProducer { .. }
        | temper_engine_domain_forge_change::State::Resolving { .. }
        | temper_engine_domain_forge_change::State::WaitingCopy { .. }
        | temper_engine_domain_forge_change::State::Repairing { .. }
        | temper_engine_domain_forge_change::State::Landing { .. }
        | temper_engine_domain_forge_change::State::Held { .. } => None,
    }
}
fn child(forge: &forge::Domain, task: u64, step: c::Step) -> c::Child {
    if let Some(row) = forge.procedure_context(task) {
        match &row.phase {
            tasks::Phase::Ended(_) => {}
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } if step == c::Step::Close => {
                return close_child(forge, row);
            }
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                return c::Child::Pending;
            }
        }
    }
    match forge.change(task) {
        Some(row) => match ending(row) {
            Some(forge::Ending::NoChange) if step == c::Step::Close && catch_up::finding(row).is_some() => {
                c::Child::Outdated
            }
            Some(forge::Ending::NoChange) if step == c::Step::Land => c::Child::Ended { branch: false },
            Some(forge::Ending::Landed | forge::Ending::NoChange) => c::Child::Done,
            Some(forge::Ending::Cancelled | forge::Ending::Failed { .. }) => {
                c::Child::Ended { branch: branch_reason(row.change.ended_held).is_some() }
            }
            None => c::Child::Pending,
        },
        None => c::Child::Pending,
    }
}

fn close_child(forge: &forge::Domain, task: &tasks::RunContext) -> c::Child {
    use temper_engine_domain_forge_change::{Cause, State};
    let Some(row) = forge.change(task.task) else { return c::Child::Pending };
    if row.close.is_none() {
        return c::Child::Pending;
    }
    match &row.change.state {
        State::Held {
            was,
            hold: temper_engine_domain_forge_change::Hold { cause: cause @ (Cause::Failed | Cause::CloseRefused), .. },
        } if **was == (State::Producing { requested: true }) => {
            // A released refusal keeps its judgement until fresh reads arrive.
            // While its task waits for work, the closer must still wake it.
            if row.change.released == Some(*cause) { idle_close(task, row) } else { c::Child::Idle { held: true } }
        }
        State::Producing { requested: false } => idle_close(task, row),
        State::Taking { .. }
        | State::Producing { .. }
        | State::Opening { .. }
        | State::Recreating { .. }
        | State::Reopening { .. }
        | State::Checking { .. }
        | State::Judging { .. }
        | State::Gating { .. }
        | State::CancellingGates { .. }
        | State::Ready { .. }
        | State::Preparing { .. }
        | State::Queued { .. }
        | State::First { .. }
        | State::Updating { .. }
        | State::WaitingProducer { .. }
        | State::Resolving { .. }
        | State::WaitingCopy { .. }
        | State::Repairing { .. }
        | State::Landing { .. }
        | State::Held { .. }
        | State::Landed { .. }
        | State::Red { .. }
        | State::Cleared { .. }
        | State::Uncleared { .. }
        | State::NoChange { .. }
        | State::Ended => c::Child::Pending,
    }
}

fn idle_close(task: &tasks::RunContext, row: &forge::ChangeRow) -> c::Child {
    if task.phase == tasks::Phase::Active(tasks::Active::Idle) && !live_delegate(task, row) {
        c::Child::Idle { held: false }
    } else {
        c::Child::Pending
    }
}

fn live_delegate(task: &tasks::RunContext, row: &forge::ChangeRow) -> bool {
    let Some((child, _)) = row.delegate else { return false };
    for record in &task.delegates {
        if record.task == child {
            return match &record.phase {
                tasks::Phase::Ended(_) => false,
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => true,
            };
        }
    }
    false
}

#[must_use]
pub fn attempt_bound(forge: &forge::Domain, project: u32, default_attempts: u8) -> u8 {
    match forge.landing_settings(project) {
        Some(landing) => landing.landing_attempts,
        None => default_attempts,
    }
}

#[must_use]
pub fn ended_count(forge: &forge::Domain, row: &forge::CloserRow, kind: c::Step) -> u32 {
    let changes = match kind {
        c::Step::Close => &row.close_changes,
        c::Step::Land => &row.landing_changes,
        c::Step::CatchUp => unreachable!("a catch-up does not count attempts"),
    };
    let mut count = 0_u32;
    for task in changes {
        if kind == c::Step::Close && row.superseded.contains(task) {
            continue;
        }
        if let Some(row) = forge.change(*task) {
            match ending(row) {
                Some(forge::Ending::Cancelled | forge::Ending::Failed { .. }) => count = count.saturating_add(1),
                Some(forge::Ending::Landed | forge::Ending::NoChange) | None => {}
            }
        }
    }
    count
}

#[must_use]
pub fn close_request(
    task: &tasks::RunContext,
    forge: &forge::Domain,
    closer: &forge::CloserRow,
    branch: &[u8],
) -> Box<[u8]> {
    let mut words = List::uncapped();
    append(&mut words, b"{\"version\":1,\"goal\":");
    append(&mut words, &decimal(closer.goal));
    append(&mut words, b",\"changes\":[");
    let mut comma = false;
    let subject = subject(task, closer.goal);
    for number in forge.change_tasks() {
        let row = forge.change(number).expect("enumerated change");
        if !original(forge, subject, closer, row) || row.base.as_ref() != branch {
            continue;
        }
        let Some(ended) = ending(row) else { continue };
        if comma {
            append(&mut words, b",");
        }
        comma = true;
        append(&mut words, b"{\"task\":");
        append(&mut words, &decimal(number));
        append(&mut words, b",\"landed\":");
        append(&mut words, if ended == forge::Ending::Landed { b"true" } else { b"false" });
        append(&mut words, b"}");
    }
    append(&mut words, b"]}");
    words.into_boxed()
}

#[must_use]
pub fn landing_words(words: &[u8]) -> Box<[u8]> {
    let mut result = List::uncapped();
    append(&mut result, c::first_line(words));
    if let Some(path) = temper_client_protocol_wire::goal_draft(words) {
        append(&mut result, b"\n\nDraft: ");
        append(&mut result, path);
    }
    result.into_boxed()
}

#[must_use]
pub fn prepared_words(goal: u64, words: Box<[u8]>, files: &[Box<[u8]>], others: u32) -> Box<[u8]> {
    if files.is_empty() {
        return words;
    }
    let mut result = List::uncapped();
    append(&mut result, &words);
    append(&mut result, b"\n\nGoal ");
    append(&mut result, &decimal(goal));
    append(&mut result, b"'s plan stays on its record in temper and lands nothing: ");
    for (index, file) in files.iter().enumerate() {
        if index != 0 {
            append(&mut result, b", ");
        }
        append(&mut result, b".goal/");
        append(&mut result, file);
    }
    if others != 0 {
        append(&mut result, b", and ");
        append(&mut result, &decimal(u64::from(others)));
        append(&mut result, b" more");
    }
    append(&mut result, b".");
    result.into_boxed()
}

#[must_use]
pub fn goal_run_live(goal: Option<&GoalContext>) -> bool {
    let Some(goal) = goal else { return false };
    match goal.phase {
        tasks::Phase::Active(tasks::Active::Claimed { .. } | tasks::Active::Running { .. }) => true,
        tasks::Phase::Active(
            tasks::Active::Idle | tasks::Active::Due | tasks::Active::Preparing | tasks::Active::BackingOff { .. },
        )
        | tasks::Phase::Waiting
        | tasks::Phase::Closing(_)
        | tasks::Phase::Held { .. }
        | tasks::Phase::Ended(_) => false,
    }
}

fn why(row: &forge::ChangeRow, ending: forge::Ending) -> c::Why {
    match ending {
        forge::Ending::Cancelled => c::Why::Cancelled,
        forge::Ending::Failed { line } => c::Why::Failed(line),
        forge::Ending::NoChange => {
            let words = match &row.change.state {
                temper_engine_domain_forge_change::State::NoChange { words } => words.as_ref(),
                temper_engine_domain_forge_change::State::Taking { .. }
                | temper_engine_domain_forge_change::State::Producing { .. }
                | temper_engine_domain_forge_change::State::Opening { .. }
                | temper_engine_domain_forge_change::State::Recreating { .. }
                | temper_engine_domain_forge_change::State::Reopening { .. }
                | temper_engine_domain_forge_change::State::Checking { .. }
                | temper_engine_domain_forge_change::State::Judging { .. }
                | temper_engine_domain_forge_change::State::Gating { .. }
                | temper_engine_domain_forge_change::State::CancellingGates { .. }
                | temper_engine_domain_forge_change::State::Ready { .. }
                | temper_engine_domain_forge_change::State::Preparing { .. }
                | temper_engine_domain_forge_change::State::Queued { .. }
                | temper_engine_domain_forge_change::State::First { .. }
                | temper_engine_domain_forge_change::State::Updating { .. }
                | temper_engine_domain_forge_change::State::WaitingProducer { .. }
                | temper_engine_domain_forge_change::State::Resolving { .. }
                | temper_engine_domain_forge_change::State::WaitingCopy { .. }
                | temper_engine_domain_forge_change::State::Repairing { .. }
                | temper_engine_domain_forge_change::State::Landing { .. }
                | temper_engine_domain_forge_change::State::Held { .. }
                | temper_engine_domain_forge_change::State::Landed { .. }
                | temper_engine_domain_forge_change::State::Red { .. }
                | temper_engine_domain_forge_change::State::Cleared { .. }
                | temper_engine_domain_forge_change::State::Uncleared { .. }
                | temper_engine_domain_forge_change::State::Ended => row.report.as_ref(),
            };
            c::Why::NoChange(c::first_line(words).into())
        }
        forge::Ending::Landed => unreachable!("landed changes have no unlanded reason"),
    }
}
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches a report section without a closure")]
pub fn report(
    task: &tasks::RunContext,
    forge: &forge::Domain,
    closer: &forge::CloserRow,
    words: &[u8],
    branch: Option<&[u8]>,
) -> c::Report {
    let subject = subject(task, closer.goal);
    let mut landed = List::uncapped();
    let mut unlanded = List::uncapped();
    let mut selections = List::uncapped();
    for number in forge.change_tasks() {
        if closer.superseded.contains(&number) {
            continue;
        }
        let row = forge.change(number).expect("enumerated change");
        let is_original = original(forge, subject, closer, row);
        let settlement = match subject {
            c::Subject::Goal(_) => closer.close_changes.contains(&number) || closer.catch_up_changes.contains(&number),
            c::Subject::Milestone(_) => false,
        };
        let landing = closer.landing_changes.contains(&number);
        if !is_original && !settlement && !landing {
            continue;
        }
        let Some(ended) = ending(row) else { continue };
        let title = if row.title.is_empty() { c::first_line(&row.body) } else { row.title.as_ref() };
        if ended == forge::Ending::Landed {
            let Some(pull) = row.pull else { continue };
            if !landing {
                let left = match c::left_section(&row.report) {
                    Some(left) => Some(left.into()),
                    None => None,
                };
                landed
                    .push(c::Landed { task: number, title: title.into(), pull, branch: row.base.clone(), left })
                    .expect("goal tree bounds report");
            }
            if let Some(repository) = forge.repository(row.repository)
                && row.base == repository.landing
            {
                selections.push(c::Selection { pull, line: None }).expect("goal tree bounds selections");
            }
        } else if !landing {
            unlanded
                .push(c::Unlanded { task: number, title: title.into(), why: why(row, ended) })
                .expect("goal tree bounds report");
        }
    }
    let concluded = match subject {
        c::Subject::Milestone(_) => {
            let counts = task.goal.as_ref().expect("the closer knows its milestone").ended_delegates;
            Some(c::Concluded { done: counts.done, failed: counts.failed, cancelled: counts.cancelled })
        }
        c::Subject::Goal(_) => None,
    };
    c::Report {
        goal: closer.goal,
        concluded,
        title: c::first_line(words).into(),
        landed: landed.into_boxed(),
        unlanded: unlanded.into_boxed(),
        goal_asked: closer.closer.goal_asked.clone(),
        goal_left: closer.closer.goal_left.clone(),
        landing: report_landing(forge, closer, branch),
        selections: selections.into_boxed(),
        goal_finish: if concluded.is_none() { goal_finish(task.goal.as_ref()) } else { None },
    }
}

fn report_landing(forge: &forge::Domain, closer: &forge::CloserRow, branch: Option<&[u8]>) -> c::Landing {
    match closer.closer.landing {
        Some(task) => match forge.change(task) {
            Some(row) => match &row.change.state {
                temper_engine_domain_forge_change::State::Landed { merge, .. }
                | temper_engine_domain_forge_change::State::Red { merge, .. }
                | temper_engine_domain_forge_change::State::Cleared { merge }
                | temper_engine_domain_forge_change::State::Uncleared { merge } => c::Landing::Landed {
                    pull: row.pull.expect("a landed change has its pull"),
                    base: row.base.clone(),
                    commit: forge::commit_text(merge),
                    repairs: row.repair_tasks.clone(),
                    resolutions: row.resolution_tasks.clone(),
                },
                temper_engine_domain_forge_change::State::Taking { .. }
                | temper_engine_domain_forge_change::State::Producing { .. }
                | temper_engine_domain_forge_change::State::Opening { .. }
                | temper_engine_domain_forge_change::State::Recreating { .. }
                | temper_engine_domain_forge_change::State::Reopening { .. }
                | temper_engine_domain_forge_change::State::Checking { .. }
                | temper_engine_domain_forge_change::State::Judging { .. }
                | temper_engine_domain_forge_change::State::Gating { .. }
                | temper_engine_domain_forge_change::State::CancellingGates { .. }
                | temper_engine_domain_forge_change::State::Ready { .. }
                | temper_engine_domain_forge_change::State::Preparing { .. }
                | temper_engine_domain_forge_change::State::Queued { .. }
                | temper_engine_domain_forge_change::State::First { .. }
                | temper_engine_domain_forge_change::State::Updating { .. }
                | temper_engine_domain_forge_change::State::WaitingProducer { .. }
                | temper_engine_domain_forge_change::State::Resolving { .. }
                | temper_engine_domain_forge_change::State::WaitingCopy { .. }
                | temper_engine_domain_forge_change::State::Repairing { .. }
                | temper_engine_domain_forge_change::State::Landing { .. }
                | temper_engine_domain_forge_change::State::Held { .. }
                | temper_engine_domain_forge_change::State::NoChange { .. }
                | temper_engine_domain_forge_change::State::Ended => c::Landing::Ended {
                    pull: row.pull,
                    task,
                    why: why(row, ending(row).expect("reported landing ended")),
                },
            },
            None => unreachable!("the closer retains its landing row"),
        },
        None => {
            if branch.is_some() {
                c::Landing::Held
            } else {
                c::Landing::NoBranch
            }
        }
    }
}

fn goal_finish(goal: Option<&GoalContext>) -> Option<c::GoalFinish> {
    match goal?.parked_result.as_ref()? {
        tasks::TaskResult::Report { words, .. }
        | tasks::TaskResult::Verdict { words, .. }
        | tasks::TaskResult::Change { words, .. }
        | tasks::TaskResult::NoChange { words, .. }
        | tasks::TaskResult::Approved { words: Some(words), .. } => Some(c::GoalFinish::Words(words.clone())),
        tasks::TaskResult::Failure { reason } => Some(c::GoalFinish::Failed(reason.clone())),
        tasks::TaskResult::Approved { words: None, .. } | tasks::TaskResult::Job { .. } => None,
    }
}

#[must_use]
pub fn report_hold_words(closer: &c::Closer) -> Box<[u8]> {
    const PREFIX: &[u8] = b"the goal's report leaves work undone: ";
    let bound = usize::try_from(tasks::HOLD_ACCOUNT_BYTES).expect("hold words bound");
    let line = closer.goal_left.as_deref().expect("a report hold names its Left line");
    let line = forge::text::fit(line, bound.saturating_sub(PREFIX.len()), "…".as_bytes());
    skein_lib::bytes::concat(&[PREFIX, &line])
}

/// Why the goal's routed findings hold its closer (temper/docs/design/domain/finding-acceptance.md, 5).
#[must_use]
pub fn acceptance_hold_words(project: u32, closer: &c::Closer) -> Box<[u8]> {
    const PREFIX: &[u8] = b"the goal's routed findings are neither claimed nor returned: ";
    const MORE: &[u8] = b", and ";
    const MORE_END: &[u8] = b" more";
    const END: &[u8] =
        b". Claim each with a change that names it, and its test where its proof needs one, or return it with why.";
    let bound = usize::try_from(tasks::HOLD_ACCOUNT_BYTES).expect("hold words bound");
    let mut words = List::uncapped();
    append(&mut words, PREFIX);
    let project = decimal(u64::from(project));
    let left = &closer.acceptance.left;
    for (index, &number) in left.iter().enumerate() {
        let separator: &[u8] = if index == 0 { b"" } else { b", " };
        let number = decimal(u64::from(number));
        let part = [separator, b"finding ", &project, b"/", &number];
        let mut needed = 0_usize;
        for bytes in part {
            needed = needed.saturating_add(bytes.len());
        }
        let remaining = left.len().saturating_sub(index).saturating_sub(1);
        let reserve = if remaining == 0 {
            0
        } else {
            let digits = decimal(skein_lib::len_u64(remaining));
            MORE.len().saturating_add(digits.len()).saturating_add(MORE_END.len())
        };
        if skein_lib::usize_of(words.len()).saturating_add(needed).saturating_add(reserve).saturating_add(END.len())
            > bound
        {
            append(&mut words, MORE);
            append(&mut words, &decimal(skein_lib::len_u64(left.len().saturating_sub(index))));
            append(&mut words, MORE_END);
            break;
        }
        for bytes in part {
            append(&mut words, bytes);
        }
    }
    append(&mut words, END);
    words.into_boxed()
}

#[must_use]
pub fn hold_words(
    task: &tasks::RunContext,
    forge: &forge::Domain,
    limits: &forge::Limits,
    closer: &forge::CloserRow,
    hold: c::Hold,
    merge_job: bool,
    default_attempts: u8,
) -> Box<[u8]> {
    let c::Hold::ClosingStep { step, change } = hold;
    if let Some(words) = catch_up::hold_words(task, forge, limits, closer, step, change, merge_job) {
        return words;
    }
    let mut words = List::uncapped();
    append(
        &mut words,
        match step {
            c::Step::Close => b"the close step's change T",
            c::Step::Land => b"the landing T",
            c::Step::CatchUp => unreachable!("a catch-up hold names the outdated close"),
        },
    );
    append(&mut words, &decimal(change));
    append(&mut words, b" ended ");
    let ended = match forge.change(change) {
        Some(row) => ending(row),
        None => None,
    };
    append_ending(&mut words, ended);
    let branch = match forge.change(change) {
        Some(row) => branch_reason(row.change.ended_held),
        None => None,
    };
    if let Some(reason) = branch {
        append(&mut words, b", held for its branch: ");
        append(&mut words, reason);
    } else {
        append(&mut words, b"; attempts ended without landing: ");
        append(&mut words, &decimal(u64::from(ended_count(forge, closer, step))));
        append(&mut words, b", the project's bound ");
        append(&mut words, &decimal(u64::from(attempt_bound(forge, task.project, default_attempts))));
    }
    words.into_boxed()
}
