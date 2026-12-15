//! Task lines count ordinary delegates by what runs for them (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
use crate::tests::*;
use fixtures::{make_batch, restore};

const OWNER: u64 = 1;
const PARENT: u64 = 1;
const QUESTION: u64 = 1;
const ONE_DELEGATE: u32 = 1;
const DIRECT_BUDGET: u64 = 10;
const SUBPART_BUDGET: u64 = 3;
const PROCEDURE: tasks::Executor = tasks::Executor::Procedure { connector: 1, code: 1 };
const IDLE: tasks::Phase = tasks::Phase::Active(tasks::Active::Idle);

fn row(core: &Core, number: u64) -> tasks::TaskRecord {
    core.tasks.task(number).expect("admitted fixture task").clone()
}

fn make_children(core: &mut Core, limits: &Limits, parent: u64, children: &[u64], budget: u64) {
    let mut batch = List::with_capacity(limits.tasks.batch);
    for &number in children {
        let mut child = new_row(core, number, tasks::Funder::Task(parent), None);
        child.numbers.budget = budget;
        child.authority.budget.spend = budget;
        batch.push(child).expect("bounded fixture batch");
    }
    make_batch(core, limits, tasks::Party::Task(parent), batch.into_boxed());
}

fn tree(children: &[u64]) -> (Core, Limits) {
    let (mut core, limits) = tree_core();
    let root = new_row(&core, PARENT, tasks::Funder::Period { project: 1, period: 1 }, None);
    make_batch(&mut core, &limits, tasks::Party::Person(OWNER), Box::new([root]));
    make_children(&mut core, &limits, PARENT, children, DIRECT_BUDGET);
    (core, limits)
}

fn pair(delegate: u64) -> (Core, Limits, tasks::TaskRecord, tasks::TaskRecord) {
    let (core, limits) = tree(&[delegate]);
    let parent = row(&core, PARENT);
    let child = row(&core, delegate);
    (core, limits, parent, child)
}

fn ask(row: &mut tasks::TaskRecord, offer: Option<tasks::QuestionOffer>) {
    row.questions = Box::new([tasks::QuestionCredit {
        number: QUESTION,
        answerer: row.requester,
        asked: row.requester,
        line: row.activity,
        offer,
        passed: None,
    }]);
}

fn ask_party(row: &mut tasks::TaskRecord) {
    ask(
        row,
        Some(tasks::QuestionOffer {
            holder: tasks::EscalationHolder::Person(OWNER),
            since: Wall::EPOCH,
            relay: None,
            holding: None,
            context: None,
        }),
    );
}

fn line(core: &Core, limits: &Limits, number: u64) -> TaskLine {
    task_line(core, limits, OWNER, core.tasks.task(number).expect("live fixture task"), None).expect("visible line")
}

#[test]
fn a_task_line_counts_only_ordinary_work_and_what_waits() {
    const KEPT: u64 = 3;
    const KEPT_WITH_WORK: u64 = 4;
    const IDLE_WITH_WORK: u64 = 5;
    const HELD: u64 = 6;
    const PARTY_WAIT: u64 = 7;
    const NOT_STARTED: u64 = 8;
    const CLOSER: u64 = 9;
    const KEPT_WORK: u64 = 10;
    const IDLE_WORK: u64 = 11;
    const ALL_DIRECT: u32 = 7; // Six ordinary delegates and the closer.
    const ORDINARY: u32 = 6;
    const RUNNING: u32 = 2; // The two parts with work below them.
    const WAITING: u32 = 4; // Kept with no work, held, party wait, not started.
    const TREE_TASKS: u32 = 10; // Parent, seven direct delegates, and two subparts.

    let (mut core, mut limits) = tree(&[KEPT, KEPT_WITH_WORK, IDLE_WITH_WORK, HELD, PARTY_WAIT, NOT_STARTED, CLOSER]);
    make_children(&mut core, &limits, KEPT_WITH_WORK, &[KEPT_WORK], SUBPART_BUDGET);
    make_children(&mut core, &limits, IDLE_WITH_WORK, &[IDLE_WORK], SUBPART_BUDGET);
    limits.tasks.tree_tasks = TREE_TASKS;
    let mut parent = row(&core, PARENT);
    parent.closer = Some(CLOSER);
    let mut closer = row(&core, CLOSER);
    closer.purpose = tasks::TaskPurpose::Closer;
    let [mut kept, mut kept_with_work, mut idle, mut held, mut party, mut not_started] =
        [KEPT, KEPT_WITH_WORK, IDLE_WITH_WORK, HELD, PARTY_WAIT, NOT_STARTED].map(|number| row(&core, number));
    for record in [&mut kept, &mut kept_with_work, &mut not_started] {
        record.dependencies = Box::new([HELD]);
        record.waiting_on = Box::new([HELD]);
    }
    kept_with_work.part = tasks::ExecutorPart::new(PROCEDURE);
    idle.part = tasks::ExecutorPart::new(PROCEDURE);
    for record in [&mut kept, &mut kept_with_work, &mut idle, &mut party] {
        record.phase = IDLE;
    }
    not_started.phase = tasks::Phase::Waiting;
    held.phase =
        tasks::Phase::Held { why: tasks::Hold::Budget, source: None, was: tasks::Was::Active(tasks::Active::Due) };
    ask_party(&mut party);
    let [kept_work, idle_work] = [KEPT_WORK, IDLE_WORK].map(|number| row(&core, number));
    let mut records = List::allocated(TREE_TASKS);
    for record in
        [parent, kept, kept_with_work, idle, held].into_iter().chain([party, not_started, closer, kept_work, idle_work])
    {
        records.push(record).expect("bounded fixture tree");
    }
    restore(&mut core, &limits, records.into_boxed());
    let parent = line(&core, &limits, PARENT);
    assert_eq!(
        parent.ordinary_delegates,
        OrdinaryDelegates { done: 0, running: RUNNING, waiting: WAITING, total: ORDINARY }
    );
    assert_eq!(parent.delegates_total, ALL_DIRECT, "the all-delegate tally still includes the closer");
}

#[test]
fn an_own_question_waits_except_during_a_live_turn() {
    const ASKER: u64 = 3;
    const ATTEMPT: u64 = 1;
    let (mut core, limits, parent, mut asker) = pair(ASKER);
    ask(&mut asker, None);
    for (phase, waiting, running) in
        [(IDLE, ONE_DELEGATE, 0), (tasks::Phase::Active(tasks::Active::Running { attempt: ATTEMPT }), 0, ONE_DELEGATE)]
    {
        asker.phase = phase.clone();
        asker.attempt = ATTEMPT;
        asker.run_mut().unwrap().run_since = Some(Wall::EPOCH);
        restore(&mut core, &limits, Box::new([parent.clone(), asker.clone()]));
        assert_eq!(
            line(&core, &limits, PARENT).ordinary_delegates,
            OrdinaryDelegates { done: 0, running, waiting, total: ONE_DELEGATE },
            "{phase:?}"
        );
    }
}

#[test]
fn a_delegate_without_a_blocking_wait_counts_as_running() {
    const WORK: u64 = 2;
    let (mut core, limits, parent, mut work) = pair(WORK);
    for phase in [
        tasks::Phase::Active(tasks::Active::Due),
        IDLE,
        tasks::Phase::Closing(tasks::Closing {
            stage: tasks::Stage::Effects,
            ending: tasks::Ending::Done(tasks::TaskResult::Report { raised: Box::new([]), words: Box::new([]) }),
        }),
    ] {
        work.phase = phase.clone();
        restore(&mut core, &limits, Box::new([parent.clone(), work.clone()]));
        assert_eq!(
            line(&core, &limits, PARENT).ordinary_delegates,
            OrdinaryDelegates { running: ONE_DELEGATE, total: ONE_DELEGATE, ..OrdinaryDelegates::ZERO },
            "{phase:?}"
        );
    }
}

#[test]
fn a_party_wait_counts_only_without_reported_live_delegates() {
    const WORK: u64 = 2;
    const ASKER: u64 = 3;
    const GATHERING: tasks::Executor = tasks::Executor::Procedure { connector: RECURRING, code: crate::GATHERING };
    let (mut core, limits) = tree(&[WORK]);
    make_children(&mut core, &limits, WORK, &[ASKER], SUBPART_BUDGET);
    let parent = row(&core, PARENT);
    let mut work = row(&core, WORK);
    work.phase = IDLE;
    let mut asker = row(&core, ASKER);
    asker.application_delegate = true;
    asker.phase = IDLE;
    ask_party(&mut asker);
    for (executor, waiting, running) in [(PROCEDURE, 0, ONE_DELEGATE), (GATHERING, ONE_DELEGATE, 0)] {
        work.part = tasks::ExecutorPart::new(executor);
        restore(&mut core, &limits, Box::new([parent.clone(), work.clone(), asker.clone()]));
        assert_eq!(
            line(&core, &limits, PARENT).ordinary_delegates,
            OrdinaryDelegates { done: 0, running, waiting, total: ONE_DELEGATE },
            "{executor:?}"
        );
    }
}
