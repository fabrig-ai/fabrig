//! The task's own procedure where nothing remains to await (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
use crate::domain::{Domain, publish, record, task_mut};
use crate::{Active, Class, EndedBy, Funder, Hold, Limits, Party, Phase, Request, Was};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, Queue, Writer};

/// Fixed words for the task's own closer (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
pub const CLOSER_WORDS: &[u8] = b"Close your requester: nothing more will come.";

fn funded_by_task(closer: &crate::TaskRecord, task: u64) -> bool {
    closer.funder == Funder::Task(task)
}

pub(crate) fn claim_numbers(domain: &Domain, task: u64) -> Option<crate::Numbers> {
    let row = record(domain, task)?;
    let mut numbers = row.numbers;
    if crate::run::run_attempt(&row.phase).is_none()
        && let Some(closer) = row.closer
        && let Some(closer) = record(domain, closer)
        && funded_by_task(closer, task)
    {
        numbers.reserved = numbers.reserved.checked_sub(crate::funders::available(closer.numbers)?)?;
    }
    Some(numbers)
}

pub(crate) fn yield_for_run(domain: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    let Some(row) = record(domain, task) else { return };
    let Some(number) = row.closer else { return };
    let closer = record(domain, number).expect("live closer");
    if !funded_by_task(closer, task) {
        return;
    }
    let numbers = closer.numbers;
    let floor = crate::funders::total(numbers)
        .expect("valid closer spend")
        .checked_add(numbers.reserved)
        .expect("valid closer reservations");
    // An overdrawn closer has no reservation to yield. Do not top it up on claim.
    if floor < numbers.budget {
        crate::funders::resize(domain, env, number, floor, out);
        publish(domain, env, number, out);
    }
}

/// An idle closer becomes due even if it is funded elsewhere or no funds remain to give
/// (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
pub(crate) fn take_available(domain: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    let Some(row) = record(domain, task) else { return };
    if row.phase != Phase::Active(Active::Idle) && row.phase != Phase::Waiting {
        return;
    }
    let Some(number) = row.closer else { return };
    let closer = record(domain, number).expect("live closer");
    let closing = match closer.phase {
        Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => true,
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => false,
    };
    if closing {
        return;
    }
    if funded_by_task(closer, task) {
        let left = crate::funders::available(row.numbers).expect("valid task balance");
        if left > 0 {
            let budget = closer.numbers.budget.checked_add(left).expect("closer within its task's budget");
            if crate::funders::can_resize(domain, number, budget) {
                crate::funders::resize(domain, env, number, budget, out);
                publish(domain, env, number, out);
            }
        }
    }
    crate::domain::wake_procedure(domain, env, number, out);
}

pub(crate) fn named(row: &crate::TaskRecord) -> bool {
    match row.flags.ended_by {
        EndedBy::Closer(_) => true,
        EndedBy::Result | EndedBy::Requester | EndedBy::Standing => false,
    }
}

impl Domain {
    /// A request for a closer may be stale by the time its number is allocated.
    #[must_use]
    pub fn closer_due(&self, task: u64) -> bool {
        let Some(row) = record(self, task) else { return false };
        named(row)
            && row.closer.is_none()
            && if crate::gathering::executor(row.executor()) {
                crate::gathering::ready(row)
            } else {
                crate::run::nothing_awaited(self, row, crate::run::NothingAwaitedFor::Closer)
            }
    }
}

pub(crate) fn ask(domain: &Domain, task: u64, out: &mut Queue<Request>) {
    if domain.closer_due(task) {
        out.push(Request::CloserDue { task });
    }
}

pub(crate) fn make(domain: &mut Domain, env: &Env<Limits>, task: u64, number: u64, out: &mut Queue<Request>) {
    if !domain.closer_due(task) {
        return;
    }
    let row = record(domain, task).expect("due closer has a live requester");
    let closer = match row.flags.ended_by {
        EndedBy::Closer(closer) => closer,
        EndedBy::Result | EndedBy::Requester | EndedBy::Standing => return,
    };
    let Some(spend) = crate::funders::available(row.numbers) else {
        refused(domain, env, task, Hold::Budget, b"funding", out);
        return;
    };
    if spend == 0 && domain.budgets == jig_domain_contract::settings::Budgets::On {
        refused(domain, env, task, Hold::Budget, b"funding", out);
        return;
    }
    if row.made.saturating_sub(1) >= row.authority.delegation.tasks {
        refused(domain, env, task, Hold::Budget, b"delegation allotment", out);
        return;
    }
    if row.authority.delegation.depth == 0 {
        refused(domain, env, task, Hold::Failures(Class::Permanent), b"depth", out);
        return;
    }
    let mut authority = row.authority.clone();
    authority.delegation.depth = authority.delegation.depth.saturating_sub(1);
    authority.budget.spend = spend;
    let member = crate::New {
        wake_mark: false,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        cadence: None,
        charter_scope: crate::CharterScope::Project,
        label: 0,
        flags: crate::Flags::PLAIN,
        number,
        project: row.project,
        executor: crate::Executor::Procedure { connector: closer.connector, code: closer.code },
        llm: None,
        spec: crate::Spec {
            job: None,
            asks: false,
            words: CLOSER_WORDS.into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: row.contract.clone(),
        authority,
        deadline: crate::Deadline::Named,
        numbers: crate::Numbers { budget: spend, spent: 0, spent_below: 0, reserved: 0 },
        funder: Funder::Task(task),
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: crate::WakePolicy::DEFAULT,
        recurring: None,
        tracked: None,
    };
    let batch: Box<[crate::New]> = Box::new([member]);
    // Jig makes the closer as machinery for the task, not as a delegate on a recipe edge.
    if let Err(problem) =
        crate::batch::check(domain, &env.limits, Party::Task(task), &batch, false, &[], crate::RecipeOrigin::Procedure)
    {
        let why = if problem.why == crate::Refusal::Funding { Hold::Budget } else { Hold::Failures(Class::Permanent) };
        refused(domain, env, task, why, &problem.why.words(), out);
        return;
    }
    // Admission marks this exact child as generated before its first publication.
    task_mut(domain, task).expect("closer's requester live").record.closer = Some(number);
    let _made = crate::domain::make_admitted(
        domain,
        env,
        Party::Task(task),
        crate::MakeOrigin::Ordinary(None),
        batch,
        &[],
        out,
    );
    publish(domain, env, task, out);
}

fn refused(domain: &mut Domain, env: &Env<Limits>, task: u64, why: Hold, reason: &[u8], out: &mut Queue<Request>) {
    let gathering = crate::gathering::executor(record(domain, task).expect("closer's requester live").executor());
    let source = if gathering { Some(Box::new(explain(b"Closer making refused: ", reason, b""))) } else { None };
    task_mut(domain, task).expect("closer's requester live").record.phase =
        Phase::Held { was: Was::Active(Active::Due), why, source };
    publish(domain, env, task, out);
}

fn explain(first: &[u8], middle: &[u8], last: &[u8]) -> crate::HoldSource {
    let length = first.len().saturating_add(middle.len()).saturating_add(last.len());
    assert!(length <= skein_lib::length::usize_of(crate::REASON_BYTES), "bounded closer explanation");
    let mut words = Writer::new(length);
    for part in [first, middle, last] {
        words.put(part).expect("measured closer explanation");
    }
    crate::HoldSource::Preparation { words: words.finish() }
}

/// A parked finish awaits the cancellation it ordered, not another run to judge it.
pub(crate) fn wake_for_delegate(row: &crate::TaskRecord, delegate: u64, ending: &crate::Ending) -> bool {
    match ending {
        crate::Ending::Cancelled { by, reason, .. } => {
            *by != Party::Task(row.number)
                || !reason.is_empty()
                || row.closer == Some(delegate)
                || !finish_cancelling(row)
        }
        crate::Ending::Done(_) | crate::Ending::Failed { .. } => true,
    }
}

fn finish_cancelling(row: &crate::TaskRecord) -> bool {
    match &row.phase {
        Phase::Active(Active::Idle) => row.parked_result().is_some(),
        Phase::Closing(crate::Closing { ending: crate::Ending::Done(_), .. })
        | Phase::Held { was: Was::Closing(crate::Closing { ending: crate::Ending::Done(_), .. }), .. } => true,
        Phase::Active(_) | Phase::Waiting | Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => false,
    }
}

pub(crate) fn ended(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    closer: u64,
    ending: &crate::Ending,
    out: &mut Queue<Request>,
) {
    let row = &mut task_mut(domain, task).expect("closer's requester live").record;
    if row.closer != Some(closer) {
        return;
    }
    row.closer = None;
    match row.phase {
        Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => return,
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => {}
    }
    if crate::gathering::executor(row.executor()) {
        row.phase = gathering_end(row, closer, ending, &env.limits);
        return;
    }
    let attempt = crate::run::run_attempt(&row.phase);
    match ending {
        crate::Ending::Done(result) => {
            row.phase = Phase::Closing(crate::Closing {
                stage: match attempt {
                    Some(attempt) => crate::Stage::Run { attempt },
                    None => crate::Stage::Delegates,
                },
                ending: crate::Ending::Done(result.clone()),
            });
            if let Some(attempt) = attempt {
                out.push(Request::Stop { task, attempt });
            }
        }
        crate::Ending::Failed { reason } => {
            let run = row.run_mut().expect("only an agent or a gathering names a closer");
            crate::failures::add_try(&mut run.tries, Class::Run);
            if run.tries.run > env.limits.retries.run.retries {
                row.phase = Phase::Closing(crate::Closing {
                    stage: match attempt {
                        Some(attempt) => crate::Stage::Run { attempt },
                        None => crate::Stage::Delegates,
                    },
                    ending: crate::Ending::Failed { reason: crate::failed::closer(reason, &env.limits) },
                });
                if let Some(attempt) = attempt {
                    out.push(Request::Stop { task, attempt });
                }
            }
        }
        crate::Ending::Cancelled { .. } => {}
    }
}

fn gathering_end(row: &crate::TaskRecord, closer: u64, ending: &crate::Ending, limits: &Limits) -> Phase {
    let (why, words): (Hold, &[u8]) = match ending {
        crate::Ending::Done(result) if crate::run::valid_result(&row.contract, result, limits) => {
            return Phase::Closing(crate::Closing { stage: crate::Stage::Delegates, ending: ending.clone() });
        }
        crate::Ending::Done(_) => (Hold::Failures(Class::Invalid), b" returned a result outside the contract"),
        crate::Ending::Failed { .. } => (Hold::Failures(Class::Permanent), b" failed"),
        crate::Ending::Cancelled { .. } => (Hold::Failures(Class::Permanent), b" was cancelled"),
    };
    let number = Decimal::of(closer);
    Phase::Held {
        was: Was::Active(Active::Due),
        why,
        source: Some(Box::new(explain(b"Closer ", number.as_bytes(), words))),
    }
}

/// Project the closer's waits before the batch is admitted, and apply the same projection at making.
#[expect(clippy::result_large_err, reason = "batch admission retains its exact bounded refusal")]
pub(crate) fn with_work(
    domain: &Domain,
    limits: &Limits,
    creator: Party,
    batch: &[crate::New],
    at: skein_lib::Wall,
) -> Result<Option<crate::TaskRecord>, crate::Problem> {
    let parent = match creator {
        Party::Task(task) => task,
        Party::Person(_) | Party::Deployment { .. } => return Ok(None),
    };
    let Some(parent) = record(domain, parent) else { return Ok(None) };
    let Some(closer) = parent.closer else { return Ok(None) };
    let Some(row) = record(domain, closer) else { return Ok(None) };
    match row.phase {
        Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => {
            return Err(crate::Problem::new(Some(closer), crate::Refusal::State));
        }
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => {}
    }
    let mut dependencies = skein_lib::List::with_capacity(limits.dependencies);
    let mut waiting = skein_lib::List::with_capacity(limits.dependencies);
    let mut added = skein_lib::List::with_capacity(limits.dependencies);
    for dependency in &row.dependencies {
        dependencies.push(*dependency).expect("bounded dependencies");
    }
    for dependency in &row.waiting_on {
        waiting.push(*dependency).expect("bounded pending dependencies");
    }
    for entry in &row.added {
        added.push(entry.clone()).expect("bounded added dependencies");
    }
    let mut changed = false;
    for member in batch {
        if member.number == closer {
            continue;
        }
        if dependencies.as_slice().contains(&member.number) {
            continue;
        }
        if dependencies.push(member.number).is_err() {
            return Err(crate::Problem::new(Some(closer), crate::Refusal::Dependencies));
        }
        waiting.push(member.number).expect("pending dependencies bounded by dependencies");
        added.push(crate::Added { task: member.number, at, by: creator }).expect("added bounded by dependencies");
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    let Some(revision) = row.revisions.spec.checked_add(1) else {
        return Err(crate::Problem::new(Some(closer), crate::Refusal::State));
    };
    let mut row = row.clone();
    row.dependencies = dependencies.into_boxed();
    row.waiting_on = waiting.into_boxed();
    row.added = added.into_boxed();
    row.revisions.spec = revision;
    Ok(Some(row))
}
