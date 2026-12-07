//! Admission and disarming, independent of condition arrivals (jig/docs/design/domain/tasks/deferrals.md, 3 and 6).

use super::*;
use skein_lib::Duration;

mod conditions;

const ROOT: u64 = 10;
const PEER: u64 = 11;
const UNRELATED: u64 = 12;
const GRANDCHILD: u64 = 13;
const OWN_QUESTION: u64 = 10;
const GRANDCHILD_QUESTION: u64 = 11;
const ORDINARY: u64 = 18;
const CONDITION: u64 = 20;
const LATER_CONDITION: u64 = 21;
const AT: Wall = Wall::from_nanos(30);
const BOUND: Wall = Wall::from_nanos(60);
const WHY: &[u8] = b"waiting for the decision";
const SIX_HOURS: Duration = Duration::from_secs(6 * 60 * 60);
const LATE_BOUND: Wall = Wall::from_nanos(Duration::from_secs(8 * 60 * 60).as_nanos());
const SINCE_DELAY: Duration = Duration::from_secs(60);

fn defer_to(
    world: &mut World,
    (task, asker, question): (u64, u64, u64),
    until: DeferUntil,
    subscription: Option<u64>,
    bound: Option<Wall>,
    words: &[u8],
) -> Reply {
    defer_with_reading(world, (task, asker, question), until, subscription, bound, words, true)
}

fn defer_with_reading(
    world: &mut World,
    (task, asker, question): (u64, u64, u64),
    until: DeferUntil,
    subscription: Option<u64>,
    bound: Option<Wall>,
    words: &[u8],
    reads_project: bool,
) -> Reply {
    let attempt = u32::try_from(world.runs[&task]).expect("test attempt number");
    let at = world.env.wall;
    response(world, |reply_to| Event::Defer {
        reply_to,
        project: 1,
        task,
        attempt,
        asker,
        question,
        until,
        words: words.into(),
        at,
        bound,
        subscription,
        reads_project,
    })
}

const FIRST: (u64, u64, u64) = (REQUESTER, ASKER, QUESTION);
const COVERING: (u64, u64, u64) = (COVERING_TASK, ASKER, QUESTION);

fn defer_first(world: &mut World, until: DeferUntil, subscription: Option<u64>) -> Reply {
    defer_to(world, FIRST, until, subscription, Some(BOUND), WHY)
}

pub(super) fn defer_pair(world: &mut World) {
    world.claim(REQUESTER, ATTEMPT);
    assert_eq!(defer_first(world, DeferUntil::Task { task: REQUESTER }, Some(CONDITION)), Reply::Done);
}

fn coordinator() -> World {
    coordinator_with(&LIMITS)
}

fn coordinator_with(limits: &Limits) -> World {
    coordinator_with_wake(limits, WakePolicy::DEFAULT)
}

fn coordinator_with_wake(limits: &Limits, wake: WakePolicy) -> World {
    let mut world = World::new(981, Limits { subscriptions: 1, ..*limits });
    let mut root = task(ROOT, &[]);
    root.numbers.budget = 5_000;
    root.authority.budget.spend = 5_000;
    let mut holder = task(REQUESTER, &[]);
    holder.funder = Funder::Task(ROOT);
    holder.wake = wake;
    holder.numbers.budget = 1_000;
    holder.authority.budget.spend = 1_000;
    let mut asker = task(ASKER, &[]);
    asker.funder = Funder::Task(REQUESTER);
    asker.numbers.budget = 500;
    asker.authority.budget.spend = 500;
    assert_eq!(world.make(PERSON_PARTY, vec![root]), Reply::Made(vec![ROOT]));
    assert_eq!(world.make(Party::Task(ROOT), vec![holder]), Reply::Made(vec![REQUESTER]));
    assert_eq!(world.make(Party::Task(REQUESTER), vec![asker]), Reply::Made(vec![ASKER]));
    world.claim_budget(ASKER, ATTEMPT, 25);
    world.claim_budget(REQUESTER, ATTEMPT, 25);
    assert_eq!(message(&mut world, Party::Task(ASKER), REQUESTER, QUESTION, MessageKind::Question), Reply::Done);
    world
}

fn first_holding(world: &World) -> Option<&HoldingState> {
    world
        .record(REQUESTER)
        .question_lines
        .iter()
        .find(|line| line.message == QUESTION)
        .expect("question line")
        .holding
        .as_ref()
}

fn timer(at: Wall) -> SubscriptionKind {
    SubscriptionKind::Timer { at, period: None }
}

fn subscribe_holder(world: &mut World, number: u64) {
    assert_eq!(
        response(world, |reply_to| Event::Subscribe {
            reply_to,
            task: REQUESTER,
            subscription: Subscription { number, kind: timer(AT) },
            reads_project: false,
        }),
        Reply::Done
    );
}

#[test]
fn a_deferral_keeps_each_until_and_replaces_its_condition_at_full_room() {
    // One delivery, one delegate result, one answer, two subscriptions.
    let mut world = coordinator_with(&Limits { inbox_messages: 5, run_inbox: 5, ..LIMITS });
    assert_eq!(message(&mut world, Party::Task(REQUESTER), ROOT, OWN_QUESTION, MessageKind::Question), Reply::Done);
    subscribe_holder(&mut world, ORDINARY);
    let inbox = world.record(ASKER).inbox.clone();
    assert!(world.record(REQUESTER).inbox.iter().any(|word| word.number == QUESTION));
    let watched = |target| SubscriptionKind::Task { target, held: false, result: true };
    for (until, condition) in [
        (DeferUntil::Answer { question: OWN_QUESTION }, None),
        (DeferUntil::Task { task: REQUESTER }, Some(Subscription { kind: watched(REQUESTER), number: CONDITION })),
        (
            DeferUntil::Task { task: REQUESTER },
            Some(Subscription { kind: watched(REQUESTER), number: LATER_CONDITION }),
        ),
        (DeferUntil::Answer { question: OWN_QUESTION }, None),
    ] {
        world.elapse(Duration::from_nanos(1));
        let number = condition.map(|subscription| subscription.number);
        assert_eq!(defer_first(&mut world, until, number), Reply::Done);
        assert_eq!(
            first_holding(&world),
            Some(&HoldingState {
                deferral: Some(Deferral {
                    until,
                    words: WHY.into(),
                    since: world.env.wall,
                    attempt: u32::try_from(ATTEMPT).unwrap(),
                    condition: number,
                    met: None,
                }),
                escalated: Some(jig_domain_tasks::AskedAbove::Question(OWN_QUESTION)),
                ..HoldingState::EMPTY
            })
        );
        let mut subscriptions = vec![Subscription { number: ORDINARY, kind: timer(AT) }];
        subscriptions.extend(condition);
        assert_eq!(world.record(REQUESTER).subscriptions.as_ref(), &subscriptions);
        assert_eq!(world.record(ASKER).inbox, inbox);
    }
}

fn refused(reply: Reply, why: DeferralRefusal) -> Problem {
    let Reply::Refused(problem) = reply else { panic!("expected {why:?}, got {reply:?}") };
    assert_eq!(problem.deferral_check(), Some(why));
    problem
}

#[test]
fn a_refused_deferral_does_not_replace_the_old_condition() {
    let mut world = coordinator();
    assert_eq!(defer_first(&mut world, DeferUntil::Task { task: REQUESTER }, Some(CONDITION)), Reply::Done);
    let old = world.record(REQUESTER).clone();
    let asker = world.record(ASKER).clone();
    for (until, words, why) in [
        (DeferUntil::At { at: AT }, b"".as_slice(), DeferralRefusal::Words),
        (DeferUntil::At { at: AT }, &[b'x'; 201], DeferralRefusal::Words),
        (DeferUntil::At { at: AT }, b"one\ntwo", DeferralRefusal::Words),
        (DeferUntil::At { at: AT }, "one\u{2028}two".as_bytes(), DeferralRefusal::Words),
        (DeferUntil::Answer { question: QUESTION }, WHY, DeferralRefusal::Answer { question: QUESTION }),
        (DeferUntil::At { at: AT }, WHY, DeferralRefusal::AtNotAllowed),
    ] {
        let reply = defer_to(&mut world, FIRST, until, Some(LATER_CONDITION), Some(BOUND), words);
        assert_eq!(refused(reply, why).why, Refusal::State);
        assert_eq!(*world.record(REQUESTER), old);
        assert_eq!(*world.record(ASKER), asker);
    }
}

#[test]
fn an_instant_is_refused_regardless_of_now_bound_or_horizon() {
    let mut world = coordinator();
    world.elapse(SINCE_DELAY);
    let before = world.record(REQUESTER).clone();
    let now = world.env.wall;
    let horizon = Wall::from_nanos(now.as_nanos() + SIX_HOURS.as_nanos());
    for (at, bound) in [
        (Wall::EPOCH, LATE_BOUND),
        (now, now),
        (horizon, horizon),
        (horizon, LATE_BOUND),
        (Wall::from_nanos(u64::MAX), LATE_BOUND),
    ] {
        let reply = defer_to(&mut world, FIRST, DeferUntil::At { at }, Some(CONDITION), Some(bound), WHY);
        assert_eq!(refused(reply, DeferralRefusal::AtNotAllowed).why, Refusal::State);
        assert_eq!(*world.record(REQUESTER), before);
        assert!(world.record(REQUESTER).subscriptions.is_empty());
    }
}

#[test]
fn the_work_check_precedes_the_watchs_reference_and_room_checks() {
    let mut world = coordinator();
    conditions::make_peer(&mut world, PERSON_PARTY, Executor::Agent { charter: 1 });
    assert_eq!(world.make(PERSON_PARTY, vec![task(UNRELATED, &[])]), Reply::Made(vec![UNRELATED]));
    world.finish_task(UNRELATED);
    subscribe_holder(&mut world, CONDITION);
    subscribe_holder(&mut world, LATER_CONDITION);
    let before = world.record(REQUESTER).clone();
    let new = LATER_CONDITION + 1;
    for task in [PEER, UNRELATED] {
        let reply = defer_with_reading(&mut world, FIRST, DeferUntil::Task { task }, Some(new), Some(BOUND), WHY, true);
        assert_eq!(refused(reply, DeferralRefusal::TaskNotWork { task }).why, Refusal::State);
        assert_eq!(*world.record(REQUESTER), before);
    }
    let mut expected = Problem::capacity(
        Some(REQUESTER),
        Refusal::Busy,
        Capacity {
            project: Some(1),
            by: Party::Task(REQUESTER),
            action: CapacityAction::Subscription { number: new },
            cause: CapacityCause::Subscriptions { limit: 2 },
        },
    );
    expected.set_deferral(Some(DeferralRefusal::Task { task: REQUESTER }), None);
    assert_eq!(defer_first(&mut world, DeferUntil::Task { task: REQUESTER }, Some(new)), Reply::Refused(expected));
    assert_eq!(*world.record(REQUESTER), before);
}

fn amend_asker_after(world: &mut World, after: &[u64]) {
    let number = world.record(ASKER).last_message.max(ORDINARY) + 1;
    assert_eq!(
        response(world, |reply_to| Event::Amend {
            reply_to,
            reads_project: true,
            by: Party::Task(REQUESTER),
            operation: tasks::Amend {
                funder: None,
                task: ASKER,
                stop_run: false,
                message: number,
                amendment: Box::new(Amendment {
                    cadence: None,
                    name: None,
                    tracked: None,
                    addressed: None,
                    instructions: None,
                    release: None,
                    spec: None,
                    wake: None,
                    wake_mark: None,
                    dependencies: Some(after.into()),
                    authority: None,
                    llm: None,
                    reason: WHY.into(),
                }),
            },
            places: Box::new([]),
        }),
        Reply::Done
    );
}

#[test]
fn a_deferral_needs_the_open_question_at_its_current_holder_and_a_bound() {
    let mut world = coordinator();
    let until = DeferUntil::Task { task: REQUESTER };
    world.claim(ROOT, ATTEMPT);
    let ask = world.record(ASKER).clone();
    let root = world.record(ROOT).clone();
    let wrong = defer_to(&mut world, (ROOT, ASKER, QUESTION), until, Some(CONDITION), Some(BOUND), WHY);
    assert_eq!(refused(wrong, DeferralRefusal::NotHeld { question: QUESTION }).why, Refusal::State);
    assert_eq!(*world.record(ROOT), root);
    assert_eq!(*world.record(ASKER), ask);

    assert_eq!(
        message(&mut world, Party::Task(REQUESTER), ASKER, ANSWER, MessageKind::Answer { question: QUESTION }),
        Reply::Done
    );
    let answered = world.record(REQUESTER).clone();
    assert_eq!(
        defer_first(&mut world, until, Some(CONDITION)),
        Reply::Refused(Problem::new(
            Some(ASKER),
            Refusal::QuestionAnswered { question: QUESTION, by: QuestionAnswerer::Task(REQUESTER) }
        ))
    );
    assert_eq!(*world.record(REQUESTER), answered);

    assert_eq!(message(&mut world, Party::Task(ASKER), REQUESTER, LATER_QUESTION, MessageKind::Question), Reply::Done);
    assert_eq!(
        response(&mut world, |reply_to| Event::CancelQuestion { reply_to, task: ASKER, question: LATER_QUESTION }),
        Reply::Done
    );
    let holder = world.record(REQUESTER).clone();
    let late = defer_to(&mut world, (REQUESTER, ASKER, LATER_QUESTION), until, Some(CONDITION), Some(BOUND), WHY);
    assert_eq!(refused(late, DeferralRefusal::NotOpen { question: LATER_QUESTION }).why, Refusal::State);
    assert_eq!(*world.record(REQUESTER), holder);

    let mut peer = task(PEER, &[]);
    peer.funder = Funder::Task(REQUESTER);
    assert_eq!(world.make(Party::Task(REQUESTER), vec![peer]), Reply::Made(vec![PEER]));
    world.claim(PEER, ATTEMPT);
    assert_eq!(
        response(&mut world, |reply_to| Event::Introduce { reply_to, by: REQUESTER, left: ASKER, right: PEER }),
        Reply::Done
    );
    assert_eq!(message(&mut world, Party::Task(ASKER), PEER, OWN_QUESTION, MessageKind::Question), Reply::Done);
    let peer = world.record(PEER).clone();
    let no_bound = defer_to(&mut world, (PEER, ASKER, OWN_QUESTION), until, Some(CONDITION), None, WHY);
    assert_eq!(refused(no_bound, DeferralRefusal::NoBound { question: OWN_QUESTION }).why, Refusal::State);
    assert_eq!(*world.record(PEER), peer);
}

#[test]
fn a_deferral_cannot_close_a_circle_through_a_tasks_end_or_an_answer() {
    let mut world = coordinator();
    let old = world.record(REQUESTER).clone();
    let direct = defer_first(&mut world, DeferUntil::Task { task: ASKER }, Some(CONDITION));
    assert_eq!(refused(direct, DeferralRefusal::Circle { question: QUESTION }).why, Refusal::Circle { cut: false });
    assert_eq!(*world.record(REQUESTER), old);
    let mut grandchild = task(GRANDCHILD, &[]);
    grandchild.funder = Funder::Task(ASKER);
    assert_eq!(world.make(Party::Task(ASKER), vec![grandchild]), Reply::Made(vec![GRANDCHILD]));
    world.claim(GRANDCHILD, ATTEMPT);
    assert_eq!(
        message(&mut world, Party::Task(GRANDCHILD), ASKER, GRANDCHILD_QUESTION, MessageKind::Question),
        Reply::Done
    );
    amend_asker_after(&mut world, &[GRANDCHILD]);
    let at = world.env.wall;
    assert_eq!(
        response(&mut world, |reply_to| Event::Defer {
            reply_to,
            project: 1,
            task: REQUESTER,
            attempt: u32::try_from(ATTEMPT).unwrap(),
            asker: ASKER,
            question: QUESTION,
            until: DeferUntil::Task { task: GRANDCHILD },
            words: WHY.into(),
            at,
            bound: Some(BOUND),
            subscription: Some(CONDITION),
            reads_project: true,
        }),
        Reply::Done
    );
    let rows = [REQUESTER, ASKER, GRANDCHILD].map(|task| world.record(task).clone());
    let indirect = defer_to(
        &mut world,
        (ASKER, GRANDCHILD, GRANDCHILD_QUESTION),
        DeferUntil::Answer { question: QUESTION },
        None,
        Some(BOUND),
        WHY,
    );
    assert_eq!(
        refused(indirect, DeferralRefusal::Circle { question: GRANDCHILD_QUESTION }).why,
        Refusal::Circle { cut: false }
    );
    for row in rows {
        assert_eq!(*world.record(row.number), row);
    }
}

fn pass(world: &mut World) {
    assert_eq!(world.make(PERSON_PARTY, vec![task(COVERING_TASK, &[])]), Reply::Made(vec![COVERING_TASK]));
    world.claim(COVERING_TASK, ATTEMPT);
    world.send(Event::PassQuestion {
        asker: ASKER,
        question: QUESTION,
        offer: QuestionOffer {
            holder: EscalationHolder::Task(COVERING_TASK),
            since: world.env.wall,
            relay: Some(QuestionRelay { entry: CONDITION + 1, words: PASS_WORDS.into() }),
            holding: None,
            context: None,
        },
    });
}

#[test]
fn a_passed_deferral_leaves_context_and_either_answer_disarms_the_new_condition() {
    for winner in [REQUESTER, COVERING_TASK] {
        let mut world = asked();
        defer_pair(&mut world);
        let old = first_holding(&world).unwrap().deferral.clone().unwrap();
        pass(&mut world);
        assert!(world.record(REQUESTER).subscriptions.is_empty());
        assert_eq!(first_holding(&world), None);
        let offer = world.record(ASKER).questions[0].offer.as_ref().unwrap();
        assert_eq!(offer.holding, None);
        assert_eq!(offer.context, Some(Deferral { condition: None, met: None, ..old }));
        assert_eq!(
            refused(
                defer_first(&mut world, DeferUntil::Task { task: REQUESTER }, Some(LATER_CONDITION)),
                DeferralRefusal::NotHeld { question: QUESTION }
            )
            .why,
            Refusal::State
        );
        let fresh = LATER_CONDITION + 1;
        assert_eq!(
            defer_to(&mut world, COVERING, DeferUntil::Task { task: COVERING_TASK }, Some(fresh), Some(BOUND), WHY),
            Reply::Done
        );
        let offer = world.record(ASKER).questions[0].offer.as_ref().unwrap();
        assert_eq!(offer.holding.as_ref().unwrap().deferral.as_ref().unwrap().condition, Some(fresh));
        assert_eq!(
            world.record(COVERING_TASK).subscriptions.as_ref(),
            &[Subscription {
                number: fresh,
                kind: SubscriptionKind::Task { target: COVERING_TASK, held: false, result: true }
            }]
        );
        assert_eq!(
            message(&mut world, Party::Task(winner), ASKER, fresh + 1, MessageKind::Answer { question: QUESTION }),
            Reply::Done
        );
        assert!(world.record(ASKER).questions.is_empty());
        assert!(world.record(COVERING_TASK).subscriptions.is_empty());
    }
}

#[test]
fn ending_a_question_or_its_holder_disarms_its_deferral() {
    let mut world = asked();
    defer_pair(&mut world);
    assert_eq!(
        response(&mut world, |reply_to| Event::CancelQuestion { reply_to, task: ASKER, question: QUESTION }),
        Reply::Done
    );
    assert!(world.record(REQUESTER).subscriptions.is_empty());
    assert!(world.record(REQUESTER).question_lines.is_empty());

    let mut world = passed();
    assert_eq!(
        defer_to(&mut world, COVERING, DeferUntil::Task { task: COVERING_TASK }, Some(CONDITION), Some(BOUND), WHY),
        Reply::Done
    );
    world.finish(COVERING_TASK);
    world.settle(COVERING_TASK);
    assert_eq!(world.record(ASKER).questions[0].offer.as_ref().unwrap().holding, None);
    world.elapse(Duration::from_nanos(AT.as_nanos()));
    assert!(world.record(ASKER).inbox.is_empty());
}
