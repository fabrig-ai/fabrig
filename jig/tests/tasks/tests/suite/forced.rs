//! Forced results and their offer fence (jig/docs/design/domain/tasks/messages.md, 3 and 6).
use super::closer::{TASK, WORK, fence, finish, record_failure, report, working_with_members};
use jig_domain_tasks::{
    self as tasks, Active, Amend, Amendment, End, Event, Party, Phase, Reasons, Refusal, ResultsWake,
};
use jig_tasks_world::{LIMITS, PERSON_PARTY, PERSON_REPORT_LIMITS, Reply, World, person_report, response, task};

const SIBLING: u64 = 3;
const REMAINING: u64 = 5;
const PERSON_WORK: u64 = 4;
const ADDRESSEE: u64 = 10;
const FIRST: u64 = 1;
const NEXT: u64 = FIRST + 1;
const IDLE: Phase = Phase::Active(Active::Idle);
const DUE: Phase = Phase::Active(Active::Due);
const REQUESTER: Party = Party::Task(TASK);

fn mark(world: &mut World, by: Party, marked: bool) -> Reply {
    const MARK_MESSAGE: u64 = 20;
    let message = MARK_MESSAGE;
    let mut amendment = Amendment::with_reason(Box::new([]));
    amendment.wake_mark = Some(marked);
    response(world, |reply_to| Event::Amend {
        reply_to,
        by,
        operation: Amend { task: WORK, message, stop_run: false, funder: None, amendment: Box::new(amendment) },
        places: Box::new([]),
        reads_project: false,
    })
}

fn member(marked: bool) -> tasks::New {
    tasks::New { wake_mark: marked, ..task(WORK, &[]) }
}

fn two_workers(results: ResultsWake, marked: bool) -> World {
    working_with_members(false, &LIMITS, results, vec![member(marked), task(SIBLING, &[])])
}

fn with_person() -> World {
    working_with_members(
        false,
        &PERSON_REPORT_LIMITS,
        ResultsWake::LastOrFailure,
        vec![
            member(false),
            task(SIBLING, &[]),
            person_report(PERSON_WORK, &[], tasks::PersonAddress::Person(ADDRESSEE)),
        ],
    )
}

fn answer(world: &mut World) {
    response(world, |reply_to| Event::AnswerPerson {
        reply_to,
        task: PERSON_WORK,
        person: ADDRESSEE,
        result: report(b"my answer"),
    });
    world.settle(PERSON_WORK);
}

fn result(world: &World, child: u64) -> &tasks::Word {
    world
        .record(TASK)
        .inbox
        .iter()
        .find(|word| word.from == Party::Task(child) && word.kind.result().is_some())
        .expect("delegate result awaits a fence")
}

fn park(world: &mut World) {
    world.terminal(TASK, End::Parked);
}

fn amend_live(world: &mut World, marked: bool) {
    assert_eq!(mark(world, REQUESTER, marked), Reply::Done);
}

#[test]
fn a_person_answer_wakes_before_the_last_delegate_ends() {
    let mut world = with_person();
    park(&mut world);
    world.finish_task(WORK);
    let while_ordinary = world.record(TASK).phase.clone();
    answer(&mut world);
    assert_eq!((while_ordinary, world.record(TASK).phase.clone()), (IDLE, DUE));
}

#[test]
fn a_person_answer_relays_but_a_nonlast_success_does_not() {
    let mut world = with_person();
    world.finish_task(WORK);
    answer(&mut world);
    assert_eq!(world.relays, [(TASK, FIRST, result(&world, PERSON_WORK).number)].into());
}

#[test]
fn a_marked_success_relays_but_an_unmarked_success_does_not() {
    for born_marked in [false, true] {
        let mut world = two_workers(ResultsWake::LastOrFailure, born_marked);
        if !born_marked {
            amend_live(&mut world, true);
        }
        world.finish_task(SIBLING);
        // A second sibling keeps the marked result from being the last one.
        let mut remaining = task(REMAINING, &[]);
        remaining.funder = tasks::Funder::Task(TASK);
        world.make(REQUESTER, vec![remaining]);
        world.finish_task(WORK);
        assert_eq!(world.relays, [(TASK, FIRST, result(&world, WORK).number)].into());
    }
}

#[test]
fn a_marked_nonlast_success_wakes_under_either_policy() {
    for (policy, born_marked) in
        [(ResultsWake::LastOrFailure, true), (ResultsWake::LastOrFailure, false), (ResultsWake::Never, true)]
    {
        let mut world = two_workers(policy, born_marked);
        if !born_marked {
            amend_live(&mut world, true);
        }
        park(&mut world);
        world.finish_task(WORK);
        assert_eq!(world.record(TASK).phase, DUE);
        assert!(world.contexts[&TASK].reasons.contains(Reasons::RESULT));
    }
}

fn finish_report(world: &mut World, raised: &[u8]) {
    world.claim(WORK, FIRST);
    assert_eq!(
        world.terminal(
            WORK,
            End::Finished {
                result: tasks::TaskResult::Report { words: b"finished".as_slice().into(), raised: raised.into() },
                cancel_delegates: false,
            },
        ),
        Reply::Acknowledged(tasks::Accepted::New),
    );
    world.settle(WORK);
}

#[test]
fn a_raised_success_wakes_and_is_claimed_under_never() {
    const RAISED: &[u8] = b"x";
    const RUN_BUDGET: u64 = 100;
    let mut world = two_workers(ResultsWake::Never, false);
    park(&mut world);
    finish_report(&mut world, RAISED);

    let delivered = result(&world, WORK);
    assert_eq!(delivered.raised(), RAISED);
    assert_eq!(world.record(TASK).phase, DUE);
    let context = &world.contexts[&TASK];
    assert!(context.inbox.contains(delivered));
    let reasons = context.reasons;
    assert_eq!(response(&mut world, |reply_to| Event::Prepare { reply_to, task: TASK }), Reply::Done);
    assert_eq!(
        response(&mut world, |reply_to| Event::Claim {
            sources: None,
            fresh: None,
            reply_to,
            task: TASK,
            attempt: NEXT,
            budget: RUN_BUDGET,
            session_end: None,
            resumed: false,
            account: None,
            writes: Box::new([]),
            reasons,
            offered: reasons,
        }),
        Reply::Done,
    );
    let claimed = world.record(TASK);
    assert_eq!(claimed.phase, Phase::Active(Active::Claimed { attempt: NEXT }));
    assert!(claimed.run().expect("claimed run").reasons.contains(Reasons::RESULT));
}

#[test]
fn a_success_without_raised_lines_waits_under_never() {
    let mut world = two_workers(ResultsWake::Never, false);
    park(&mut world);
    let before = world.activations(TASK);
    finish_report(&mut world, b"");

    assert_eq!(world.record(TASK).phase, IDLE);
    assert_eq!(world.activations(TASK), before);
    assert_eq!(result(&world, WORK).raised(), []);
}

#[test]
fn clearing_a_live_mark_restores_the_ordinary_policy() {
    let mut world = two_workers(ResultsWake::LastOrFailure, true);
    let before = world.record(WORK).revisions.spec;
    amend_live(&mut world, false);
    let after = world.record(WORK).revisions.spec;
    let amendment_spoke = !world.record(WORK).inbox.is_empty();
    park(&mut world);
    world.finish_task(WORK);
    assert_eq!((after, amendment_spoke, world.record(TASK).phase.clone()), (before, false, IDLE));
}

#[test]
fn marking_an_ended_delegate_wakes_for_its_unfenced_result() {
    let mut world = two_workers(ResultsWake::Never, false);
    park(&mut world);
    world.finish_task(WORK);
    let reply = mark(&mut world, REQUESTER, true);
    assert_eq!((reply, result(&world, WORK).forced, world.record(TASK).phase.clone()), (Reply::Done, true, DUE));
}

#[test]
fn marking_an_ended_delegate_is_refused_after_its_fence() {
    let mut world = two_workers(ResultsWake::Never, true);
    world.claim(WORK, FIRST);
    world.terminal(
        WORK,
        End::Finished {
            cancel_delegates: false,
            result: tasks::TaskResult::Failure { reason: b"declined".as_slice().into() },
        },
    );
    world.settle(WORK);
    record_failure(&mut world, WORK);
    assert_eq!(mark(&mut world, REQUESTER, true), Reply::Refused(tasks::Problem::new(Some(WORK), Refusal::Unknown)));
}

#[test]
fn nobody_but_the_requester_can_change_a_mark() {
    for by in [PERSON_PARTY, Party::Task(SIBLING)] {
        let mut world = two_workers(ResultsWake::Never, false);
        assert_eq!(
            mark(&mut world, by, true),
            Reply::Refused(tasks::Problem::new(Some(WORK), Refusal::NotRequester { requester: REQUESTER })),
        );
    }
}

#[test]
fn a_last_forced_success_is_offered_before_the_closer() {
    for restart in [false, true] {
        let mut world = working_with_members(false, &LIMITS, ResultsWake::LastOrFailure, vec![member(true)]);
        world.finish_task(WORK);
        if restart {
            world.restart();
        }
        park(&mut world);
        let delivered = result(&world, WORK).clone();
        assert_eq!((world.record(TASK).phase.clone(), world.record(TASK).closer), (DUE, None));
        assert!(world.contexts[&TASK].inbox.contains(&delivered));
        world.claim(TASK, NEXT);
        fence(&mut world, NEXT, delivered.number, Box::new([delivered.number]));
        park(&mut world);
        assert!(world.record(TASK).closer.is_some());
    }
}

#[test]
fn finish_cancellation_neither_forces_nor_wakes_a_marked_result() {
    let mut world = working_with_members(false, &LIMITS, ResultsWake::LastOrFailure, vec![member(true)]);
    finish(&mut world, report(b"finished"), true);
    world.settle(WORK);
    assert_eq!((result(&world, WORK).forced, world.record(TASK).phase.clone()), (false, IDLE));
    assert!(world.record(TASK).closer.is_some());
}

#[test]
fn a_marked_delegate_keeps_a_parked_requester_from_stuck() {
    use super::questions::{message, read_run_inbox};
    const QUESTION: u64 = 1;
    let mut world = two_workers(ResultsWake::Never, true);
    world.claim(SIBLING, FIRST);
    message(&mut world, Party::Task(SIBLING), TASK, QUESTION, tasks::MessageKind::Question);
    read_run_inbox(&mut world, TASK, FIRST);
    world.terminal(SIBLING, End::Parked);
    park(&mut world);
    let before = world.record(TASK).phase.clone();
    amend_live(&mut world, false);
    assert_eq!((before, world.record(TASK).phase.clone()), (IDLE, DUE));
}
