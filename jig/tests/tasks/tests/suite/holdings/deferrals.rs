//! Connector holding reminders and deferrals (jig/docs/design/domain/tasks/holdings.md, 6 and 8).
use super::*;
use tasks::{Active, DeferUntil, DeferralRefusal, MessageKind, Phase};

const PACE: Duration = Duration::from_secs(30 * 60);
const HORIZON: Duration = Duration::from_secs(6 * 60 * 60);
const TICK: Duration = Duration::from_nanos(1);
const WATCHED: u64 = 2;
const QUESTION: u64 = 40;
const WHY: &[u8] = b"waiting for the report";
const REMINDER: &[u8] = b"You heard review and left it: settle it or defer it.";

fn assigned(limits: &tasks::Limits, ended_by: tasks::EndedBy) -> World {
    let mut world = agent_with(limits, ended_by, tasks::ResultsWake::Never);
    world.send(assign(SUBJECT, 1));
    world.claim_budget(HOLDER, ATTEMPT, 10);
    world
}

fn pending(world: &World) -> &tasks::HoldingState {
    &world.record(HOLDER).connector_holdings()[0].state
}

fn read_offer(world: &mut World) {
    let offer = page(world, tasks::Reasons::ALL);
    stage_turn(world, 1, FENCE, &numbers(&offer), &[]);
    commit(world);
}

fn park(world: &mut World) {
    world.terminal(HOLDER, tasks::End::Parked);
}

fn idle(world: &World) {
    assert_eq!(world.record(HOLDER).phase, Phase::Active(Active::Idle));
    assert!(page(world, tasks::Reasons::EMPTY).iter().all(|word| !matches!(
        word.kind,
        MessageKind::Holding | MessageKind::HoldingReminder | MessageKind::HoldingMet
    )));
}

fn entry(world: &World, kind: &MessageKind, text: &[u8]) -> u64 {
    assert_eq!(world.record(HOLDER).phase, Phase::Active(Active::Due));
    let words = page(world, tasks::Reasons::EMPTY);
    let [delivery] = words.as_ref() else { panic!("one projected holding entry: {words:?}") };
    assert_eq!(&delivery.kind, kind);
    assert_eq!(delivery.from, tasks::Party::Task(HOLDER));
    assert_eq!(delivery.words.as_ref(), text);
    delivery.number
}

fn reminder(world: &World) -> u64 {
    entry(world, &MessageKind::HoldingReminder, REMINDER)
}

fn take_and_park(world: &mut World, entries: &[u64], at: Wall) {
    let last = entries.last().copied();
    world.claim(HOLDER, ATTEMPT + 1);
    let reply_to = world.to();
    world.env.wall = at;
    world.send(tasks::Event::Turn {
        reply_to,
        task: HOLDER,
        attempt: ATTEMPT + 1,
        turn: 1,
        read: last,
        offered: last,
        refused: Box::new([]),
        outstanding: entries.into(),
        holding_offers: Box::new([]),
        cumulative: 0,
    });
    park(world);
}

fn on_pace(world: &mut World) {
    idle(world);
    world.elapse(Duration::from_nanos(PACE.as_nanos() - 1));
    idle(world);
    world.elapse(TICK);
    reminder(world);
}

#[test]
fn a_connector_reminder_wakes_at_park_and_on_its_fence_pace() {
    for ended_by in [tasks::EndedBy::Requester, tasks::EndedBy::Standing] {
        let mut world = assigned(&LIMITS, ended_by);
        read_offer(&mut world);
        let tries = world.record(HOLDER).tries();
        let activations = world.activations(HOLDER);
        stage_end(&mut world, tasks::End::Parked);
        assert!(world.staged_requests().iter().any(|request| matches!(request,
            tasks::Request::HoldingEntriesDue { task: HOLDER, entries } if entries.len() == 1)));
        commit(&mut world);
        assert_eq!(world.record(HOLDER).tries(), tries);
        assert_eq!(world.activations(HOLDER), activations + 1);
        let number = reminder(&world);
        take_and_park(&mut world, &[number], LATER_FENCE);
        assert_eq!(pending(&world).mark, Some(LATER_FENCE));
        on_pace(&mut world);
    }
}

fn answer(world: &mut World, generation: u64, until: DeferUntil, words: &[u8], reply: HoldingNews) {
    world.stage(tasks::Event::DeferHolding {
        connector: CONNECTOR,
        task: HOLDER,
        subject: SUBJECT.into(),
        generation,
        attempt: u32::try_from(ATTEMPT).expect("fixture attempt"),
        until,
        words: words.into(),
    });
    assert_eq!(news(world), [(CONNECTOR, HOLDER, SUBJECT.into(), generation, reply)]);
    commit(world);
}

fn defer(world: &mut World, until: DeferUntil) {
    answer(
        world,
        1,
        until,
        WHY,
        HoldingNews::Deferred { attempt: u32::try_from(ATTEMPT).expect("fixture attempt"), until, words: WHY.into() },
    );
}

fn watch() -> DeferUntil {
    DeferUntil::Task { task: WATCHED }
}

fn delegate(world: &mut World) {
    let mut child = task(WATCHED, &[]);
    child.funder = tasks::Funder::Task(HOLDER);
    child.numbers.budget = 50;
    child.authority.budget.spend = 50;
    assert_eq!(world.make(tasks::Party::Task(HOLDER), vec![child]), Reply::Made(vec![WATCHED]));
}

#[test]
fn a_connector_watch_silences_reminders_until_met_and_fenced() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    delegate(&mut world);
    read_offer(&mut world);
    defer(&mut world, watch());
    park(&mut world);
    idle(&world);
    world.elapse(PACE.saturating_add(PACE));
    idle(&world);
    world.finish_task(WATCHED);
    let number = entry(&world, &MessageKind::HoldingMet,
        b"Your deferral of review is met: task 2 has ended. You deferred it because waiting for the report. Settle it, or defer it again.");
    assert!(world.record(HOLDER).subscriptions.is_empty());
    let fence = Wall::from_nanos(world.env.wall.as_nanos() + 1);
    take_and_park(&mut world, &[number], fence);
    assert!(pending(&world).deferral.is_none());
    assert_eq!(pending(&world).mark, Some(fence));
    on_pace(&mut world);
}

fn live_condition(world: &World) -> u64 {
    pending(world).deferral.as_ref().and_then(|row| row.condition).expect("a live condition")
}

#[test]
fn a_dead_connector_watch_immediately_reminds_even_if_unheard() {
    for inaccessible in [false, true] {
        let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
        delegate(&mut world);
        assert!(pending(&world).heard.is_none());
        let since = world.env.wall;
        defer(&mut world, watch());
        park(&mut world);
        idle(&world);
        let subscription = live_condition(&world);
        world.elapse(TICK);
        let event = if inaccessible {
            tasks::Event::Notice {
                task: HOLDER,
                word: tasks::Word {
                    forced: false,
                    number: QUESTION,
                    from: tasks::Party::Task(WATCHED),
                    kind: MessageKind::Notice { subscription, target: WATCHED, state: tasks::NoticeState::Unreadable },
                    words: Box::new([]),
                    at: world.env.wall,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            }
        } else {
            tasks::Event::Unsubscribe { reply_to: world.to(), task: HOLDER, subscription }
        };
        world.stage(event);
        assert_eq!(news(&world), [heard(SUBJECT, 1, since), ended(false)]);
        commit(&mut world);
        assert!(pending(&world).deferral.is_none());
        assert!(world.record(HOLDER).subscriptions.is_empty());
        assert_eq!(pending(&world).heard, Some(tasks::Heard { attempt: 2, at: since }));
        assert_eq!(pending(&world).mark, Some(world.env.wall));
        reminder(&world);
    }
}

fn at(world: &World, after: Duration) -> DeferUntil {
    DeferUntil::At { at: Wall::from_nanos(world.env.wall.as_nanos() + after.as_nanos()) }
}

#[test]
fn a_connector_timer_admits_six_hours_but_no_more() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    let horizon = world.env.wall.as_nanos() + HORIZON.as_nanos();
    let too_far = at(&world, HORIZON.saturating_add(TICK));
    answer(&mut world, 1, too_far, WHY, HoldingNews::DeferRefused { refusal: DeferralRefusal::AtHorizon { horizon } });
    assert!(pending(&world).deferral.is_none());
    let edge = at(&world, HORIZON);
    defer(&mut world, edge);
    park(&mut world);
    world.elapse(Duration::from_nanos(HORIZON.as_nanos() - 1));
    idle(&world);
    world.elapse(TICK);
    entry(&world, &MessageKind::HoldingMet,
        b"Your deferral of review is met: the time you named has come. You deferred it because waiting for the report. Settle it, or defer it again.");
}

fn question(world: &mut World, from: u64, to: u64) {
    let reply_to = world.to().into_token();
    world.send(tasks::Event::Message {
        reply_to: ReplyTo::new(reply_to),
        project: 1,
        operation: tasks::Message {
            task: to,
            word: tasks::Word {
                forced: false,
                number: QUESTION,
                from: tasks::Party::Task(from),
                kind: MessageKind::Question,
                words: b"is it ready?".as_slice().into(),
                at: world.env.wall,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        },
    });
    assert_eq!(world.replies[&reply_to.raw()], Reply::Done);
}

#[test]
fn an_unmet_connector_answer_deferral_dies_at_six_hours() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    delegate(&mut world);
    question(&mut world, HOLDER, WATCHED);
    read_offer(&mut world);
    defer(&mut world, DeferUntil::Answer { question: QUESTION });
    park(&mut world);
    world.elapse(Duration::from_nanos(HORIZON.as_nanos() - 1));
    idle(&world);
    world.elapse(TICK);
    assert!(pending(&world).deferral.is_none());
    assert_eq!(pending(&world).mark, Some(world.env.wall));
    reminder(&world);
}

#[test]
fn a_connector_deferral_refuses_the_check_that_failed() {
    let mut world = assigned(&tasks::Limits { subscriptions: 1, ..LIMITS }, tasks::EndedBy::Requester);
    let until = at(&world, PACE);
    for (generation, condition, words, refusal) in [
        (2, until, WHY, DeferralRefusal::HoldingNotHeld),
        (1, until, b"", DeferralRefusal::Words),
        (1, until, &[b'x'; 201], DeferralRefusal::Words),
        (1, until, b"two\nlines", DeferralRefusal::Words),
        (1, DeferUntil::Answer { question: QUESTION }, WHY, DeferralRefusal::Answer { question: QUESTION }),
        (1, watch(), WHY, DeferralRefusal::Task { task: WATCHED }),
    ] {
        answer(&mut world, generation, condition, words, HoldingNews::DeferRefused { refusal });
        assert!(pending(&world).deferral.is_none());
    }
    let DeferUntil::At { at } = until else { unreachable!() };
    for number in [QUESTION, QUESTION + 1] {
        let reply_to = world.to().into_token();
        world.send(tasks::Event::Subscribe {
            reply_to: ReplyTo::new(reply_to),
            task: HOLDER,
            reads_project: false,
            subscription: tasks::Subscription { number, kind: tasks::SubscriptionKind::Timer { at, period: None } },
        });
        assert_eq!(world.replies[&reply_to.raw()], Reply::Done);
    }
    answer(&mut world, 1, until, WHY, HoldingNews::DeferRefused { refusal: DeferralRefusal::ConditionRoom });
    assert!(pending(&world).deferral.is_none());
}

#[test]
fn replacing_and_settling_a_connector_deferral_disarm_its_conditions() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    delegate(&mut world);
    defer(&mut world, watch());
    let watch = live_condition(&world);
    let timer = at(&world, PACE);
    defer(&mut world, timer);
    let condition = live_condition(&world);
    assert_ne!(condition, watch);
    assert_eq!(world.record(HOLDER).subscriptions.iter().map(|row| row.number).collect::<Vec<_>>(), [condition]);
    world.stage(settle(1));
    assert!(world.staged_requests().iter().any(|request| matches!(request,
        tasks::Request::Save { record: tasks::Stored::Live(row) } if row.number == HOLDER && row.subscriptions.is_empty())));
    commit(&mut world);
    assert_eq!(world.record(HOLDER).connector_holdings(), []);
    assert!(world.record(HOLDER).subscriptions.is_empty());
}

#[test]
fn connector_and_question_reminders_share_a_numbering_batch_and_activation() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Result);
    delegate(&mut world);
    world.claim(WATCHED, 1);
    question(&mut world, WATCHED, HOLDER);
    world.terminal(WATCHED, finished());
    read_offer(&mut world);
    let activations = world.activations(HOLDER);
    stage_end(&mut world, tasks::End::Parked);
    let batches: Vec<_> = world
        .staged_requests()
        .iter()
        .filter_map(|request| {
            if let tasks::Request::HoldingEntriesDue { task: HOLDER, entries } = request {
                Some(entries.len())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(batches, [2]);
    commit(&mut world);
    assert_eq!(world.activations(HOLDER), activations + 1);
    let context = &world.contexts[&HOLDER];
    assert!(context.inbox.iter().any(|word| word.kind == MessageKind::HoldingReminder));
    assert!(context.inbox.iter().any(|word| word.kind == MessageKind::QuestionReminder { question: QUESTION }));
    let entries = numbers(&page(&world, tasks::Reasons::EMPTY));
    assert_eq!(entries.len(), 2);
    take_and_park(&mut world, &entries, LATER_FENCE);
    idle(&world);
    let activations = world.activations(HOLDER);
    world.elapse(PACE);
    assert_eq!(world.activations(HOLDER), activations + 1);
    let entries = page(&world, tasks::Reasons::EMPTY);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].kind, MessageKind::QuestionReminder { question: QUESTION });
    assert_eq!(entries[1].kind, MessageKind::HoldingReminder);
}

fn ended(met: bool) -> super::Receipt {
    (CONNECTOR, HOLDER, SUBJECT.into(), 1, HoldingNews::DeferralEnded { met })
}

#[test]
fn a_timed_deferral_notifies_its_owner_when_it_meets() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    read_offer(&mut world);
    let until = at(&world, PACE);
    defer(&mut world, until);
    park(&mut world);
    world.stage_elapse(PACE);
    assert_eq!(news(&world), [ended(true)]);
}

#[test]
fn a_task_deferral_notifies_its_owner_when_it_dies() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    delegate(&mut world);
    read_offer(&mut world);
    defer(&mut world, watch());
    park(&mut world);
    world.stage_elapse(HORIZON);
    assert_eq!(news(&world), [ended(false)]);
}

#[test]
fn the_owner_ending_a_holding_gets_no_deferral_end_notice() {
    for event in [settle(1), assign(SUBJECT, 2)] {
        let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
        let until = at(&world, PACE);
        defer(&mut world, until);
        world.stage(event);
        assert_eq!(news(&world), []);
    }
}

#[test]
fn an_unmet_subject_deferral_dies_and_reminds_at_six_hours() {
    let mut world = assigned(&LIMITS, tasks::EndedBy::Requester);
    delegate(&mut world);
    question(&mut world, HOLDER, WATCHED);
    let reply_to = world.to();
    let until = DeferUntil::Answer { question: QUESTION };
    let attempt = u32::try_from(ATTEMPT).expect("fixture attempt");
    world.stage(tasks::Event::DeferSubject {
        reply_to,
        task: HOLDER,
        subject: SUBJECT.into(),
        until,
        attempt,
        words: WHY.into(),
        message: QUESTION + 1,
    });
    assert_eq!(
        news(&world),
        [(CONNECTOR, HOLDER, SUBJECT.into(), 1, HoldingNews::Deferred { attempt, until, words: WHY.into() })]
    );
    commit(&mut world);
    park(&mut world);
    world.elapse(Duration::from_nanos(HORIZON.as_nanos() - 1));
    idle(&world);
    world.elapse(TICK);
    assert!(pending(&world).deferral.is_none());
    assert_eq!(pending(&world).mark, Some(world.env.wall));
    reminder(&world);
}
