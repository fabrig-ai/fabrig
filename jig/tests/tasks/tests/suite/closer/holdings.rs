//! A connector's holding can outlive the run that makes its closer (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
use super::{TASK, WORK, live_closer, member, report, result_step, working};
use jig_domain_contract::topics::HoldingNews;
use jig_domain_tasks as tasks;
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, referee::Seen, response, task};
use skein_lib::Duration;

const OWNER: u16 = 3;
const SUBJECT: &[u8] = b"review";
const GENERATION: u64 = 7;
const FIRST: u64 = 1;
const AFTER_EARLY_REMINDER: u64 = FIRST + 1;
const PACE: Duration = Duration::from_secs(30 * 60); // holdings.md, 6
const REMINDER_RUN_BUDGET: u64 = 10; // Part of the unspent allotment reserved by the closer.

fn assign(world: &mut World) {
    world.send(tasks::Event::Hold {
        connector: OWNER,
        task: TASK,
        subject: SUBJECT.into(),
        generation: GENERATION,
        line: b"Read the report".as_slice().into(),
        wakes: true,
    });
}

fn assigned(member: tasks::New) -> World {
    let mut world = World::new(868, LIMITS);
    assert_eq!(world.make(PERSON_PARTY, vec![member]), Reply::Made(vec![TASK]));
    assign(&mut world);
    world
}

fn take_holding_entry(world: &mut World, attempt: u64) {
    let entry = world
        .run_context(TASK)
        .inbox
        .iter()
        .find(|word| matches!(word.kind, tasks::MessageKind::Holding | tasks::MessageKind::HoldingReminder))
        .expect("holding entry offered")
        .number;
    assert_eq!(
        response(world, |reply_to| tasks::Event::Turn {
            reply_to,
            task: TASK,
            attempt,
            turn: 1,
            read: Some(entry),
            offered: Some(entry),
            refused: Box::new([]),
            outstanding: Box::new([entry]),
            holding_offers: Box::new([]),
            cumulative: 0,
        }),
        Reply::Turn(tasks::Accepted::New)
    );
}

fn take_offer_and_early_reminder(world: &mut World) {
    take_holding_entry(world, FIRST);
    // The early reminder wakes before the closer can be made. Take it first.
    world.terminal(TASK, tasks::End::Parked);
    world.claim(TASK, AFTER_EARLY_REMINDER);
    take_holding_entry(world, AFTER_EARLY_REMINDER);
}

fn heard(member: tasks::New) -> World {
    let mut world = assigned(member);
    world.claim(TASK, FIRST);
    take_offer_and_early_reminder(&mut world);
    world
}

fn stage_end(world: &mut World, end: tasks::End) {
    let reply_to = world.to();
    world.stage(tasks::Event::Activation {
        reads_project: false,
        reply_to,
        task: TASK,
        attempt: world.runs[&TASK],
        end,
        saved: None,
        cause: tasks::Cause::Unpriced,
    });
}

fn stage_settled(world: &mut World, task: u64) {
    world.settle_effects(task);
    assert!(world.closing.remove(&task));
    world.observe(Seen::Settled { task });
    world.stage(tasks::Event::Settled { task });
}

fn commit(world: &mut World) {
    world.durable();
    world.deliver();
}

fn closer_requests(world: &World) -> usize {
    world.staged_requests().iter().filter(|request| matches!(request, tasks::Request::CloserDue { task: TASK })).count()
}

fn no_notice_requested(world: &World) {
    assert!(!world.staged_requests().iter().any(|r| matches!(r, tasks::Request::NothingAwaitedDue { task: TASK })));
}

#[test]
fn a_park_makes_the_closer_with_heard_or_unheard_work() {
    let mut unheard = assigned(member());
    unheard.claim(TASK, FIRST);
    unheard.terminal(TASK, tasks::End::Failed(tasks::Class::Run));
    unheard.advance();
    unheard.claim(TASK, FIRST + 1);

    let mut heard = heard(member());
    for (world, end, result, was_heard) in [
        (&mut unheard, tasks::End::Parked, None, false),
        (
            &mut heard,
            tasks::End::Finished { result: report(b"ready"), cancel_delegates: false },
            Some(report(b"ready")),
            true,
        ),
    ] {
        let before = world.record(TASK).clone();
        stage_end(world, end);
        assert_eq!(closer_requests(world), 1, "holding heard: {was_heard}");
        no_notice_requested(world);
        commit(world);
        let row = world.record(TASK);
        let closer = live_closer(world);
        assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
        assert_eq!(row.tries(), before.tries());
        assert_eq!(row.attempt, before.attempt);
        assert_eq!(row.last_message, before.last_message);
        assert_eq!(row.parked_result(), result.as_ref());
        assert_eq!(row.delegates.as_ref(), [closer]);
        assert_eq!(world.record(closer).requester, tasks::Party::Task(TASK));
        assert_eq!(world.record(closer).spec.words.as_ref(), tasks::CLOSER_WORDS);
        assert_eq!(row.connector_holdings(), before.connector_holdings());
        assert_eq!(row.connector_holdings()[0].state.heard.is_some(), was_heard);
    }
}

#[test]
fn the_last_delegate_ending_makes_a_closer_beside_a_holding() {
    let mut world = working();
    assign(&mut world);
    take_offer_and_early_reminder(&mut world);
    stage_end(&mut world, tasks::End::Parked);
    assert_eq!(closer_requests(&world), 0);
    commit(&mut world);
    let before = world.record(TASK).clone();
    let activations = world.activations(TASK);
    assert_eq!(before.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(before.delegates.as_ref(), [WORK]);

    world.claim(WORK, FIRST);
    world.finish(WORK);
    stage_settled(&mut world, WORK);
    assert_eq!(closer_requests(&world), 1);
    no_notice_requested(&world);
    commit(&mut world);
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.delegates.as_ref(), [live_closer(&world)]);
    assert_eq!(row.attempt, before.attempt);
    assert_eq!(world.activations(TASK), activations);
    assert_eq!(row.connector_holdings(), before.connector_holdings());
}

#[test]
fn the_closers_success_ends_the_holding_once() {
    let mut world = assigned(member());
    world.claim(TASK, FIRST);
    world.terminal(TASK, tasks::End::Parked);
    let closer = live_closer(&world);
    let holding = world.record(TASK).connector_holdings().to_vec();
    assert_eq!(result_step(&mut world, closer, b"closed"), Reply::Done);
    world.settle(closer);
    assert_eq!(world.record(TASK).connector_holdings(), holding);
    stage_settled(&mut world, TASK);
    let receipts: Vec<_> = world
        .staged_requests()
        .iter()
        .filter_map(|r| match r {
            tasks::Request::HoldingNews { connector, holder, subject, generation, news } => {
                Some((*connector, *holder, subject.as_ref(), *generation, news.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(receipts, [(OWNER, TASK, SUBJECT, GENERATION, HoldingNews::Ended)]);
    commit(&mut world);
    assert_eq!(world.results[&TASK], tasks::Ending::Done(report(b"closed")));
    let tasks::Stored::Ended(row) = &world.records[&tasks::Key::Ended(TASK)] else { panic!("ended holder") };
    assert_eq!(row.connector_holdings(), []);
}

#[test]
fn a_reminder_wakes_the_holder_without_replacing_its_closer() {
    let mut world = heard(member());
    world.terminal(TASK, tasks::End::Parked);
    let closer = live_closer(&world);
    let activations = world.activations(TASK);
    world.elapse(PACE);
    assert_eq!(world.record(TASK).phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(world.activations(TASK), activations + 1);
    assert!(world.run_context(TASK).inbox.iter().any(|word| word.kind == tasks::MessageKind::HoldingReminder));
    assert_eq!(live_closer(&world), closer);

    let attempt = AFTER_EARLY_REMINDER + 1;
    world.claim_budget(TASK, attempt, REMINDER_RUN_BUDGET);
    take_holding_entry(&mut world, attempt);
    stage_end(&mut world, tasks::End::Parked);
    assert_eq!(closer_requests(&world), 0);
    commit(&mut world);
    assert_eq!(world.record(TASK).delegates.as_ref(), [closer]);
    assert_eq!(live_closer(&world), closer);
}

#[test]
fn a_result_ended_task_with_a_holding_stays_idle() {
    let mut world = heard(task(TASK, &[]));
    let message = world.record(TASK).last_message;
    stage_end(&mut world, tasks::End::Parked);
    no_notice_requested(&world);
    commit(&mut world);
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(row.last_message, message);
    assert_eq!(row.connector_holdings().len(), 1);
}

#[test]
fn a_question_beside_a_connector_holding_keeps_the_closer_off() {
    const REQUESTER: u64 = 100;
    let mut world = World::new(868, LIMITS);
    let mut requester = task(REQUESTER, &[]);
    requester.numbers.budget = 1_000;
    requester.authority.budget.spend = 1_000;
    assert_eq!(world.make(PERSON_PARTY, vec![requester]), Reply::Made(vec![REQUESTER]));
    let mut holder = member();
    holder.funder = tasks::Funder::Task(REQUESTER);
    holder.wake.questions = false;
    assert_eq!(world.make(tasks::Party::Task(REQUESTER), vec![holder]), Reply::Made(vec![TASK]));
    assign(&mut world);
    world.claim(TASK, FIRST);
    take_offer_and_early_reminder(&mut world);
    let number = world.record(TASK).last_message + 1;
    let at = world.env.wall;
    assert_eq!(
        response(&mut world, |reply_to| tasks::Event::Message {
            reply_to,
            project: 1,
            operation: tasks::Message {
                task: TASK,
                word: tasks::Word {
                    number,
                    from: tasks::Party::Task(REQUESTER),
                    kind: tasks::MessageKind::Question,
                    words: b"Is it ready?".as_slice().into(),
                    at,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            },
        }),
        Reply::Done
    );
    stage_end(&mut world, tasks::End::Parked);
    assert_eq!(closer_requests(&world), 0);
    commit(&mut world);
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.closer, None);
    assert!(row.question_lines.iter().any(|line| line.message == number && line.answer.is_none()));
    assert_eq!(row.connector_holdings().len(), 1);
}
