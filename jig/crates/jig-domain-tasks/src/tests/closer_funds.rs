//! A closer's funds follow its task's runs while its task funds it (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
use super::revisions::{Harness, amendment, task, to};
use crate::{
    Active, AuthorityExecutor, Cause, Closer, End, EndedBy, Event, Executor, Funder, Key, New, Numbers, Party, Phase,
    Problem, ProcedureDecision, Reasons, Refusal, Request, StepEnd, Stored, TaskResult, Why,
};
use skein_lib::Queue;

mod census;
mod forced;

const TASK: u64 = 1;
const CLOSER: u64 = 2;
const ENDED: u64 = 3;
const LIVE: u64 = 4;
const ANCESTOR: u64 = 5;
const PROJECT: u32 = 1;
const OWNER: u64 = 9;
const PERIOD: u64 = 0;
const POOL: Funder = Funder::Pool { project: PROJECT, person: OWNER, period: PERIOD };
const DELEGATION: [AuthorityExecutor; 2] = [AuthorityExecutor::Charter(1), AuthorityExecutor::Procedure(6)];

const TASK_BUDGET: u64 = 1_000;
const FIRST_RUN_SPEND: u64 = 10;
const CLOSER_BUDGET: u64 = TASK_BUDGET - FIRST_RUN_SPEND;
const RAISED_BUDGET: u64 = 1_500;
// Leave room for an erroneous transfer of the task's funds, so the test detects the resize itself.
const POOL_BUDGET: u64 = RAISED_BUDGET + TASK_BUDGET;
const ANCESTOR_BUDGET: u64 = TASK_BUDGET + RAISED_BUDGET;
const RUN_BUDGET: u64 = 300;
const RUN_SPEND: u64 = 100;
const CLOSER_SPEND_BEFORE_RAISE: u64 = 20;
const CLOSER_SPEND_AFTER_RAISE: u64 = 30;

fn prepare(h: &mut Harness, number: u64) -> Box<crate::RunContext> {
    let row = h.domain.task(number).expect("fixture task");
    if row.phase == Phase::Active(Active::Idle) {
        let message = row.last_message.checked_add(1).expect("fixture message");
        h.send(Event::Message {
            reply_to: to(),
            project: PROJECT,
            operation: crate::Message {
                task: number,
                word: crate::Word {
                    forced: false,
                    number: message,
                    from: row.requester,
                    kind: crate::MessageKind::Words,
                    words: Box::from(&b"Judge again."[..]),
                    at: h.env.wall,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                },
            },
        });
    }
    let context = h.domain.run_context(number).expect("fixture run context");
    h.send(Event::Prepare { reply_to: to(), task: number });
    context
}

fn claim(number: u64, attempt: u64, budget: u64, reasons: Reasons) -> Event {
    Event::Claim {
        sources: None,
        fresh: None,
        reply_to: to(),
        task: number,
        attempt,
        budget,
        session_end: None,
        resumed: false,
        account: None,
        writes: Box::new([]),
        reasons,
        offered: Reasons::EMPTY,
    }
}

fn begin(h: &mut Harness, number: u64, budget: u64, context: &crate::RunContext) -> u64 {
    let attempt = context.previous_attempt.checked_add(1).expect("fixture attempt");
    h.send(claim(number, attempt, budget, context.reasons));
    h.send(Event::Started { task: number, attempt });
    assert_eq!(h.domain.task(number).expect("claimed task").phase, Phase::Active(Active::Running { attempt }));
    attempt
}

pub(super) fn start(h: &mut Harness, number: u64, budget: u64) {
    let context = prepare(h, number);
    let attempt = begin(h, number, budget, &context);
    if let Some(word) = context.inbox.last() {
        h.send(Event::Turn {
            reply_to: to(),
            task: number,
            attempt,
            turn: 1,
            read: Some(word.number),
            offered: Some(word.number),
            outstanding: Box::new([word.number]),
            holding_offers: Box::new([]),
            refused: Box::new([]),
            cumulative: 0,
        });
        // This fixture handles its wake words before returning funds to the closer.
        h.send(Event::RecordWords { reply_to: to(), task: number, messages: Box::new([word.number]) });
        assert!(h.domain.task(number).expect("read inbox").inbox.is_empty());
    }
}

pub(super) fn answer(h: &mut Harness, number: u64, spent: u64, end: End) {
    let attempt = h.domain.task(number).expect("running task").attempt;
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: number,
        attempt,
        end,
        saved: None,
        cause: Cause::Priced { cumulative: spent },
        stopped: crate::RunStop::empty(),
    });
}

fn step(h: &mut Harness, task: u64, decision: ProcedureDecision, expected: &Request) {
    let (_, _, step) = h.domain.procedure_due(task).expect("due procedure");
    let context = h.domain.run_context(task).expect("procedure context");
    h.domain.offer_procedure(&context);
    let read = h.domain.procedure_offered(task);
    let out = h.send(Event::Procedure { reads_project: false, reply_to: to(), task, step, read, decision });
    assert!(out.contains(expected), "{out:?}");
}

fn step_closer(h: &mut Harness, end: StepEnd) {
    step(h, CLOSER, ProcedureDecision::new(end), &Request::Done { reply_to: to() });
}

fn wait(h: &mut Harness) {
    step_closer(h, StepEnd::Wait);
    assert_eq!(h.domain.task(CLOSER).expect("waiting closer").phase, Phase::Active(Active::Idle));
}

fn task_with_closer() -> New {
    let mut new = task(TASK, &[]);
    new.flags.ended_by = EndedBy::Closer(Closer { connector: 1, code: 6 });
    new.authority.delegation.kinds = Box::new(DELEGATION);
    new.authority.budget.spend = TASK_BUDGET;
    new.numbers.budget = TASK_BUDGET;
    new
}

fn park_and_make_closer(h: &mut Harness) {
    start(h, TASK, RUN_BUDGET);
    answer(h, TASK, FIRST_RUN_SPEND, End::Parked);
    assert_eq!(h.domain.task(TASK).expect("parked task").phase, Phase::Active(Active::Idle));
    h.send(Event::CloserBatch { task: TASK, number: CLOSER });
    assert_eq!(h.domain.task(TASK).expect("closer's task").closer, Some(CLOSER));
    assert_eq!(h.domain.task(CLOSER).expect("AsAllowed closer").numbers.budget, CLOSER_BUDGET);
    wait(h);
}

pub(super) fn fixture() -> Harness {
    let mut h = Harness::new();
    h.make([task_with_closer()].into());
    park_and_make_closer(&mut h);
    h
}

fn child(h: &mut Harness, parent: u64, number: u64, budget: u64) {
    let mut new = task(number, &[]);
    new.authority.budget.spend = budget;
    new.numbers.budget = budget;
    make_child(h, parent, new);
}

fn make_child(h: &mut Harness, parent: u64, mut new: New) {
    let number = new.number;
    new.funder = Funder::Task(parent);
    h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(parent),
        batch: Box::new([new]),
    });
    assert_eq!(h.domain.task(number).expect("funded delegate").funder, Funder::Task(parent));
}

fn settle(h: &mut Harness, number: u64) {
    h.send(Event::EffectsSettled { task: number });
    h.send(Event::Settled { task: number });
}

fn finish(h: &mut Harness, number: u64, spent: u64) {
    start(h, number, 100);
    answer(
        h,
        number,
        spent,
        End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([]) },
            cancel_delegates: false,
        },
    );
    settle(h, number);
    assert!(h.domain.task(number).is_none(), "delegate ended");
}

fn due(h: &Harness, budget: u64) {
    let row = h.domain.task(CLOSER).expect("live closer");
    assert_eq!(row.numbers.budget, budget);
    assert_eq!(row.phase, Phase::Active(Active::Due), "returned funds wake the idle closer");
    assert_eq!(row.due_reason, Why::Changed);
    assert!(h.domain.procedure_due(CLOSER).is_some(), "the closer can step again");
}

#[test]
fn a_run_borrows_only_unreserved_closer_funds_and_its_answer_wakes_the_closer() {
    let mut h = fixture();
    h.send(Event::ChargeEffect { funder: Funder::Task(CLOSER), maximum: 20 });
    child(&mut h, CLOSER, ENDED, 100);
    child(&mut h, CLOSER, LIVE, 50);
    finish(&mut h, ENDED, 30);
    assert_eq!(
        h.domain.task(CLOSER).expect("idle closer").numbers,
        Numbers { budget: 990, spent: 20, spent_below: 30, reserved: 50 }
    );
    start(&mut h, TASK, 300);
    assert_eq!(
        h.domain.task(CLOSER).expect("closer floor").numbers,
        Numbers { budget: 100, spent: 20, spent_below: 30, reserved: 50 }
    );
    answer(&mut h, TASK, 100, End::Parked);
    due(&h, 890);
}

#[test]
fn an_answer_with_nothing_left_still_wakes_the_idle_closer() {
    let mut h = fixture();
    start(&mut h, TASK, 990);
    assert_eq!(h.domain.task(CLOSER).expect("closer lent all funds").numbers.budget, 0);
    answer(&mut h, TASK, 990, End::Parked);
    due(&h, 0);
}

#[test]
fn an_idle_tasks_funded_delegate_ending_wakes_its_closer() {
    let mut h = fixture();
    start(&mut h, TASK, 300);
    child(&mut h, TASK, ENDED, 100);
    answer(&mut h, TASK, 100, End::Parked);
    wait(&mut h);
    assert_eq!(h.domain.task(TASK).expect("idle funding task").phase, Phase::Active(Active::Idle));
    assert_eq!(h.domain.task(CLOSER).expect("idle closer").numbers.budget, 790);
    finish(&mut h, ENDED, 30);
    due(&h, 860);
}

#[test]
fn an_idle_tasks_amendment_wakes_its_closer_without_more_funds() {
    let mut h = fixture();
    // The added dependency keeps the amended task idle while its closer can step.
    h.make([task(LIVE, &[])].into());
    let mut change = amendment();
    change.dependencies = Some(Box::new([LIVE]));
    h.amend(TASK, change);
    assert_eq!(h.domain.task(TASK).expect("idle amended task").phase, Phase::Active(Active::Idle));
    due(&h, 990);
}

fn raise(h: &mut Harness, number: u64, by: Party, funder: Funder) {
    let row = h.domain.task(number).expect("live task");
    let mut authority = row.authority.clone();
    authority.budget.spend = RAISED_BUDGET;
    let mut change = amendment();
    change.authority = Some(authority);
    let out = h.send(Event::Amend {
        reads_project: false,
        reply_to: to(),
        by,
        places: Box::new([]),
        operation: crate::Amend {
            task: number,
            message: row.last_message.checked_add(1).expect("fixture message"),
            funder: Some(funder),
            stop_run: false,
            amendment: Box::new(change),
        },
    });
    assert!(out.contains(&Request::Done { reply_to: to() }), "{out:?}");
}

fn assert_conserved(h: &Harness, funder: Funder) {
    let (reserved, run_reserved) = if let Funder::Task(number) = funder {
        let row = h.domain.task(number).expect("live funder");
        (row.numbers.reserved, row.run_reserved())
    } else {
        (h.domain.funding(funder).expect("ledger").numbers.reserved, 0)
    };
    let mut expected = run_reserved;
    for (number, _) in &h.domain.names {
        let row = h.domain.task(*number).expect("live task");
        if row.funder == funder {
            expected = expected.checked_add(row.numbers.budget).expect("fixture reservations fit");
        }
    }
    assert_eq!(reserved, expected, "reservation balance for {funder:?}");
}

fn assert_pool_and_task_conserved(h: &Harness) {
    assert_conserved(h, Funder::Task(TASK));
    assert_conserved(h, POOL);
}

#[test]
fn a_pool_funded_closer_keeps_its_funds_through_a_run() {
    const NET_RAISE: u64 = RAISED_BUDGET - CLOSER_SPEND_BEFORE_RAISE;
    const RESULT: &[u8] = b"Nothing more remains.";
    let mut h = fixture();
    h.send(Event::CarvePool { reply_to: to(), project: PROJECT, person: OWNER, period: PERIOD, budget: POOL_BUDGET });
    assert_pool_and_task_conserved(&h);
    h.send(Event::ChargeEffect { funder: Funder::Task(CLOSER), maximum: CLOSER_SPEND_BEFORE_RAISE });
    assert_pool_and_task_conserved(&h);

    raise(&mut h, CLOSER, Party::Person(OWNER), POOL);
    let task_numbers = h.domain.task(TASK).expect("live task").numbers;
    let closer = h.domain.task(CLOSER).expect("live closer");
    let closer_numbers = closer.numbers;
    let pool = *h.domain.funding(POOL).expect("owner's pool");
    assert_eq!(closer.funder, POOL);
    assert_eq!(task_numbers.reserved, 0, "all of the task's old closer reservation was released");
    assert_eq!(task_numbers.spent_below, CLOSER_SPEND_BEFORE_RAISE);
    assert_eq!(pool.numbers.reserved, NET_RAISE);
    assert_pool_and_task_conserved(&h);

    h.restart();
    assert_eq!(h.domain.task(CLOSER).expect("restored closer").funder, POOL);
    assert_eq!(h.domain.task(CLOSER).expect("restored closer").numbers, closer_numbers);
    assert_eq!(h.domain.funding(POOL), Some(&pool));
    assert_pool_and_task_conserved(&h);

    wait(&mut h); // The amendment woke the closer; the run's answer must wake it again.
    assert_pool_and_task_conserved(&h);
    assert_eq!(h.domain.claim_numbers(TASK), Some(task_numbers));
    start(&mut h, TASK, RUN_BUDGET);
    let running = h.domain.task(TASK).expect("running task").numbers;
    assert_eq!(h.domain.claim_numbers(TASK), Some(running));
    assert_eq!(running.reserved, RUN_BUDGET);
    assert_eq!(h.domain.task(CLOSER).expect("live closer").numbers, closer_numbers);
    assert_eq!(h.domain.funding(POOL), Some(&pool));
    assert_pool_and_task_conserved(&h);

    answer(&mut h, TASK, RUN_SPEND, End::Parked);
    due(&h, NET_RAISE);
    assert_eq!(h.domain.task(TASK).expect("parked task").numbers.reserved, task_numbers.reserved);
    assert_eq!(h.domain.funding(POOL), Some(&pool));
    assert_pool_and_task_conserved(&h);

    h.send(Event::ChargeEffect { funder: Funder::Task(CLOSER), maximum: CLOSER_SPEND_AFTER_RAISE });
    assert_pool_and_task_conserved(&h);
    step_closer(&mut h, StepEnd::Result(TaskResult::Report { raised: Box::new([]), words: RESULT.into() }));
    assert_pool_and_task_conserved(&h);
    settle(&mut h, CLOSER);
    let settled_pool = &h.domain.funding(POOL).expect("owner's pool").numbers;
    assert_eq!(settled_pool.reserved, 0);
    assert_eq!(settled_pool.spent_below, CLOSER_SPEND_AFTER_RAISE);
    assert_pool_and_task_conserved(&h);

    // The root delivers the delegate result before the task advances its closing gate.
    let message = h.domain.task(TASK).expect("closing task").last_message.checked_add(1).expect("fixture message");
    h.send(Event::DelegateResult {
        task: TASK,
        wake: true,
        word: crate::Word {
            forced: false,
            number: message,
            from: Party::Task(CLOSER),
            kind: crate::MessageKind::Result(crate::ResultKind::Report { raised: Box::new([]) }),
            words: RESULT.into(),
            at: h.env.wall,
            hits: 1,
            eligible: false,
            each: false,
            passed: None,
        },
    });
    assert_pool_and_task_conserved(&h);
    settle(&mut h, TASK);
    let Some(Stored::Ended(ended)) = h.stored.get(&Key::Ended(TASK)) else { panic!("closer should end its task") };
    assert_eq!(
        ended.phase,
        Phase::Ended(crate::Ending::Done(TaskResult::Report { raised: Box::new([]), words: RESULT.into() }))
    );
    assert_conserved(&h, POOL);
}

fn delegate_after_renewal(h: &mut Harness, creator: u64) {
    const LATER: u64 = PERIOD + 1;
    const LATER_POOL: Funder = Funder::Pool { project: PROJECT, person: OWNER, period: LATER };
    const CHILD: u64 = 6;
    h.send(Event::OpenPeriod { reply_to: to(), project: PROJECT, period: LATER, budget: POOL_BUDGET });
    h.send(Event::CarvePool { reply_to: to(), project: PROJECT, person: OWNER, period: LATER, budget: POOL_BUDGET });
    let made = h.domain.task(TASK).expect("tree root").made;
    let tree_limit = made.checked_add(1).expect("one slot left in the original allotment");
    h.env.limits.tree_tasks = tree_limit;
    raise(h, creator, Party::Person(OWNER), LATER_POOL);
    let raised = h.domain.task(creator).expect("widened procedure");
    assert_eq!(raised.funder, LATER_POOL);
    assert_ne!(raised.work, creator, "the procedure did not make a new work root");
    let (reserved, creator_made) = (raised.numbers.reserved, raised.made);
    let pool = *h.domain.funding(LATER_POOL).expect("later pool");
    let mut child = task(CHILD, &[]);
    child.funder = Funder::Task(creator);
    let budget = child.numbers.budget;
    step(
        h,
        creator,
        ProcedureDecision { card: None, batch: Box::new([child]), ..ProcedureDecision::new(StepEnd::Wait) },
        &Request::Made { reply_to: to(), tasks: Box::new([CHILD]) },
    );
    let child = h.domain.task(CHILD).expect("procedure child");
    assert_eq!((child.root, child.funder), (TASK, Funder::Task(creator)));
    assert_eq!(h.domain.task(TASK).expect("tree root").made, tree_limit);
    let raised = h.domain.task(creator).expect("widened procedure");
    assert_eq!(Some(raised.made), creator_made.checked_add(1));
    assert_eq!(Some(raised.numbers.reserved), reserved.checked_add(budget));
    assert_eq!(h.domain.funding(LATER_POOL), Some(&pool));
}

#[test]
fn a_later_pool_does_not_move_a_closers_tree() {
    delegate_after_renewal(&mut fixture(), CLOSER);
}

#[test]
fn a_later_pool_does_not_move_an_ordinary_delegates_tree() {
    let mut h = Harness::new();
    h.make([task(TASK, &[])].into());
    let mut procedure = task(LIVE, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    make_child(&mut h, TASK, procedure);
    delegate_after_renewal(&mut h, LIVE);
}

#[test]
fn an_ancestor_funded_closer_keeps_its_funds_through_a_run() {
    let mut h = Harness::new();
    let mut ancestor = task(ANCESTOR, &[]);
    ancestor.authority.delegation.kinds = Box::new(DELEGATION);
    ancestor.authority.budget.spend = ANCESTOR_BUDGET;
    ancestor.numbers.budget = ANCESTOR_BUDGET;
    h.make([ancestor].into());
    make_child(&mut h, ANCESTOR, task_with_closer());
    park_and_make_closer(&mut h);

    let funder = Funder::Task(ANCESTOR);
    raise(&mut h, CLOSER, Party::Task(ANCESTOR), funder);
    wait(&mut h);
    let parent = h.domain.task(TASK).expect("closer's task").numbers;
    let closer = h.domain.task(CLOSER).expect("live closer");
    assert_eq!(closer.funder, funder);
    assert_eq!(closer.numbers.budget, RAISED_BUDGET);
    assert_eq!(h.domain.claim_numbers(TASK), Some(parent));
    assert_conserved(&h, funder);

    start(&mut h, TASK, RUN_BUDGET);
    assert_eq!(h.domain.task(CLOSER).expect("live closer").numbers.budget, RAISED_BUDGET);
    assert_conserved(&h, funder);

    answer(&mut h, TASK, RUN_SPEND, End::Parked);
    due(&h, RAISED_BUDGET);
    assert_conserved(&h, funder);
}

#[test]
fn an_unreadable_closer_balance_refuses_a_claim_without_changes() {
    let mut h = fixture();
    let row = &mut crate::domain::task_mut(&mut h.domain, TASK).expect("closer's task").record;
    row.numbers.reserved = CLOSER_BUDGET - 1;
    assert_eq!(h.domain.claim_numbers(TASK), None);

    let context = prepare(&mut h, TASK);
    let task_before = h.domain.task(TASK).expect("preparing task").clone();
    let closer_before = h.domain.task(CLOSER).expect("live closer").clone();
    let stored_before = h.stored.clone();
    let ledgers_before = h.domain.funding_records().clone();
    let attempt = context.previous_attempt.checked_add(1).expect("fixture attempt");
    let out = h.send(claim(TASK, attempt, RUN_BUDGET, context.reasons));
    assert_eq!(out, [Request::Refused { reply_to: to(), problem: Problem::new(Some(TASK), Refusal::Funding) }]);
    assert_eq!(h.domain.task(TASK), Some(&task_before));
    assert_eq!(h.domain.task(CLOSER), Some(&closer_before));
    assert_eq!(h.stored, stored_before);
    assert_eq!(h.domain.funding_records().len(), ledgers_before.len());
    for (funder, ledger) in &ledgers_before {
        assert_eq!(h.domain.funding(*funder), Some(ledger));
    }
}

#[test]
fn taking_funds_preserves_nonidle_closers_and_tasks_without_one() {
    for phase in [
        Phase::Active(Active::Due),
        Phase::Closing(crate::Closing {
            stage: crate::Stage::Effects,
            ending: crate::Ending::Failed { reason: Box::new([]) },
        }),
        Phase::Ended(crate::Ending::Failed { reason: Box::new([]) }),
    ] {
        let mut h = fixture();
        let row = &mut crate::domain::task_mut(&mut h.domain, CLOSER).expect("fixture closer").record;
        row.phase = phase.clone();
        row.due_reason = Why::Made;
        let before = row.clone();
        let mut out = Queue::uncapped();
        crate::closer::take_available(&mut h.domain, &h.env, TASK, &mut out);
        assert_eq!(h.domain.task(CLOSER).expect("unchanged closer"), &before);
        assert!(out.is_empty(), "no resize or activation without growth or an idle closer");
    }
    let mut h = Harness::new();
    h.make([task(TASK, &[])].into());
    let row = &mut crate::domain::task_mut(&mut h.domain, TASK).expect("fixture task").record;
    row.phase = Phase::Active(Active::Idle);
    let before = row.clone();
    let mut out = Queue::uncapped();
    crate::closer::take_available(&mut h.domain, &h.env, TASK, &mut out);
    assert_eq!(h.domain.task(TASK).expect("task without closer"), &before);
    assert!(out.is_empty());
}
