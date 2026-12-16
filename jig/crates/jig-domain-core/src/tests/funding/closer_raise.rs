//! An owner can widen a closer without funding its task's runs (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
use crate::tests::{
    acts::{amend_task, ask_now, ask_with_outputs, sign_in},
    request_context::{CLOSER_START, activation, closable_task},
    runs::spend::{claim, ready_worker},
    *,
};
use contract::requests::ApplicationScope;
use tasks::{Active, End, Funder, Hold, Numbers, Phase};

const TASK: u64 = 1;
const CLOSER: u64 = 2;
const PROJECT: u32 = 1;
const OWNER: u64 = 1;
const PERIOD_NUMBER: u64 = 1;
const PERIOD: Funder = Funder::Period { project: PROJECT, period: PERIOD_NUMBER };
const POOL: Funder = Funder::Pool { project: PROJECT, person: OWNER, period: PERIOD_NUMBER };
const FIRST_RUN: u64 = 1;
const SECOND_RUN: u64 = 2;
const REPLY: Token = Token::new(40);
const AMEND_KEY: u8 = 10;
const WAKE_KEY: u8 = 11;
const RELEASE_KEY: u8 = 12;

const TASK_BUDGET: u64 = 100; // new_row's period-funded task
const POOL_BUDGET: u64 = 400;
const FIRST_RUN_SPEND: u64 = 10;
const CLOSER_BUDGET: u64 = TASK_BUDGET - FIRST_RUN_SPEND;
const CLOSER_SPEND_BEFORE_RAISE: u64 = 5;
const RAISED_BUDGET: u64 = 150;
const NEW_RESERVATION: u64 = RAISED_BUDGET - CLOSER_SPEND_BEFORE_RAISE;
const SECOND_RUN_RESERVATION: u64 = (CLOSER_BUDGET - CLOSER_SPEND_BEFORE_RAISE) / 2;
const SECOND_RUN_SPEND: u64 = 20;
const CLOSER_SPEND_AFTER_RAISE: u64 = 7;
const RESULT: &[u8] = b"Nothing more remains.";

fn owner_with_worker() -> (Core, Limits) {
    let (mut core, limits) = tree_core();
    core.lifecycle.set_opened_for_test(true);
    sign_in(&mut core, &limits);
    ready_worker(&mut core, &limits);
    (core, limits)
}

fn row(core: &Core, number: u64) -> &tasks::TaskRecord {
    core.tasks.task(number).expect("live fixture task")
}

fn ledger(core: &Core, funder: Funder) -> Numbers {
    core.tasks.funding(funder).expect("fixture ledger").numbers
}

fn assert_conserved(core: &Core) {
    for funder in [Funder::Task(TASK), POOL, PERIOD] {
        let (reserved, mut expected) = match funder {
            Funder::Task(number) => match core.tasks.task(number) {
                Some(row) => (row.numbers.reserved, row.run_reserved()),
                None => (0, 0),
            },
            Funder::Pool { .. } => (ledger(core, funder).reserved, 0),
            Funder::Period { .. } => (ledger(core, funder).reserved, ledger(core, POOL).budget),
            Funder::Recurring { .. } => unreachable!("no recurring funding in this fixture"),
        };
        for number in [TASK, CLOSER] {
            if let Some(row) = core.tasks.task(number)
                && row.funder == funder
            {
                expected = expected.checked_add(row.numbers.budget).expect("fixture reservations fit");
            }
        }
        assert_eq!(reserved, expected, "conservation for {funder:?}");
    }
}

fn task(core: &mut Core, limits: &Limits, event: tasks::Event) -> Queue<Output> {
    step(core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits }, CoreEvent::Tasks(event))
}

fn park(core: &mut Core, limits: &Limits, attempt: u64, spent: u64) {
    let parked = activation(core, limits, attempt, End::Parked, spent);
    drop(task(core, limits, parked));
    assert_eq!(row(core, TASK).phase, Phase::Active(Active::Idle));
    assert_conserved(core);
}

fn step_closer(core: &mut Core, limits: &Limits, end: StepEnd) -> Queue<Output> {
    let (_, _, step) = core.tasks.procedure_due(CLOSER).expect("due closer");
    let context = core.tasks.run_context(CLOSER).expect("closer context");
    core.tasks.offer_procedure(&context);
    let read = core.tasks.procedure_offered(CLOSER);
    task(
        core,
        limits,
        tasks::Event::Procedure {
            reads_project: false,
            reply_to: ReplyTo::new(REPLY),
            task: CLOSER,
            step,
            read,
            decision: tasks::ProcedureDecision::new(end),
        },
    )
}

fn wait(core: &mut Core, limits: &Limits) -> Queue<Output> {
    let out = step_closer(core, limits, StepEnd::Wait);
    assert_eq!(row(core, CLOSER).phase, Phase::Active(Active::Idle));
    assert_conserved(core);
    out
}

fn saved_live(mut out: Queue<Output>, number: u64) -> Box<tasks::TaskRecord> {
    let mut saved = None;
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) = output
            && row.number == number
        {
            saved = Some(row);
        }
    }
    saved.expect("the decision saves the task")
}

fn charge_closer(core: &mut Core, limits: &Limits, maximum: u64) {
    send_task(core, limits, tasks::Event::ChargeEffect { funder: Funder::Task(CLOSER), maximum });
    assert_conserved(core);
}

fn raise() -> (Core, Limits, Numbers, Box<tasks::TaskRecord>) {
    let (mut core, limits) = owner_with_worker();
    send_task(
        &mut core,
        &limits,
        tasks::Event::CarvePool {
            reply_to: ReplyTo::new(REPLY),
            project: PROJECT,
            person: OWNER,
            period: PERIOD_NUMBER,
            budget: POOL_BUDGET,
        },
    );
    let new = closable_task(&mut core, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(OWNER), Box::new([new]));
    core.counters.deployment.tasks = TASK;
    assert_conserved(&core);
    claim(&mut core, &limits);
    assert_conserved(&core);
    park(&mut core, &limits, FIRST_RUN, FIRST_RUN_SPEND);
    drop(wait(&mut core, &limits));
    assert_eq!(row(&core, CLOSER).numbers.budget, CLOSER_BUDGET);
    assert_eq!(row(&core, CLOSER).funder, Funder::Task(TASK));
    charge_closer(&mut core, &limits, CLOSER_SPEND_BEFORE_RAISE);
    let before = row(&core, TASK).numbers;
    let pool_before = ledger(&core, POOL);

    let authority = tasks_authority(&row(&core, CLOSER).authority);
    let mut authority = authority_to_people(&authority).expect("closer authority fits");
    authority.spend = RAISED_BUDGET;
    let mut change = fixtures::person_unchanged(b"Raise the closer's spend.");
    change.authority = Some(authority);
    assert_eq!(
        amend_task(&mut core, &limits, AMEND_KEY, CLOSER, change),
        people::Outcome::Amended { task: CLOSER, released: false }
    );
    assert_eq!(row(&core, CLOSER).funder, POOL);
    assert_eq!(row(&core, CLOSER).numbers, Numbers { budget: NEW_RESERVATION, spent: 0, spent_below: 0, reserved: 0 });
    assert_eq!(
        row(&core, TASK).numbers.reserved,
        before.reserved.checked_sub(CLOSER_BUDGET).expect("task reserved the old closer budget")
    );
    assert_eq!(row(&core, TASK).numbers.spent_below, CLOSER_SPEND_BEFORE_RAISE);
    assert_eq!(
        ledger(&core, POOL).reserved,
        pool_before.reserved.checked_add(NEW_RESERVATION).expect("pool reservations fit")
    );
    assert_conserved(&core);
    // The amendment wakes the closer too. Let it wait again so the next run's wake is observable.
    let closer = saved_live(wait(&mut core, &limits), CLOSER);
    (core, limits, pool_before, closer)
}

fn wake(core: &mut Core, limits: &Limits) -> Box<tasks::TaskRecord> {
    let (outcome, out) = ask_with_outputs(
        core,
        limits,
        WAKE_KEY,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            ops::Op::Message {
                task: TASK,
                words: b"Please reconsider.".as_slice().into(),
                kind: ops::MessageKind::Words,
            },
        ),
    );
    let people::Outcome::Said { task: TASK, .. } = outcome else { panic!("wake message refused: {outcome:?}") };
    assert_eq!(row(core, TASK).phase, Phase::Active(Active::Due));
    assert_conserved(core);
    saved_live(out, TASK)
}

fn restart(source: &Core, limits: &Limits, rows: [Box<tasks::TaskRecord>; 2]) -> Core {
    let (mut core, _) = owner_with_worker();
    core.tasks = fixtures::fresh_tasks(&core, limits);
    core.tasks.set_kept_starts(Box::new([CLOSER_START]));
    core.counters.deployment = source.counters.deployment;
    for (_, ledger) in source.tasks.funding_records() {
        send_task(&mut core, limits, tasks::Event::Restore { record: tasks::Stored::Ledger(*ledger) });
        assert_eq!(core.tasks.funding(ledger.funder), Some(ledger));
    }
    for row in rows {
        send_task(&mut core, limits, tasks::Event::Restore { record: tasks::Stored::Live(row) });
    }
    send_task(&mut core, limits, tasks::Event::Check);
    assert!(core.tasks.checked(), "{:?}", core.tasks.restore_failure());
    drop(task(&mut core, limits, tasks::Event::Restored));
    for number in [TASK, CLOSER] {
        let before = row(source, number);
        let restored = row(&core, number);
        assert_eq!(
            (&restored.phase, restored.funder, restored.numbers),
            (&before.phase, before.funder, before.numbers)
        );
    }
    assert_conserved(&core);
    core
}

fn run_and_close(core: &mut Core, limits: &Limits, pool_before: Numbers) {
    let task_before = row(core, TASK).numbers;
    let closer_before = row(core, CLOSER).numbers;
    let pool_raised = ledger(core, POOL);
    assert_eq!(claim(core, limits), SECOND_RUN_RESERVATION);
    assert_eq!(
        row(core, TASK).numbers.reserved,
        task_before.reserved.checked_add(SECOND_RUN_RESERVATION).expect("run reservation fits")
    );
    assert_eq!(row(core, CLOSER).numbers, closer_before);
    assert_eq!(ledger(core, POOL), pool_raised);
    assert_conserved(core);

    park(core, limits, SECOND_RUN, SECOND_RUN_SPEND);
    assert_eq!(row(core, CLOSER).numbers, closer_before);
    assert_eq!(row(core, CLOSER).phase, Phase::Active(Active::Due));
    assert_eq!(row(core, CLOSER).due_reason, tasks::Why::Changed);
    assert_eq!(ledger(core, POOL), pool_raised);

    let closer_line = task_line(core, limits, OWNER, row(core, CLOSER), None).expect("live closer line");
    let parent_line = task_line(core, limits, OWNER, row(core, TASK), None).expect("live parent line");
    assert!(closer_line.closer);
    assert_eq!(parent_line.delegates_total, 1);
    assert_eq!(parent_line.ordinary_delegates, OrdinaryDelegates::ZERO);

    charge_closer(core, limits, CLOSER_SPEND_AFTER_RAISE);
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: RESULT.into() };
    let out = step_closer(core, limits, StepEnd::Result(result.clone()));
    for number in [TASK, CLOSER] {
        assert!(core.tasks.task(number).is_none(), "task {number} ended");
        let mut ended = None;
        let mut summary = None;
        for output in &out {
            if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Summary(row))))) = output
                && row.number == number
            {
                assert!(summary.replace(row).is_none(), "one summary per task");
            }
            if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ended(row))))) = output
                && row.number == number
            {
                assert!(ended.replace(row).is_none(), "one ending per task");
            }
        }
        let ended = ended.expect("saved normal ending");
        assert_eq!(ended.phase, Phase::Ended(tasks::Ending::Done(result.clone())));
        assert_eq!(ended.numbers.reserved, 0);
        let ended_line = task_line(core, limits, OWNER, ended, None).expect("ended line");
        let summary_line = task_line_from_summary(core, limits, OWNER, summary.expect("saved summary"))
            .expect("summary line without its record");
        for line in [ended_line, summary_line] {
            let is_closer = number == CLOSER;
            assert_eq!(line.closer, is_closer);
            let all = u32::from(!is_closer);
            assert_eq!((line.delegates_done, line.delegates_total), (all, all));
            assert_eq!(line.ordinary_delegates, OrdinaryDelegates::ZERO);
        }
    }
    let pool = ledger(core, POOL);
    assert_eq!(pool.reserved, pool_before.reserved);
    assert_eq!(
        pool.spent_below,
        pool_before.spent_below.checked_add(CLOSER_SPEND_AFTER_RAISE).expect("pool spend fits")
    );
    assert_eq!(ledger(core, PERIOD).spent_below, FIRST_RUN_SPEND + SECOND_RUN_SPEND + CLOSER_SPEND_BEFORE_RAISE);
    assert_conserved(core);
}

#[test]
fn an_owners_closer_raise_survives_its_tasks_run_and_close() {
    let (mut core, limits, pool_before, _) = raise();
    drop(wake(&mut core, &limits));
    run_and_close(&mut core, &limits, pool_before);
}

#[test]
fn a_woken_task_runs_and_closes_after_reopening_its_closer_raise() {
    let (mut core, limits, pool_before, closer) = raise();
    let woken = wake(&mut core, &limits);
    let mut restored = restart(&core, &limits, [woken, closer]);
    run_and_close(&mut restored, &limits, pool_before);
}

#[test]
fn an_owner_releases_a_reopened_task_with_a_raised_closer() {
    let (mut core, limits, pool_before, closer) = raise();
    drop(wake(&mut core, &limits));
    let out = task(&mut core, &limits, tasks::Event::HoldTask { task: TASK, why: Hold::Budget });
    assert_conserved(&core);
    let mut restored = restart(&core, &limits, [saved_live(out, TASK), closer]);
    let revision = row(&restored, TASK).revisions.hold;
    assert_eq!(
        ask_now(
            &mut restored,
            &limits,
            RELEASE_KEY,
            people::PartyIntent::one(
                ApplicationScope::Project(PROJECT),
                ops::Op::Release { task: TASK, revision, again: None },
            ),
        ),
        people::Outcome::Released { task: TASK }
    );
    assert_conserved(&restored);
    run_and_close(&mut restored, &limits, pool_before);
}
