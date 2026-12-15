//! Meeting and losing a condition (jig/docs/design/domain/tasks/deferrals.md, 3–5).
use super::*;
use crate::questions::pace::{PACE, TICK, paced_reminder, wait_for_pace};

const QUIET: WakePolicy = WakePolicy {
    answers: false,
    notices: WakeRule::Never,
    timers: false,
    results: ResultsWake::Never,
    ..WakePolicy::DEFAULT
};
const ANSWER_MET: &[u8] = b"Your deferral of question 1 is met: the answer to question 10 has come. You deferred it because waiting for the decision. Answer it, or defer it again.";
const TIMER_MET: &[u8] = b"Your deferral of question 1 is met: the time you named has come. You deferred it because waiting for the decision. Answer it, or defer it again.";
const TASK_MET: &[u8] = b"Your deferral of question 1 is met: task 11 has ended. You deferred it because waiting for the decision. Answer it, or defer it again.";
const OFFER: u64 = ORDINARY - 1;

fn holder() -> World {
    coordinator_with_wake(&LIMITS, QUIET)
}

fn defer_answer(world: &mut World, asked: u64) {
    assert_eq!(message(world, Party::Task(REQUESTER), asked, OWN_QUESTION, MessageKind::Question), Reply::Done);
    defer_until(world, DeferUntil::Answer { question: OWN_QUESTION }, None);
}

fn defer_until(world: &mut World, until: DeferUntil, subscription: Option<u64>) {
    assert_eq!(defer_first(world, until, subscription), Reply::Done);
}

fn park_holder(world: &mut World) {
    read_run_inbox(world, REQUESTER, ATTEMPT);
    world.terminal(ASKER, End::Parked);
    world.terminal(REQUESTER, End::Parked);
}

fn met(world: &World, words: &[u8]) {
    assert_eq!(world.record(REQUESTER).phase, Phase::Active(Active::Due));
    assert_eq!(world.record(REQUESTER).tries(), Tries::NONE);
    let context = world.run_context(REQUESTER);
    let mut entries = context.inbox.iter().filter(|word| word.kind == MessageKind::DeferralMet { question: QUESTION });
    let entry = entries.next().expect("the condition makes a met entry");
    assert!(entries.next().is_none());
    assert_eq!(entry.words.as_ref(), words);
    assert!(entry.number > QUESTION);
    assert!(world.record(REQUESTER).subscriptions.is_empty());
    assert!(
        !context.inbox.iter().any(|word| matches!(word.kind, MessageKind::Notice { .. } | MessageKind::Timer { .. }))
    );
}

fn answer(world: &mut World, by: u64, number: u64) {
    assert_eq!(
        message(world, Party::Task(by), REQUESTER, number, MessageKind::Answer { question: OWN_QUESTION }),
        Reply::Done
    );
}

#[test]
fn an_answer_meets_a_restored_deferral_and_its_fence_leaves_one_reminder() {
    let mut world = holder();
    defer_answer(&mut world, ROOT);
    park_holder(&mut world);
    assert_idle_without_tries(&world, REQUESTER);
    world.restart();
    assert_idle_without_tries(&world, REQUESTER);
    read_and_park(&mut world, ROOT, ATTEMPT);
    assert_idle_without_tries(&world, REQUESTER);

    world.claim(ROOT, ATTEMPT + 1);
    answer(&mut world, ROOT, ORDINARY);
    assert!(
        world
            .run_context(REQUESTER)
            .inbox
            .iter()
            .any(|word| word.kind == MessageKind::Answer { question: OWN_QUESTION })
    );
    met(&world, ANSWER_MET);
    read_and_park_requester(&mut world, ATTEMPT + 1);
    assert!(first_holding(&world).expect("held question").deferral.is_none());
    assert_reminder(&world, REQUESTER, QUESTION);
    read_and_park_requester(&mut world, ATTEMPT + 2);
    // The next park reminds the holder of its kept answer.
    assert_eq!(world.record(REQUESTER).phase, Phase::Active(Active::Due));
    let context = world.run_context(REQUESTER);
    let [reminder] = context.inbox.as_ref() else { panic!("one kept answer reminder") };
    assert_eq!(reminder.kind, MessageKind::HoldingReminder);
    assert!(reminder.words.starts_with(b"You heard message "));
    read_and_park_requester(&mut world, ATTEMPT + 3);
    assert_idle_without_tries(&world, REQUESTER);
}

pub(super) fn make_peer(world: &mut World, by: Party, executor: Executor) {
    let mut peer = jig_tasks_world::task_for(PEER, &[], executor);
    if let Party::Task(parent) = by {
        peer.funder = Funder::Task(parent);
        peer.numbers.budget = 100;
        peer.authority.budget.spend = 100;
    }
    assert_eq!(world.make(by, vec![peer]), Reply::Made(vec![PEER]));
}

fn sibling_question() -> World {
    let mut world = holder();
    make_peer(&mut world, Party::Task(ROOT), Executor::Agent { charter: 1 });
    world.claim_budget(ROOT, ATTEMPT, 25);
    assert_eq!(
        response(&mut world, |reply_to| Event::Introduce { reply_to, by: ROOT, left: PEER, right: REQUESTER }),
        Reply::Done
    );
    defer_answer(&mut world, PEER);
    world
}

fn pass_answer_condition(world: &mut World, holder: EscalationHolder, relay: Option<QuestionRelay>) {
    world.send(Event::PassQuestion {
        asker: REQUESTER,
        question: OWN_QUESTION,
        offer: QuestionOffer { holder, since: world.env.wall, relay, holding: None, context: None },
    });
}

#[test]
fn a_first_holders_answer_meets_despite_quiet_answers() {
    let mut world = sibling_question();
    world.claim_budget(PEER, ATTEMPT, 25);
    park_holder(&mut world);
    answer(&mut world, PEER, ORDINARY);
    met(&world, ANSWER_MET);
}

#[test]
fn the_current_holders_answer_meets_a_deferral() {
    let mut world = sibling_question();
    start_other_holder(&mut world, false);
    pass_answer_condition(
        &mut world,
        EscalationHolder::Task(COVERING_TASK),
        Some(QuestionRelay { entry: OFFER, words: PASS_WORDS.into() }),
    );
    park_holder(&mut world);
    answer(&mut world, COVERING_TASK, ORDINARY);
    met(&world, ANSWER_MET);
    assert!(
        !world
            .record(REQUESTER)
            .inbox
            .iter()
            .find(|word| word.number == ORDINARY)
            .expect("ordinary answer delivered")
            .eligible
    );
}

#[test]
fn a_persons_inbox_answer_meets_a_deferral() {
    let mut world = sibling_question();
    pass_answer_condition(&mut world, EscalationHolder::Person(PERSON), None);
    park_holder(&mut world);
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerOfferedQuestion {
            reply_to,
            project: 1,
            asker: REQUESTER,
            word: Word {
                forced: false,
                number: ORDINARY,
                from: PERSON_PARTY,
                kind: MessageKind::Answer { question: OWN_QUESTION },
                words: b"here is the answer".as_slice().into(),
                at: Wall::EPOCH,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        }),
        Reply::Done
    );
    met(&world, ANSWER_MET);
    assert!(
        !world
            .record(REQUESTER)
            .inbox
            .iter()
            .find(|word| word.number == ORDINARY)
            .expect("ordinary answer delivered")
            .eligible
    );
}

fn watch_peer(world: &mut World) {
    defer_until(world, DeferUntil::Task { task: PEER }, Some(CONDITION));
}

fn ending_delegate() -> World {
    let mut world = holder();
    make_peer(&mut world, Party::Task(REQUESTER), Executor::Agent { charter: 1 });
    world.claim_budget(PEER, ATTEMPT, 25);
    watch_peer(&mut world);
    park_holder(&mut world);
    world
}

#[test]
fn a_delegates_result_meets_a_deferral_despite_quiet_notices() {
    let mut world = ending_delegate();
    world.finish(PEER);
    world.settle(PEER);
    met(&world, TASK_MET);
}

#[test]
fn a_person_tasks_answer_meets_a_deferral() {
    let mut world = coordinator_with_wake(&PERSON_REPORT_LIMITS, QUIET);
    make_peer(&mut world, Party::Task(REQUESTER), Executor::Person(PersonAddress::Person(PERSON)));
    watch_peer(&mut world);
    park_holder(&mut world);
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: PEER,
            person: PERSON,
            result: TaskResult::Report { raised: Box::new([]), words: b"here is the report".as_slice().into() },
        }),
        Reply::Done
    );
    world.settle(PEER);
    met(&world, TASK_MET);
}

fn restore_timer_holder() -> World {
    let mut world = holder();
    defer_until(&mut world, DeferUntil::Task { task: REQUESTER }, Some(CONDITION));
    park_holder(&mut world);
    // The durable rows are as an earlier build wrote them, not a new admission.
    let Some(Stored::Live(row)) = world.records.get_mut(&Key::Live(REQUESTER)) else { panic!("live holder") };
    row.question_lines[0].holding.as_mut().expect("held question").deferral.as_mut().expect("pending deferral").until =
        DeferUntil::At { at: AT };
    row.subscriptions[0].kind = timer(AT);
    world
}

#[test]
fn a_restored_timer_meets_a_deferral_despite_quiet_timers() {
    let mut world = restore_timer_holder();
    world.restart();
    world.elapse(Duration::from_nanos(AT.as_nanos() - 1));
    assert_idle_without_tries(&world, REQUESTER);
    world.elapse(Duration::from_nanos(1));
    met(&world, TIMER_MET);
}

#[test]
fn a_delegate_ending_meets_the_passed_up_holding_not_the_first() {
    let mut world = asked();
    let mut covering = task(COVERING_TASK, &[]);
    covering.numbers.budget = 200;
    covering.authority.budget.spend = 200;
    assert_eq!(world.make(PERSON_PARTY, vec![covering]), Reply::Made(vec![COVERING_TASK]));
    world.claim_budget(COVERING_TASK, ATTEMPT, 25);
    pass_up(&mut world);
    make_peer(&mut world, Party::Task(COVERING_TASK), Executor::Agent { charter: 1 });
    assert_eq!(
        defer_to(&mut world, COVERING, DeferUntil::Task { task: PEER }, Some(CONDITION), Some(BOUND), WHY),
        Reply::Done
    );
    read_run_inbox(&mut world, COVERING_TASK, ATTEMPT);
    world.terminal(COVERING_TASK, End::Parked);
    world.finish_task(PEER);
    let offer = world.record(ASKER).questions[0].offer.as_ref().expect("passed up");
    let met = offer.holding.as_ref().expect("covering holding").deferral.as_ref().expect("met deferral").met;
    let context = world.run_context(COVERING_TASK);
    let entry = context
        .inbox
        .iter()
        .find(|word| word.kind == MessageKind::DeferralMet { question: QUESTION })
        .expect("covering holder's met entry");
    assert_eq!(met, Some(entry.number));
    assert!(first_holding(&world).is_none());
}

#[test]
fn a_timer_overdue_at_restore_meets_its_deferral() {
    let mut world = restore_timer_holder();
    world.env.wall = Wall::from_nanos(AT.as_nanos() + 1);
    world.restart();
    world.elapse(Duration::ZERO);
    met(&world, TIMER_MET);
}

fn no_met_deferral(world: &World) {
    let holding = first_holding(world).expect("held question");
    assert!(holding.heard.is_some() && holding.deferral.is_none());
    assert!(world.record(REQUESTER).subscriptions.is_empty());
    assert!(
        !world
            .run_context(REQUESTER)
            .inbox
            .iter()
            .any(|word| word.kind == MessageKind::DeferralMet { question: QUESTION })
    );
}

fn ended_question_leaves_a_reminder_after_its_notice(world: &mut World) {
    no_met_deferral(world);
    assert!(
        world
            .run_context(REQUESTER)
            .inbox
            .iter()
            .any(|word| word.kind == MessageKind::QuestionEnded { question: OWN_QUESTION })
    );
    read_and_park_requester(world, ATTEMPT + 1);
    assert_reminder(world, REQUESTER, QUESTION);
}

#[test]
fn cancelling_the_answer_condition_ends_the_deferral() {
    let mut world = holder();
    defer_answer(&mut world, ROOT);
    park_holder(&mut world);
    assert_eq!(
        response(&mut world, |reply_to| Event::CancelQuestion { reply_to, task: REQUESTER, question: OWN_QUESTION }),
        Reply::Done
    );
    ended_question_leaves_a_reminder_after_its_notice(&mut world);
}

#[test]
fn the_asked_task_ending_unanswered_ends_the_deferral() {
    let mut world = sibling_question();
    park_holder(&mut world);
    world.claim_budget(PEER, ATTEMPT, 25);
    world.finish(PEER);
    world.settle(PEER);
    ended_question_leaves_a_reminder_after_its_notice(&mut world);
}

#[test]
fn unsubscribing_ends_the_deferral_and_parking_reminds() {
    let mut world = holder();
    defer_until(&mut world, DeferUntil::Task { task: REQUESTER }, Some(CONDITION));
    world.terminal(ASKER, End::Parked);
    assert_eq!(
        response(&mut world, |reply_to| Event::Unsubscribe { reply_to, task: REQUESTER, subscription: CONDITION }),
        Reply::Done
    );
    no_met_deferral(&world);
    read_run_inbox(&mut world, REQUESTER, ATTEMPT);
    world.terminal(REQUESTER, End::Parked);
    assert_reminder(&world, REQUESTER, QUESTION);
}

#[test]
fn losing_read_access_ends_a_deferral_and_judges_its_wakes() {
    for (another_wake, expected) in [(None, Phase::Active(Active::Due)), (Some(ORDINARY), Phase::Active(Active::Idle))]
    {
        let mut world = holder();
        make_peer(&mut world, PERSON_PARTY, Executor::Agent { charter: 1 });
        amend_asker_after(&mut world, &[PEER]);
        assert_eq!(
            defer_with_reading(
                &mut world,
                FIRST,
                DeferUntil::Task { task: PEER },
                Some(CONDITION),
                Some(BOUND),
                WHY,
                true
            ),
            Reply::Done
        );
        if let Some(number) = another_wake {
            subscribe_holder(&mut world, number);
        }
        park_holder(&mut world);
        world.send(Event::ReadingLost { project: 1, parties: Box::new([PERSON]) });
        let row = world.record(REQUESTER);
        assert_eq!(row.phase, expected);
        assert_eq!(row.subscriptions.first().map(|subscription| subscription.number), another_wake);
        let holding = first_holding(&world).expect("held question");
        assert!(holding.heard.is_some() && holding.deferral.is_none());
        assert_eq!(holding.reminder.is_some(), another_wake.is_none());
        assert!(row.inbox.is_empty());
    }
}

fn pending_task_deferral() -> World {
    let mut world = holder();
    make_peer(&mut world, Party::Task(REQUESTER), Executor::Agent { charter: 1 });
    assert_eq!(
        defer_to(&mut world, FIRST, DeferUntil::Task { task: PEER }, Some(CONDITION), Some(LATE_BOUND), WHY),
        Reply::Done
    );
    world
}

fn await_death_of_watch(world: &mut World) {
    park_holder(world);
    world.elapse(PACE);
    assert_idle_without_tries(world, REQUESTER);
    world.elapse(PACE);
    assert_idle_without_tries(world, REQUESTER);
    assert_eq!(
        response(world, |reply_to| Event::Unsubscribe { reply_to, task: REQUESTER, subscription: CONDITION }),
        Reply::Done
    );
    let holding = first_holding(world).expect("question remains held");
    assert!(holding.deferral.is_none());
    assert_eq!(holding.mark, Some(world.env.wall));
}

#[test]
fn a_dead_watch_immediately_reminds_a_stuck_holder() {
    let mut world = pending_task_deferral();
    await_death_of_watch(&mut world);
    paced_reminder(&world);
}

#[test]
fn a_dead_watch_restarts_the_pace_with_a_live_wake() {
    let mut world = pending_task_deferral();
    watch(&mut world, REQUESTER, ORDINARY, ROOT, true);
    await_death_of_watch(&mut world);
    assert_idle_without_tries(&world, REQUESTER);
    wait_for_pace(&mut world);
}

#[test]
fn removing_an_askers_dependency_keeps_the_watch_and_its_met_entry_restarts_the_pace() {
    let mut world = holder();
    make_peer(&mut world, PERSON_PARTY, Executor::Agent { charter: 1 });
    amend_asker_after(&mut world, &[PEER]);
    let until = DeferUntil::Task { task: PEER };
    assert_eq!(
        refused(
            defer_with_reading(&mut world, FIRST, until, Some(CONDITION), Some(BOUND), WHY, false),
            DeferralRefusal::Task { task: PEER }
        )
        .why,
        Refusal::Reference
    );
    defer_until(&mut world, until, Some(CONDITION));
    let installed = first_holding(&world).expect("held question").deferral.clone();
    amend_asker_after(&mut world, &[]);
    assert_eq!(first_holding(&world).expect("held question").deferral, installed);
    park_holder(&mut world);
    world.finish_task(PEER);
    met(&world, TASK_MET);
    watch(&mut world, REQUESTER, ORDINARY, ROOT, true);
    world.elapse(SINCE_DELAY); // Keep the entry waiting before the holder takes it.
    read_and_park_requester(&mut world, ATTEMPT + 1);
    assert_idle_without_tries(&world, REQUESTER);
    wait_for_pace(&mut world);
}

#[test]
fn an_unmet_answer_deferral_ends_six_hours_after_its_since() {
    let mut world = sibling_question();
    world.elapse(SINCE_DELAY);
    let since = world.env.wall;
    assert_eq!(
        defer_to(&mut world, FIRST, DeferUntil::Answer { question: OWN_QUESTION }, None, Some(LATE_BOUND), WHY),
        Reply::Done
    );
    park_holder(&mut world);
    let before = Duration::from_nanos(SIX_HOURS.as_nanos() - TICK.as_nanos());
    world.elapse(before);
    let holding = first_holding(&world).expect("held question");
    assert_eq!(holding.deferral.as_ref().map(|deferral| deferral.since), Some(since));
    assert_idle_without_tries(&world, REQUESTER);
    world.elapse(TICK);
    let holding = first_holding(&world).expect("held question");
    assert_eq!(holding.deferral, None, "no deferral remains keyed to the answer");
    assert_eq!(holding.mark, Some(world.env.wall));
    assert_eq!(world.record(REQUESTER).questions[0].number, OWN_QUESTION, "the answer credit remains open");
    assert_idle_without_tries(&world, REQUESTER);
    wait_for_pace(&mut world);
}

#[test]
fn a_task_deferral_overdue_at_restore_drops_its_watch() {
    let mut world = pending_task_deferral();
    park_holder(&mut world);
    world.env.wall = Wall::from_nanos(world.env.wall.as_nanos() + SIX_HOURS.as_nanos() + TICK.as_nanos());
    world.restart();
    world.elapse(Duration::ZERO);
    let holding = first_holding(&world).expect("held question");
    assert!(holding.deferral.is_none());
    assert!(world.record(REQUESTER).subscriptions.is_empty());
    paced_reminder(&world);
}

fn later_watch(world: &mut World) {
    defer_until(world, DeferUntil::Task { task: REQUESTER }, Some(LATER_CONDITION));
}

fn later_watch_still_waits(world: &World) {
    let waiting = first_holding(world).expect("held question").deferral.as_ref().expect("replacement still deferred");
    assert_eq!(waiting.until, DeferUntil::Task { task: REQUESTER });
    assert_eq!(waiting.condition, Some(LATER_CONDITION));
    assert_eq!(waiting.met, None);
    let row = world.record(REQUESTER);
    assert_eq!(
        row.subscriptions.as_ref(),
        &[Subscription {
            number: LATER_CONDITION,
            kind: SubscriptionKind::Task { target: REQUESTER, held: false, result: true }
        }]
    );
    assert!(!row.inbox.iter().any(|word| matches!(word.kind, MessageKind::Notice { .. } | MessageKind::Timer { .. })));
    assert_idle_without_tries(world, REQUESTER);
}

#[test]
fn a_replaced_answer_condition_no_longer_meets_anything() {
    let mut world = sibling_question();
    later_watch(&mut world);
    park_holder(&mut world);
    world.claim_budget(PEER, ATTEMPT, 25);
    answer(&mut world, PEER, ORDINARY);
    later_watch_still_waits(&world);
}

#[test]
fn a_replaced_watch_no_longer_meets_anything() {
    let mut world = holder();
    make_peer(&mut world, Party::Task(REQUESTER), Executor::Agent { charter: 1 });
    watch_peer(&mut world);
    later_watch(&mut world);
    park_holder(&mut world);
    world.claim_budget(PEER, ATTEMPT, 25);
    world.finish(PEER);
    world.settle(PEER);
    later_watch_still_waits(&world);
}

#[test]
fn a_replaced_restored_timer_no_longer_meets_anything() {
    let mut world = restore_timer_holder();
    world.restart();
    assert_eq!(message(&mut world, Party::Task(ROOT), REQUESTER, ORDINARY, MessageKind::Words), Reply::Done);
    world.claim(REQUESTER, ATTEMPT + 1);
    later_watch(&mut world);
    read_run_inbox(&mut world, REQUESTER, ATTEMPT + 1);
    assert_eq!(
        response(&mut world, |reply_to| Event::RecordWords {
            reply_to,
            task: REQUESTER,
            messages: Box::new([ORDINARY]),
        }),
        Reply::WordsRecorded { recorded: Box::new([ORDINARY]), unknown: Box::new([]) }
    );
    world.terminal(REQUESTER, End::Parked);
    world.elapse(Duration::from_nanos(AT.as_nanos()));
    later_watch_still_waits(&world);
}
