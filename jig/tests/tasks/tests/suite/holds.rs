const REQUESTER: u64 = 1;
const CHILD: u64 = 2;
const SUBSCRIPTION: u64 = 10;
const REPLY: u64 = 500;
use jig_domain_tasks::{
    Class, End, Event, Funder, Hold, HoldKind, Holding, MessageKind, Name, New, NoticeState, Party, Phase, Problem,
    Refusal, ResourceKind, Stored, Subscription, SubscriptionKind, Taken, Writer, WriterSlot,
};
use jig_tasks_world::{LIMITS, Reply, World, task};
use skein_lib::{Duration, ReplyTo, Token};

fn resource(value: u8) -> Holding {
    Holding::Write { resource: Name { connector: 1, path: Box::new([Box::new([value])]) }, kind: 1, idle_bound: None }
}

fn pool(value: u8) -> Holding {
    Holding::Slot { pool: Name { connector: 1, path: Box::new([Box::new([value])]) }, kind: 2 }
}

fn configured_pool(seed: u64) -> World {
    let mut world = World::new(seed, LIMITS);
    world.configure_holds(1, vec![ResourceKind { kind: 2, hold: HoldKind::Pooled { taken: Taken::Waits } }]);
    world
}

#[test]
fn two_tasks_want_the_last_slot_of_a_pool_and_the_second_takes_it_as_the_first_closes() {
    let mut world = configured_pool(308);
    let Holding::Slot { pool: name, .. } = pool(1) else { unreachable!() };
    world.send(Event::Slots { pool: name.clone(), slots: 1 });
    let mut first = task(1, &[]);
    first.holdings = Box::new([pool(1)]);
    let mut second = task(2, &[]);
    second.holdings = Box::new([pool(1)]);
    assert_eq!(world.make(Party::Person(1), vec![first, second]), Reply::Made(vec![1, 2]));
    assert!(world.record(1).holds_taken);
    assert!(!world.record(2).holds_taken);
    world.restart();
    assert!(!world.record(2).holds_taken);
    world.finish_task(1);
    assert!(world.record(2).holds_taken);
}

#[test]
fn a_pool_shrinking_while_its_slots_are_held_admits_nobody_until_it_drains() {
    let mut world = configured_pool(309);
    let Holding::Slot { pool: name, .. } = pool(2) else { unreachable!() };
    world.send(Event::Slots { pool: name.clone(), slots: 2 });
    let mut first = task(1, &[]);
    first.holdings = Box::new([pool(2)]);
    let mut second = task(2, &[]);
    second.holdings = Box::new([pool(2)]);
    let mut third = task(3, &[]);
    third.holdings = Box::new([pool(2)]);
    assert_eq!(world.make(Party::Person(1), vec![first, second, third]), Reply::Made(vec![1, 2, 3]));
    assert!(world.record(1).holds_taken && world.record(2).holds_taken);
    assert!(!world.record(3).holds_taken);
    world.send(Event::Slots { pool: name.clone(), slots: 1 });
    world.restart();
    world.finish_task(1);
    assert!(!world.record(3).holds_taken);
    world.finish_task(2);
    assert!(world.record(3).holds_taken);
}

#[test]
fn a_lost_pool_allocation_holds_its_task_without_releasing_its_slot() {
    let mut world = configured_pool(310);
    let Holding::Slot { pool: name, .. } = pool(3) else { unreachable!() };
    world.send(Event::Slots { pool: name.clone(), slots: 1 });
    let mut holder = task(1, &[]);
    holder.holdings = Box::new([pool(3)]);
    let mut waiter = task(2, &[]);
    waiter.holdings = Box::new([pool(3)]);
    assert_eq!(world.make(Party::Person(1), vec![holder, waiter]), Reply::Made(vec![1, 2]));
    world.send(Event::AllocationGone { pool: name, task: 1 });
    assert!(matches!(world.record(1).phase, Phase::Held { why: Hold::Drift, .. }));
    assert!(world.record(1).holds_taken);
    assert!(!world.record(2).holds_taken);
}

fn configured(seed: u64) -> World {
    let mut world = World::new(seed, LIMITS);
    world.configure_holds(1, vec![ResourceKind { kind: 1, hold: HoldKind::Exclusive { taken: Taken::Waits } }]);
    world
}

#[test]
fn two_tasks_each_wanting_two_holds_the_other_wants_never_wait_in_a_circle() {
    let mut world = configured(301);
    let mut first = task(1, &[]);
    first.holdings = Box::new([resource(1), resource(2)]);
    let mut second = task(2, &[]);
    second.holdings = Box::new([resource(2), resource(1)]);
    assert_eq!(world.make(Party::Person(1), vec![first, second]), Reply::Made(vec![1, 2]));
    assert!(world.record(1).holds_taken);
    assert!(!world.record(2).holds_taken);
    assert!(world.activations.contains(&1));
    assert!(!world.activations.contains(&2));
    world.restart();
    assert!(!world.record(2).holds_taken);
    world.finish_task(1);
    assert!(world.record(2).holds_taken);
    assert!(world.activations.contains(&2));
}

#[test]
fn a_task_waiting_past_its_bound_for_a_hold_is_held_and_its_requester_told() {
    let mut world = configured(302);
    assert_eq!(world.make(Party::Person(1), vec![task(1, &[])]), Reply::Made(vec![1]));
    let mut holder = task(2, &[]);
    holder.holdings = Box::new([resource(1)]);
    let mut waiter = task(3, &[]);
    waiter.holdings = Box::new([resource(1)]);
    assert_eq!(world.make(Party::Task(1), vec![holder, waiter]), Reply::Made(vec![2, 3]));
    world.send(jig_domain_tasks::Event::Subscribe {
        reads_project: false,
        reply_to: ReplyTo::new(Token::new(500)),
        task: 1,
        subscription: Subscription {
            number: 10,
            kind: SubscriptionKind::Task { target: 3, held: true, result: false },
        },
    });
    world.restart();
    world.elapse(Duration::from_secs(11));
    assert!(matches!(world.record(3).phase, Phase::Held { why: Hold::HoldsWaited, .. }));
    assert!(!world.record(3).holds_taken);
    assert!(
        world
            .record(1)
            .inbox
            .iter()
            .any(|word| matches!(word.kind, MessageKind::Notice { target: 3, state: NoticeState::Held { .. }, .. }))
    );
}

#[test]
fn a_refusing_kind_rejects_the_whole_batch_and_names_the_holder() {
    let mut world = World::new(303, LIMITS);
    world.configure_holds(1, vec![ResourceKind { kind: 1, hold: HoldKind::Exclusive { taken: Taken::Refuses } }]);
    let mut first = task(1, &[]);
    first.holdings = Box::new([resource(1)]);
    assert_eq!(world.make(Party::Person(1), vec![first]), Reply::Made(vec![1]));
    let mut second = task(2, &[]);
    second.holdings = Box::new([resource(1)]);
    assert!(matches!(world.make(Party::Person(1), vec![second]), Reply::Refused(problem)
        if problem.why == Refusal::HoldTaken && problem.blocked_by.as_deref() == Some(&[1][..])));
}

const HOLDER: u64 = 1;
const FIRST_WAITER: u64 = 2;
const SECOND_WAITER: u64 = 3;
const GOAL: u64 = 4;
const QUEUED_RESOURCE: u8 = 1;

fn hold_waiter(number: u64, priority: Option<u32>) -> New {
    let mut waiter = task(number, &[]);
    waiter.holdings = Box::new([resource(QUEUED_RESOURCE)]);
    waiter.tracked = priority;
    waiter
}

fn held_world(seed: u64) -> World {
    let mut world = configured(seed);
    world.make(Party::Person(REQUESTER), vec![hold_waiter(HOLDER, None)]);
    world
}

fn free_holder(world: &mut World) {
    world.finish_task(HOLDER);
}

#[test]
fn the_lower_priority_number_gets_a_freed_hold_first() {
    let mut world = held_world(304);
    // The earlier task number and tied wait time favour priority 9.
    world.make(Party::Person(REQUESTER), vec![hold_waiter(FIRST_WAITER, Some(9)), hold_waiter(SECOND_WAITER, Some(1))]);
    free_holder(&mut world);
    assert!(world.record(SECOND_WAITER).holds_taken);
    assert!(!world.record(FIRST_WAITER).holds_taken);
}

#[test]
fn a_task_serving_no_goal_waits_behind_every_goal() {
    let mut world = held_world(319);
    world.make(Party::Person(REQUESTER), vec![hold_waiter(FIRST_WAITER, None), hold_waiter(SECOND_WAITER, Some(9))]);
    free_holder(&mut world);
    assert!(world.record(SECOND_WAITER).holds_taken);
    assert!(!world.record(FIRST_WAITER).holds_taken);
}

#[test]
fn a_delegate_waits_at_its_goals_priority() {
    let mut world = held_world(320);
    let mut goal = task(GOAL, &[]);
    goal.tracked = Some(1);
    world.make(Party::Person(REQUESTER), vec![hold_waiter(FIRST_WAITER, Some(5)), goal]);
    world.make(Party::Task(GOAL), vec![hold_waiter(SECOND_WAITER, None)]);
    free_holder(&mut world);
    assert!(world.record(SECOND_WAITER).holds_taken);
    assert!(!world.record(FIRST_WAITER).holds_taken);
}

fn saved_writer<'a>(world: &'a World, resource: &Name) -> Option<&'a WriterSlot> {
    world.records.values().find_map(|row| match row {
        Stored::Writer(slot) if &slot.resource == resource => Some(slot),
        _ => None,
    })
}

#[test]
fn a_run_hands_a_held_resource_to_a_procedure_while_it_still_holds_the_writer_slot() {
    let mut world = configured(305);
    let held = resource(4);
    let Holding::Write { resource: name, .. } = &held else { unreachable!() };
    let name = name.clone();
    let mut parent = task(1, &[]);
    parent.numbers.budget = 200;
    parent.authority.budget.spend = 200;
    parent.holdings = Box::new([held.clone()]);
    assert_eq!(world.make(Party::Person(1), vec![parent]), Reply::Made(vec![1]));
    assert_eq!(world.claim_budget_writing(1, 1, 50, Box::new([name.clone()])), Reply::Done);

    let mut procedure = task(2, &[]);
    procedure.funder = Funder::Task(1);
    procedure.holdings = Box::new([held]);
    assert_eq!(world.make(Party::Task(1), vec![procedure]), Reply::Made(vec![2]));
    assert!(world.record(1).holdings.is_empty());
    assert!(world.record(2).holds_taken);
    assert_eq!(saved_writer(&world, &name).map(|slot| slot.writer), Some(Writer::Run { task: 1, attempt: 1 }));
    assert_eq!(world.claim_budget_writing(2, 2, 50, Box::new([name.clone()])), Reply::WriterWaiting(name.clone()));

    world.send(Event::PreparationPaused { task: 2, reason: b"brief: no brief slot is free".as_slice().into() });
    assert_eq!(world.terminal(1, End::Parked), Reply::Acknowledged(jig_domain_tasks::Accepted::New));
    assert_eq!(saved_writer(&world, &name), None);
    world.elapse(Duration::from_secs(2));
    assert_eq!(world.claim_budget_writing(2, 3, 50, Box::new([name.clone()])), Reply::Done);
    assert_eq!(saved_writer(&world, &name).map(|slot| slot.writer), Some(Writer::Run { task: 2, attempt: 3 }));
}

#[test]
fn a_lost_writer_keeps_its_slot_across_restart_until_its_connector_reads_afresh() {
    let mut world = configured(306);
    let held = resource(5);
    let Holding::Write { resource: name, .. } = &held else { unreachable!() };
    let name = name.clone();
    let mut task = task(1, &[]);
    task.holdings = Box::new([held]);
    assert_eq!(world.make(Party::Person(1), vec![task]), Reply::Made(vec![1]));
    assert_eq!(world.claim_budget_writing(1, 1, 50, Box::new([name.clone()])), Reply::Done);
    let slot = saved_writer(&world, &name).expect("claimed writer").clone();
    world.send(Event::ReadAfresh { resource: name.clone() });
    assert_eq!(saved_writer(&world, &name), Some(&slot), "a fresh read does not free a live attempt");
    assert_eq!(world.terminal(1, End::Failed(Class::Lost)), Reply::Acknowledged(jig_domain_tasks::Accepted::New));
    world.restart();
    assert_eq!(saved_writer(&world, &name), Some(&WriterSlot { lost: true, ..slot }));
    world.send(Event::ReadAfresh { resource: name.clone() });
    assert_eq!(saved_writer(&world, &name), None);
    world.send(Event::ReadAfresh { resource: name.clone() });
    assert_eq!(saved_writer(&world, &name), None);
}

#[test]
fn a_connector_effect_waits_for_a_run_and_owns_the_writer_until_it_settles() {
    const ENTRY: u64 = 99;
    const OTHER_ENTRY: u64 = 100;
    let mut world = configured(307);
    let held = resource(6);
    let Holding::Write { resource: name, .. } = &held else { unreachable!() };
    let name = name.clone();
    let mut task = task(1, &[]);
    task.holdings = Box::new([held]);
    assert_eq!(world.make(Party::Person(1), vec![task]), Reply::Made(vec![1]));
    assert_eq!(world.claim_budget_writing(1, 1, 50, Box::new([name.clone()])), Reply::Done);
    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 1, resource: name.clone(), entry: ENTRY });
    assert_eq!(
        world.replies.last_key_value().expect("effect reply").1,
        &Reply::Refused(Problem::new(Some(1), Refusal::HoldTaken))
    );
    world.send(Event::EffectSettled { resource: name.clone(), entry: ENTRY, task: Some(1) });
    assert_eq!(saved_writer(&world, &name).map(|slot| slot.writer), Some(Writer::Run { task: 1, attempt: 1 }));
    assert_eq!(world.terminal(1, End::Parked), Reply::Acknowledged(jig_domain_tasks::Accepted::New));

    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 1, resource: name.clone(), entry: ENTRY });
    assert_eq!(world.replies.last_key_value().expect("effect reply").1, &Reply::Done);
    world.restart();
    let slot = saved_writer(&world, &name).expect("restored effect writer").clone();
    assert_eq!(slot.writer, Writer::Effect { entry: ENTRY });
    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 1, resource: name.clone(), entry: ENTRY });
    assert_eq!(world.replies.last_key_value().expect("effect reply").1, &Reply::Done);
    world.send(Event::EffectSettled { resource: name.clone(), entry: OTHER_ENTRY, task: None });
    assert_eq!(saved_writer(&world, &name), Some(&slot));
    world.send(Event::EffectSettled { resource: name.clone(), entry: ENTRY, task: Some(1) });
    assert_eq!(saved_writer(&world, &name), None);
    world.send(Event::EffectSettled { resource: name.clone(), entry: ENTRY, task: Some(1) });
    assert_eq!(saved_writer(&world, &name), None);
}

#[test]
fn a_run_writing_one_of_two_held_resources_leaves_the_other_to_its_delegates_effects() {
    let mut world = configured(321);
    let held10 = resource(10);
    let held11 = resource(11);
    let Holding::Write { resource: name10, .. } = &held10 else { unreachable!() };
    let Holding::Write { resource: name11, .. } = &held11 else { unreachable!() };
    let (name10, name11) = (name10.clone(), name11.clone());
    let mut parent = task(1, &[]);
    parent.holdings = Box::new([held10, held11]);
    assert_eq!(world.make(Party::Person(1), vec![parent]), Reply::Made(vec![1]));
    assert_eq!(world.claim_budget_writing(1, 1, 50, Box::new([name10.clone()])), Reply::Done);

    let writers =
        |world: &World| {
            world
                .records
                .values()
                .filter_map(|row| {
                    if let Stored::Writer(slot) = row { Some((slot.resource.clone(), slot.writer)) } else { None }
                })
                .collect::<Vec<_>>()
        };
    assert_eq!(writers(&world), vec![(name10.clone(), Writer::Run { task: 1, attempt: 1 })]);
    assert_eq!(world.make(Party::Task(1), vec![task(2, &[])]), Reply::Made(vec![2]));
    assert!(world.record(2).holdings.is_empty());
    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 2, resource: name11.clone(), entry: 70 });
    assert_eq!(world.replies.last_key_value().expect("effect reply").1, &Reply::Done);
    assert_eq!(
        writers(&world),
        vec![(name10.clone(), Writer::Run { task: 1, attempt: 1 }), (name11.clone(), Writer::Effect { entry: 70 }),]
    );

    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 2, resource: name11.clone(), entry: 71 });
    assert_eq!(
        world.replies.last_key_value().expect("effect reply").1,
        &Reply::Refused(Problem::new(Some(2), Refusal::HoldTaken))
    );
    assert_eq!(
        writers(&world),
        vec![(name10.clone(), Writer::Run { task: 1, attempt: 1 }), (name11.clone(), Writer::Effect { entry: 70 }),]
    );
    world.send(Event::EffectSettled { resource: name11.clone(), entry: 70, task: Some(2) });
    assert_eq!(writers(&world), vec![(name10.clone(), Writer::Run { task: 1, attempt: 1 })]);
    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 2, resource: name11.clone(), entry: 71 });
    assert_eq!(world.replies.last_key_value().expect("effect reply").1, &Reply::Done);
    assert_eq!(
        writers(&world),
        vec![(name10, Writer::Run { task: 1, attempt: 1 }), (name11, Writer::Effect { entry: 71 }),]
    );
}

#[test]
fn a_run_claimed_reading_only_takes_no_writer_slot() {
    let mut world = configured(322);
    let held = resource(12);
    let Holding::Write { resource: name, .. } = &held else { unreachable!() };
    let name = name.clone();
    let mut task = task(1, &[]);
    task.holdings = Box::new([held]);
    assert_eq!(world.make(Party::Person(1), vec![task]), Reply::Made(vec![1]));
    assert_eq!(world.claim_budget_writing(1, 1, 50, Box::new([])), Reply::Done);
    assert!(!world.records.values().any(|row| matches!(row, Stored::Writer(slot) if slot.resource == name)));

    let reply_to = world.to();
    world.send(Event::EffectInFlight { reply_to, task: 1, resource: name.clone(), entry: 72 });
    assert_eq!(world.replies.last_key_value().expect("effect reply").1, &Reply::Done);
    assert!(world.records.values().any(|row| matches!(row, Stored::Writer(slot)
        if slot.resource == name && slot.writer == Writer::Effect { entry: 72 })));
    assert_eq!(world.terminal(1, End::Parked), Reply::Acknowledged(jig_domain_tasks::Accepted::New));
    assert_eq!(saved_writer(&world, &name).map(|slot| slot.writer), Some(Writer::Effect { entry: 72 }));
}

#[test]
fn a_failed_child_keeps_its_resource_held_until_its_tree_root_closes() {
    let mut world = configured(311);
    assert_eq!(world.make(Party::Person(1), vec![task(1, &[])]), Reply::Made(vec![1]));
    let held = resource(7);
    let mut child = task(2, &[]);
    child.holdings = Box::new([held.clone()]);
    assert_eq!(world.make(Party::Task(1), vec![child]), Reply::Made(vec![2]));
    let mut waiter = task(3, &[]);
    waiter.holdings = Box::new([held.clone()]);
    assert_eq!(world.make(Party::Person(1), vec![waiter]), Reply::Made(vec![3]));
    assert!(!world.record(3).holds_taken);

    world.claim(2, 1);
    assert_eq!(
        world.terminal(
            2,
            End::Finished {
                result: jig_domain_tasks::TaskResult::Failure { reason: Box::new([1]) },
                cancel_delegates: false
            }
        ),
        Reply::Acknowledged(jig_domain_tasks::Accepted::New)
    );
    world.settle_effects(2);
    world.send(Event::Retained { task: 2, root: 1, holding: held.clone() });
    assert!(world.record(1).holdings.contains(&held));
    assert!(world.record(2).holdings.is_empty());
    world.release(2);
    assert!(!world.record(3).holds_taken);
    world.restart();
    assert!(world.record(1).holdings.contains(&held));
    assert!(!world.record(3).holds_taken);

    world.claim(1, 2);
    world.finish(1);
    world.settle(1);
    assert!(world.record(3).holds_taken);
}

#[test]
fn a_tree_root_can_retain_more_than_one_childs_per_task_hold_limit() {
    let mut limits = LIMITS;
    limits.holdings = 1;
    let mut world = World::new(312, limits);
    world.configure_holds(1, vec![ResourceKind { kind: 1, hold: HoldKind::Exclusive { taken: Taken::Waits } }]);
    assert_eq!(world.make(Party::Person(1), vec![task(1, &[])]), Reply::Made(vec![1]));
    for (task_number, held) in [(2, resource(8)), (3, resource(9))] {
        let mut child = task(task_number, &[]);
        child.holdings = Box::new([held.clone()]);
        assert_eq!(world.make(Party::Task(1), vec![child]), Reply::Made(vec![task_number]));
        world.claim_task(task_number);
        world.terminal(
            task_number,
            End::Finished {
                result: jig_domain_tasks::TaskResult::Failure { reason: Box::new([1]) },
                cancel_delegates: false,
            },
        );
        world.settle_effects(task_number);
        world.send(Event::Retained { task: task_number, root: 1, holding: held });
        world.release(task_number);
    }
    assert_eq!(world.record(1).holdings.len(), 2);
    world.restart();
    assert_eq!(world.record(1).holdings.len(), 2);
}

#[test]
fn a_held_notice_carries_the_holds_revision() {
    let mut world = World::new(317, LIMITS);
    assert_eq!(world.make(Party::Person(REQUESTER), vec![task(REQUESTER, &[])]), Reply::Made(vec![REQUESTER]));
    assert_eq!(world.make(Party::Task(REQUESTER), vec![task(CHILD, &[])]), Reply::Made(vec![CHILD]));
    world.send(Event::HoldTask { task: CHILD, why: Hold::Budget });
    world.send(Event::Subscribe {
        reads_project: false,
        reply_to: ReplyTo::new(Token::new(REPLY)),
        task: REQUESTER,
        subscription: Subscription {
            number: SUBSCRIPTION,
            kind: SubscriptionKind::Task { target: CHILD, held: true, result: false },
        },
    });
    let notice = &world.record(REQUESTER).inbox.last().expect("held notice").kind;
    assert_eq!(
        notice,
        &MessageKind::Notice { subscription: SUBSCRIPTION, target: CHILD, state: NoticeState::Held { revision: 1 } }
    );
}

#[test]
fn shared_writers_coexist_while_an_exclusive_waiter_resolves_in_order() {
    let mut world = configured(318);
    let Holding::Write { resource: shared, .. } = resource(11) else { unreachable!() };
    // The latest named report overrides the connector's default.
    world.report_resource(shared.clone(), HoldKind::Exclusive { taken: Taken::Waits });
    world.report_resource(shared.clone(), HoldKind::Shared);
    let mut first = task(1, &[]);
    first.holdings = Box::new([resource(11), resource(12)]);
    let mut second = task(2, &[]);
    second.holdings = Box::new([resource(11)]);
    let mut third = task(3, &[]);
    third.holdings = Box::new([resource(12)]);
    assert_eq!(world.make(Party::Person(1), vec![first, second, third]), Reply::Made(vec![1, 2, 3]));
    assert!(world.record(1).holds_taken && world.record(2).holds_taken);
    assert_eq!(world.record(3).phase, Phase::Waiting);
    world.restart();
    world.claim_fresh(2);
    world.finish(2);
    world.settle(2);
    assert_eq!(world.record(3).phase, Phase::Waiting);
    world.claim_fresh(1);
    world.finish(1);
    world.settle(1);
    assert!(world.record(3).holds_taken);
    world.claim_fresh(3);
    world.finish(3);
    world.settle(3);
    world.referee.assert_passed(318);
}
