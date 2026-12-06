//! A connector's holding can outlive the run that makes its closer (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
use super::{TASK, WORK, fence, live_closer, member, report, result_step, working};
use jig_domain_contract::topics::HoldingNews;
use jig_domain_tasks as tasks;
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, referee::Seen, response, task};
use skein_lib::{Duration, Wall};

const OWNER: u16 = 3;
const SUBJECT: &[u8] = b"review";
const GENERATION: u64 = 7;
const FIRST: u64 = 1;
const AFTER_EARLY_REMINDER: u64 = FIRST + 1;
const PACE: Duration = Duration::from_secs(30 * 60); // holdings.md, 6
const REMINDER_RUN_BUDGET: u64 = 10; // Part of the unspent allotment reserved by the closer.
const WATCHED: u64 = 3; // A live task outside TASK's delegate tree.
const REQUESTER: u64 = 100;
const SUBSCRIPTION: u64 = 100;
const WHY: &[u8] = b"Wait for the report";
const TIMER_DELAY: Duration = Duration::from_secs(2 * 60 * 60);
const CLOSED: &[u8] = b"closed";
const ONE_CLOSER: usize = 1;
const NO_CLOSER: usize = 0;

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
    let context = world.run_context(TASK);
    let entry = context
        .inbox
        .iter()
        .find(|word| matches!(word.kind, tasks::MessageKind::Holding | tasks::MessageKind::HoldingReminder))
        .expect("holding entry offered")
        .number;
    let outstanding = context.inbox.iter().filter(|word| word.number <= entry).map(|word| word.number).collect();
    assert_eq!(fence(world, attempt, entry, outstanding), Reply::Turn(tasks::Accepted::New));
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
        stopped: tasks::RunStop::empty(),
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

fn holding_news(world: &World) -> Vec<(u16, u64, &[u8], u64, &HoldingNews)> {
    world
        .staged_requests()
        .iter()
        .filter_map(|r| match r {
            tasks::Request::HoldingNews { connector, holder, subject, generation, news } => {
                Some((*connector, *holder, subject.as_ref(), *generation, news))
            }
            _ => None,
        })
        .collect()
}

fn assert_ended_holding(world: &World) {
    assert_eq!(holding_news(world), [(OWNER, TASK, SUBJECT, GENERATION, &HoldingNews::Ended)]);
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
    assert_ended_holding(&world);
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

fn with_requester() -> World {
    let mut world = World::new(868, LIMITS);
    let mut requester = task(REQUESTER, &[]);
    requester.numbers.budget = 1_000;
    requester.authority.budget.spend = 1_000;
    assert_eq!(world.make(PERSON_PARTY, vec![requester]), Reply::Made(vec![REQUESTER]));
    let mut holder = member();
    holder.funder = tasks::Funder::Task(REQUESTER);
    holder.wake.questions = false;
    assert_eq!(world.make(tasks::Party::Task(REQUESTER), vec![holder]), Reply::Made(vec![TASK]));
    world.claim(TASK, FIRST);
    world
}

fn ask_of_holder(world: &mut World) -> u64 {
    let number = world.record(TASK).last_message + 1;
    let at = world.env.wall;
    assert_eq!(
        response(world, |reply_to| tasks::Event::Message {
            reply_to,
            project: 1,
            operation: tasks::Message {
                task: TASK,
                word: tasks::Word {
                    forced: false,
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
    number
}

#[test]
fn a_question_beside_a_connector_holding_keeps_the_closer_off() {
    let mut world = with_requester();
    assign(&mut world);
    take_offer_and_early_reminder(&mut world);
    let number = ask_of_holder(&mut world);
    park(&mut world, NO_CLOSER);
    assert_waiting(&world);
    let row = world.record(TASK);
    assert!(row.question_lines.iter().any(|line| line.message == number && line.answer.is_none()));
    assert_eq!(row.connector_holdings().len(), 1);
}

#[test]
fn a_heard_question_deferred_until_its_holders_end_blocks_the_closer() {
    let mut world = with_requester();
    let question = ask_of_holder(&mut world);
    assert_eq!(fence(&mut world, FIRST, question, Box::new([question])), Reply::Turn(tasks::Accepted::New));
    let since = world.env.wall;
    let bound = later(&world, TIMER_DELAY);
    assert_eq!(
        response(&mut world, |reply_to| tasks::Event::Defer {
            reply_to,
            project: 1,
            task: TASK,
            attempt: u32::try_from(FIRST).expect("test attempt"),
            asker: REQUESTER,
            question,
            until: tasks::DeferUntil::Task { task: TASK },
            words: WHY.into(),
            at: since,
            bound: Some(bound),
            subscription: Some(SUBSCRIPTION),
            reads_project: true,
        }),
        Reply::Done
    );
    park(&mut world, NO_CLOSER);
    assert_waiting(&world);
    let line = world.record(TASK).question_lines.iter().find(|line| line.message == question).expect("question line");
    assert!(line.answer.is_none());
    let holding = line.holding.as_ref().expect("current question holding");
    assert!(holding.heard.is_some());
    assert_eq!(holding.deferral.as_ref().and_then(|d| d.condition), Some(SUBSCRIPTION));
}

fn with_heard_work() -> World {
    let mut world = working();
    world.finish_task(WORK);
    assign(&mut world);
    take_offer_and_early_reminder(&mut world);
    world
}

fn defer_until(world: &mut World, until: tasks::DeferUntil) {
    let attempt = u32::try_from(world.runs[&TASK]).expect("fixture attempt");
    world.stage_with_holding_reads(
        tasks::Event::DeferHolding {
            connector: OWNER,
            task: TASK,
            subject: SUBJECT.into(),
            generation: GENERATION,
            attempt,
            until,
            words: WHY.into(),
        },
        true,
    );
    let deferred = HoldingNews::Deferred { attempt, until, words: WHY.into() };
    assert_eq!(holding_news(world), [(OWNER, TASK, SUBJECT, GENERATION, &deferred)]);
    commit(world);
}

fn subscribe(world: &mut World, kind: tasks::SubscriptionKind) {
    assert_eq!(
        response(world, |reply_to| tasks::Event::Subscribe {
            reads_project: true,
            reply_to,
            task: TASK,
            subscription: tasks::Subscription { number: SUBSCRIPTION, kind },
        }),
        Reply::Done
    );
}

fn result_watch(target: u64) -> tasks::SubscriptionKind {
    tasks::SubscriptionKind::Task { target, held: false, result: true }
}

fn park(world: &mut World, requests: usize) {
    stage_end(world, tasks::End::Parked);
    assert_eq!(closer_requests(world), requests);
    no_notice_requested(world);
    commit(world);
}

fn assert_waiting(world: &World) {
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.closer, None);
}

fn pending_deferral(world: &World, until: tasks::DeferUntil) -> &tasks::Deferral {
    let row = world.record(TASK);
    let deferral = row.connector_holdings()[0].state.deferral.as_ref().expect("holding still deferred");
    assert_eq!(deferral.until, until);
    assert_eq!(deferral.met, None);
    let number = deferral.condition.expect("deferred with a subscription");
    let kind = match until {
        tasks::DeferUntil::Task { task } => result_watch(task),
        tasks::DeferUntil::At { at } => timer(at),
        tasks::DeferUntil::Answer { .. } => panic!("no subscription for an answer"),
    };
    assert!(row.subscriptions.contains(&tasks::Subscription { number, kind }));
    deferral
}

fn timer(at: Wall) -> tasks::SubscriptionKind {
    tasks::SubscriptionKind::Timer { at, period: None }
}

fn later(world: &World, delay: Duration) -> Wall {
    Wall::from_nanos(world.env.wall.as_nanos() + delay.as_nanos())
}

fn restore_condition(world: &mut World, until: tasks::DeferUntil, kind: tasks::SubscriptionKind) {
    defer_until(world, tasks::DeferUntil::Task { task: TASK });
    let Some(tasks::Stored::Live(row)) = world.records.get_mut(&tasks::Key::Live(TASK)) else { panic!("live holder") };
    let deferral =
        row.agent_mut().expect("agent holder").connector_holdings[0].state.deferral.as_mut().expect("kept deferral");
    deferral.until = until;
    row.subscriptions[0].kind = kind;
    world.restart();
}

fn deferred_to_timer() -> (World, tasks::DeferUntil) {
    let mut world = with_heard_work();
    let at = later(&world, TIMER_DELAY);
    let until = tasks::DeferUntil::At { at };
    restore_condition(&mut world, until, timer(at));
    (world, until)
}

#[test]
fn a_deferral_until_its_own_end_allows_the_closer() {
    let mut world = with_heard_work();
    defer_until(&mut world, tasks::DeferUntil::Task { task: TASK });
    let tries = world.record(TASK).tries();
    park(&mut world, ONE_CLOSER);
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.tries(), tries);
    assert_eq!(row.delegates.as_ref(), [live_closer(&world)]);
}

#[test]
fn a_self_deferral_stays_silent_until_its_closer_succeeds() {
    let mut world = with_heard_work();
    defer_until(&mut world, tasks::DeferUntil::Task { task: TASK });
    world.terminal(TASK, tasks::End::Parked);
    let closer = live_closer(&world);
    let until = tasks::DeferUntil::Task { task: TASK };
    let before = pending_deferral(&world, until).clone();
    assert_silent(&mut world);
    assert_eq!(pending_deferral(&world, until), &before);
    assert_closes_holding(&mut world, closer);
}

fn assert_silent(world: &mut World) {
    let activations = world.activations(TASK);

    world.stage_elapse(PACE.saturating_add(PACE));
    assert_eq!(holding_news(world), []);
    commit(world);
    assert_eq!(world.activations(TASK), activations);
    assert_eq!(world.record(TASK).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(!world.run_context(TASK).inbox.iter().any(|word| word.kind == tasks::MessageKind::HoldingReminder));
}

fn assert_closes_holding(world: &mut World, closer: u64) {
    assert_eq!(result_step(world, closer, CLOSED), Reply::Done);
    stage_settled(world, closer);
    assert_eq!(holding_news(world), []);
    commit(world);
    stage_settled(world, TASK);
    assert_ended_holding(world);
    commit(world);
    assert_eq!(world.results[&TASK], tasks::Ending::Done(report(CLOSED)));
    let tasks::Stored::Ended(row) = &world.records[&tasks::Key::Ended(TASK)] else { panic!("ended holder") };
    assert_eq!(row.connector_holdings(), []);
}

#[test]
fn a_timer_deferral_stays_silent_until_its_closer_succeeds() {
    let (mut world, until) = deferred_to_timer();
    let before = pending_deferral(&world, until).clone();
    let tries = world.record(TASK).tries();
    park(&mut world, ONE_CLOSER);
    let closer = live_closer(&world);
    assert_eq!(world.record(TASK).tries(), tries);
    assert_eq!(pending_deferral(&world, until), &before);
    assert_silent(&mut world);
    assert_eq!(pending_deferral(&world, until), &before);
    assert_closes_holding(&mut world, closer);
}

#[test]
fn a_deferral_timer_meets_with_the_same_closer() {
    let (mut world, until) = deferred_to_timer();
    park(&mut world, ONE_CLOSER);
    let closer = live_closer(&world);
    let _kept = pending_deferral(&world, until);
    world.elapse(TIMER_DELAY);
    assert_met_beside_closer(&world, closer);
}

fn deferred_to_other_task() -> (World, tasks::DeferUntil) {
    let mut world = with_heard_work();
    assert_eq!(world.make(PERSON_PARTY, vec![task(WATCHED, &[])]), Reply::Made(vec![WATCHED]));
    let until = tasks::DeferUntil::Task { task: WATCHED };
    restore_condition(&mut world, until, result_watch(WATCHED));
    (world, until)
}

#[test]
fn another_tasks_end_meets_the_deferral_while_the_same_closer_lives() {
    let (mut world, until) = deferred_to_other_task();
    park(&mut world, ONE_CLOSER);
    let closer = live_closer(&world);
    let _kept = pending_deferral(&world, until);

    world.finish_task(WATCHED);
    assert_met_beside_closer(&world, closer);
}

fn assert_met_beside_closer(world: &World, closer: u64) {
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.delegates.as_ref(), [closer]);
    assert_eq!(live_closer(world), closer);
    let met =
        row.connector_holdings()[0].state.deferral.as_ref().and_then(|deferral| deferral.met).expect("deferral met");
    assert!(
        world
            .run_context(TASK)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::HoldingMet && word.number == met)
    );
}

#[test]
fn a_watch_of_another_task_or_its_own_hold_blocks_the_closer() {
    for kind in [result_watch(WATCHED), tasks::SubscriptionKind::Task { target: TASK, held: true, result: true }] {
        let mut world = with_heard_work();
        assert_eq!(world.make(PERSON_PARTY, vec![task(WATCHED, &[])]), Reply::Made(vec![WATCHED]));
        subscribe(&mut world, kind);
        park(&mut world, NO_CLOSER);
        assert_waiting(&world);
    }
}

#[test]
fn a_runs_own_timer_blocks_the_closer_beside_a_deferral() {
    let mut world = with_heard_work();
    defer_until(&mut world, tasks::DeferUntil::Task { task: TASK });
    let at = later(&world, TIMER_DELAY);
    subscribe(&mut world, timer(at));
    park(&mut world, NO_CLOSER);
    assert_waiting(&world);
}

#[test]
fn a_result_ended_task_still_awaits_its_own_end_watch() {
    let mut world = World::new(868, LIMITS);
    assert_eq!(world.make(PERSON_PARTY, vec![task(TASK, &[])]), Reply::Made(vec![TASK]));
    world.claim(TASK, FIRST);
    subscribe(&mut world, result_watch(TASK));
    park(&mut world, NO_CLOSER);
    assert_waiting(&world);
    assert_eq!(world.record(TASK).tries(), tasks::Tries::NONE);
}

#[test]
fn restore_makes_a_closer_for_a_parked_self_deferral() {
    let mut world = with_heard_work();
    let until = tasks::DeferUntil::Task { task: TASK };
    defer_until(&mut world, until);
    assert_closer_from_parked_row(world, until);
}

#[test]
fn restore_makes_a_closer_for_a_parked_timer_deferral() {
    let (world, until) = deferred_to_timer();
    assert_closer_from_parked_row(world, until);
}

#[test]
fn restore_makes_a_closer_for_a_parked_watch_deferral() {
    let (world, until) = deferred_to_other_task();
    assert_closer_from_parked_row(world, until);
}

fn assert_closer_from_parked_row(mut world: World, until: tasks::DeferUntil) {
    let at = later(&world, PACE);
    subscribe(&mut world, timer(at));
    park(&mut world, NO_CLOSER);
    assert_waiting(&world);

    // Model the parked row of a build that still awaits the deferral's condition.
    let tasks::Stored::Live(row) = world.records.get_mut(&tasks::Key::Live(TASK)).expect("parked row") else {
        panic!("live holder")
    };
    let before_removal = row.subscriptions.len();
    row.subscriptions = row.subscriptions.iter().copied().filter(|s| s.number != SUBSCRIPTION).collect();
    assert_eq!(row.subscriptions.len() + 1, before_removal);
    let before = row.clone();
    let activations = world.activations(TASK);

    world.stage_restart();
    assert_eq!(closer_requests(&world), ONE_CLOSER);
    no_notice_requested(&world);
    commit(&mut world);
    let closer = live_closer(&world);
    let row = world.record(TASK);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.tries(), before.tries());
    assert_eq!(row.attempt, before.attempt);
    assert_eq!(row.last_message, before.last_message);
    assert_eq!(row.delegates.as_ref(), [closer]);
    assert_eq!(row.connector_holdings(), before.connector_holdings());
    assert_eq!(row.subscriptions, before.subscriptions);
    let _kept = pending_deferral(&world, until);
    assert_eq!(world.activations(TASK), activations);
    assert!(!world.runs.contains_key(&TASK));
}

#[test]
fn restore_keeps_a_live_closer_and_its_timer_deferral() {
    let (mut world, until) = deferred_to_timer();
    park(&mut world, ONE_CLOSER);
    let closer = live_closer(&world);
    let deferral = pending_deferral(&world, until).clone();
    let activations = world.activations(TASK);

    world.stage_restart();
    assert_eq!(closer_requests(&world), NO_CLOSER);
    no_notice_requested(&world);
    commit(&mut world);
    assert_eq!(live_closer(&world), closer);
    assert_eq!(world.record(TASK).delegates.as_ref(), [closer]);
    assert_eq!(world.activations(TASK), activations);
    assert_eq!(pending_deferral(&world, until), &deferral);
    assert_closes_holding(&mut world, closer);
}
