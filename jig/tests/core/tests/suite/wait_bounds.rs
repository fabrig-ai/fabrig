//! Bound alarms over the core world, with the stock figures and supplied clocks.
use jig_core_world::{
    fixtures::{ask, delegate, live_row, member, run_with_deadline},
    world::{Setup, World},
};
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks::{self as tasks, Active, Hold, HoldSource, Phase};
use jig_test_domain as root;
use jig_test_domain::test_support as domain_test;
use skein_lib::{Duration, Env, ReplyTo, Time, Token, Wall};
use skein_world::inspect::Moment;

mod escalation_link;

const T: Wall = Wall::from_nanos(1_795_500_420_000_000_000); // 2026-11-24T06:07Z
const HOUR: u64 = 3600;
const NEWS: u64 = 24 * HOUR;
const RUN: u64 = 2 * HOUR;
const CHANNEL: Token = Token::new(7);

fn plus(at: Wall, seconds: u64) -> Wall {
    Wall::from_nanos(at.as_nanos() + Duration::from_secs(seconds).as_nanos())
}

fn clocks(world: &World, at: Wall) -> (Time, Wall) {
    let (now, wall) = world.clocks();
    (now.saturating_add(Duration::from_nanos(at.as_nanos() - wall.as_nanos())), at)
}

fn fire_at(world: &mut World, at: Wall) {
    let (now, at) = clocks(world, at);
    world.fire_due(now, at);
}

fn before(at: Wall) -> Wall {
    Wall::from_nanos(at.as_nanos() - 1)
}

fn plan(seed: u64) -> World {
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() })
}

fn plain(world: &mut World) -> u64 {
    let child = member(world, tasks::Executor::Agent { charter: 1 }, b"wait for news");
    delegate(world, world.assignments[0], 1, child)
}

fn task_event(world: &mut World, event: tasks::Event) {
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::task_input(event)));
}

fn subscribe(world: &mut World, task: u64, number: u64, at: Wall) {
    subscribe_timer(world, task, number, at, None);
}

fn subscribe_timer(world: &mut World, task: u64, number: u64, at: Wall, period: Option<Duration>) {
    task_event(
        world,
        tasks::Event::Subscribe {
            reply_to: ReplyTo::new(Token::new(number)),
            task,
            subscription: tasks::Subscription { number, kind: tasks::SubscriptionKind::Timer { at, period } },
            reads_project: false,
        },
    );
}

fn mark_park(world: &mut World, task: u64, at: Wall) {
    let (now, at) = clocks(world, at);
    world.set_clock(now, at);
    assert_eq!(world.task(), task);
    world.end(tasks::End::Parked, 0);
    assert_eq!(live_row(world, task).phase, Phase::Active(Active::Idle));
    assert_eq!(live_row(world, task).phase_since, at);
}

fn held(world: &World, task: u64, cause: Hold) -> &str {
    let phase = &live_row(world, task).phase;
    let Phase::Held { why, source: Some(source), .. } = phase else { panic!("expected a sourced hold: {phase:?}") };
    assert_eq!(*why, cause);
    let HoldSource::Wait { words } = source.as_ref() else { panic!("expected a wait source: {source:?}") };
    std::str::from_utf8(words).expect("wait words are text")
}

fn release(world: &mut World, task: u64, completion: u32) {
    let (requester, attempt) = world.assignments[0];
    let revision = live_row(world, task).revisions.hold;
    world.send(world.run_act(
        core::CallKey { task: requester, attempt, completion, position: 0 },
        ReplyTo::new(Token::new(9900 + u64::from(completion))),
        ops::Op::Release { task, revision, again: None },
        None,
    ));
}

fn read_timer(world: &mut World) {
    let read = world.assignment().messages.last().expect("the timer wake in the brief").number;
    world.turn(1, 0, Some(read), b"read the timer wake");
}

fn news_since(world: &World, task: u64) -> Wall {
    world.domain.core().waits(task).own.iter().find(|wait| wait.kind == core::WaitKind::News).expect("news wait").since
}

#[test]
fn a_periodic_timer_loop_is_held_once() {
    let seed = 17240;
    let mut world = run_with_deadline(seed, Some(plus(T, 72 * HOUR)));
    let task = plain(&mut world);
    subscribe_timer(&mut world, task, 3, plus(T, 5 * HOUR), Some(Duration::from_secs(5 * HOUR)));
    mark_park(&mut world, task, T);
    for n in 1..=4 {
        let wake = plus(T, n * 5 * HOUR);
        fire_at(&mut world, wake);
        assert_eq!(world.task(), task);
        read_timer(&mut world);
        mark_park(&mut world, task, plus(wake, 60));
        if n == 2 {
            assert_eq!(news_since(&world, task), T);
        }
    }
    let bound = plus(T, NEWS);
    fire_at(&mut world, before(bound));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    // Sample a forward wall correction without advancing elapsed time or firing the bound alarm.
    let (now, _) = world.clocks();
    let wall = plus(bound, 1);
    world.set_clock(now, wall);
    let env = Env { now, wall, limits: world.env().limits.engine };
    let mut outcomes = skein_lib::Queue::uncapped();
    core::engine::fire(world.domain.engine_mut(), &env, core::Timer::Answers, &mut outcomes);
    assert!(outcomes.is_empty());
    let moment = Moment { seed, at: now, iteration: world.iterations() };
    let finding = jig_inspect::records(world.domain.core(), moment, wall).expect_err("untaken news bound");
    assert!(finding.contains(&format!("jig task {task}: news ")), "{finding}");
    assert!(finding.contains(&format!("passed its bound {} ns without taking hold", bound.as_nanos())), "{finding}");

    world.fire_due(now, wall);
    let moment = Moment { iteration: world.iterations(), ..moment };
    assert_eq!(jig_inspect::records(world.domain.core(), moment, wall), Ok(()));
    let words = "Waited 24 h for news since 2026-11-24T06:07Z, through 4 timer wakes with no news: subscriptions 3, a timer at 2026-11-25T07:07Z.";
    assert_eq!(held(&world, task, Hold::Waited), words);
    let revision = live_row(&world, task).revisions.hold;
    fire_at(&mut world, plus(T, 25 * HOUR));
    fire_at(&mut world, plus(T, 30 * HOUR));
    assert_eq!(held(&world, task, Hold::Waited), words);
    assert_eq!(live_row(&world, task).revisions.hold, revision);
}

fn named(world: &mut World, completion: u32, action: ops::Op) -> core::CallPart {
    let key = world.call_key(completion);
    world.send(world.run_act(key, ReplyTo::new(Token::new(9800 + u64::from(completion))), action, None));
    let (_, answered, part) = world.answers.last().expect("named call answered");
    assert_eq!(*answered, key);
    part.clone()
}

fn arm_one_shot(world: &mut World, at: Wall) -> u64 {
    let kind = tasks::SubscriptionKind::Timer { at, period: None };
    let core::CallPart::Subscribed { subscription } = named(world, 1, ops::Op::Subscribe { kind }) else {
        panic!("timer subscription admitted")
    };
    subscription
}

#[test]
fn rearming_one_shot_timers_is_quiet() {
    let mut world = plan(17241);
    let task = plain(&mut world);
    let subscription = arm_one_shot(&mut world, plus(T, 5 * HOUR));
    mark_park(&mut world, task, T);
    for n in 1..=4 {
        let wake = plus(T, n * 5 * HOUR);
        fire_at(&mut world, wake);
        let refused = named(&mut world, 2, ops::Op::Unsubscribe { subscription });
        assert!(matches!(refused, core::CallPart::SubscriptionRefused(_)), "the elapsed one-shot is gone");
        let _next = arm_one_shot(&mut world, plus(wake, 5 * HOUR));
        read_timer(&mut world);
        mark_park(&mut world, task, plus(wake, 60));
        assert_eq!(news_since(&world, task), T);
    }
    fire_at(&mut world, plus(T, NEWS));
    assert!(held(&world, task, Hold::Waited).contains("through 4 timer wakes with no news"));
}

#[test]
fn a_quiet_run_that_parks_late_is_held_before_it_can_wake_again() {
    let mut world = plan(17242);
    let task = plain(&mut world);
    let wake = plus(T, 23 * HOUR);
    subscribe_timer(&mut world, task, 3, wake, Some(Duration::from_secs(HOUR)));
    mark_park(&mut world, task, T);
    fire_at(&mut world, wake);
    read_timer(&mut world);
    let assigned = world.assignments.len();
    let bound = plus(T, NEWS);
    fire_at(&mut world, bound);
    assert!(matches!(live_row(&world, task).phase, Phase::Active(Active::Running { .. })));
    assert!(world.inbound.last().is_some_and(|word| tasks::own_timer(task, word)), "a second timer word is unread");
    let late = plus(bound, 60);
    let (now, wall) = clocks(&world, late);
    world.set_clock(now, wall);
    world.end(tasks::End::Parked, 0);
    assert_eq!(world.assignments.len(), assigned);
    assert_eq!(
        held(&world, task, Hold::Waited),
        "Waited 24 h for news since 2026-11-24T06:07Z, through 1 timer wake with no news: subscriptions 3, a timer at 2026-11-25T07:07Z."
    );
}

fn topic_news(world: &mut World, task: u64, class: tasks::NewsClass) {
    let at = world.clocks().1;
    let up = domain_test::core_mut(&mut world.domain).connector_news(
        task,
        5,
        class,
        false,
        Box::from(*b"topic changed"),
        at,
    );
    world.send(root::Event::connector_up(1, jig_domain_contract::Up::Topics(up.expect("topic's news is kept"))));
}

#[test]
fn topic_news_carried_by_a_timer_wake_or_relayed_to_it_starts_a_fresh_wait() {
    let mut world = plan(17243);
    let task = plain(&mut world);
    let period = 20 * HOUR;
    subscribe_timer(&mut world, task, 3, plus(T, period), Some(Duration::from_secs(period)));
    world.send(root::Event::connector_up(
        1,
        jig_domain_contract::Up::Topics(jig_domain_contract::topics::Up::Subscribe {
            reply: ReplyTo::new(Token::new(5)),
            task,
            subscription: tasks::Subscription {
                number: 5,
                kind: tasks::SubscriptionKind::Topic { connector: 0, topic: 5 },
            },
        }),
    ));
    assert_eq!(live_row(&world, task).authority.budget.deadline, None);
    mark_park(&mut world, task, T);
    for n in 1..=4 {
        let wake = plus(T, n * period);
        if n % 2 == 1 {
            fire_at(&mut world, before(wake));
            topic_news(&mut world, task, tasks::NewsClass::Kept);
            assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
        }
        fire_at(&mut world, wake);
        let read = if n % 2 == 1 {
            let messages = &world.assignment().messages;
            assert!(messages.iter().any(|word| matches!(word.kind, tasks::MessageKind::News { .. })));
            messages.last().expect("the carried timer").number
        } else {
            assert!(world.assignment().messages.iter().all(|word| tasks::own_timer(task, word)));
            topic_news(&mut world, task, tasks::NewsClass::Wakes);
            let relayed = world.inbound.last().expect("the relayed news");
            assert!(matches!(relayed.kind, tasks::MessageKind::News { .. }));
            relayed.number
        };
        world.turn(1, 0, Some(read), b"read the timer and news");
        let park = plus(wake, 60);
        mark_park(&mut world, task, park);
        assert_eq!(news_since(&world, task), park);
    }
    assert_eq!(live_row(&world, task).revisions.hold, 0);
}

#[test]
fn a_timer_run_that_takes_a_step_parks_with_a_fresh_wait() {
    let mut world = plan(17244);
    let task = plain(&mut world);
    let wake = plus(T, 23 * HOUR);
    subscribe_timer(&mut world, task, 3, wake, Some(Duration::from_secs(2 * HOUR)));
    mark_park(&mut world, task, T);
    fire_at(&mut world, wake);
    world.hold_writes = true;
    world.call(1, 9710);
    assert_eq!(world.pending_writes.len(), 1, "admitted an effect");
    read_timer(&mut world);
    let park = plus(wake, 60);
    mark_park(&mut world, task, park);
    assert_eq!(news_since(&world, task), park);
    fire_at(&mut world, plus(T, NEWS));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
}

#[test]
fn restart_preserves_the_park_and_its_quiet_wake_count() {
    let seed = 17245;
    let mut world = plan(seed);
    let task = plain(&mut world);
    subscribe_timer(&mut world, task, 3, plus(T, 9 * HOUR), Some(Duration::from_secs(9 * HOUR)));
    mark_park(&mut world, task, T);
    for n in 1..=2 {
        let wake = plus(T, n * 9 * HOUR);
        fire_at(&mut world, wake);
        read_timer(&mut world);
        mark_park(&mut world, task, plus(wake, 60));
    }
    let wait = tasks::NewsWait { since: T, quiet_wakes: 2 };
    assert_eq!(live_row(&world, task).news_wait(), Some(wait));
    world.restart_with(jig_core_world::faults::plan_fixture(seed).0);
    assert_eq!(live_row(&world, task).news_wait(), Some(wait));
    assert_eq!(news_since(&world, task), T);
    fire_at(&mut world, plus(T, NEWS));
    assert!(held(&world, task, Hold::Waited).contains("2026-11-24T06:07Z, through 2 timer wakes with no news"));
}

#[test]
fn a_timer_run_kept_across_restart_parks_afresh() {
    use jig_domain_link::{Hello, Hosting};

    let seed = 17246;
    let mut world = plan(seed);
    let task = plain(&mut world);
    let wake = plus(T, 5 * HOUR);
    subscribe_timer(&mut world, task, 3, wake, Some(Duration::from_secs(5 * HOUR)));
    mark_park(&mut world, task, T);
    fire_at(&mut world, wake);
    read_timer(&mut world);
    let hosting = world
        .assignments
        .iter()
        .filter_map(|&(run, attempt)| match live_row(&world, run).phase {
            Phase::Active(Active::Running { attempt: current }) if current == attempt => Some(Hosting {
                run: Token::new(run),
                attempt: Token::new(attempt),
                phase: jig_domain_link::Phase::Active,
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    let attempt = world.attempt();
    world.restart_with(jig_core_world::faults::plan_fixture(seed).0);
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(CHANNEL),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(100),
                slots: 3,
                workstreams: Box::new([]),
                hosting: hosting.into_boxed_slice(),
            },
        },
    )));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Running { attempt }));
    let park = plus(wake, 60);
    mark_park(&mut world, task, park);
    assert_eq!(live_row(&world, task).news_wait(), Some(tasks::NewsWait { since: park, quiet_wakes: 0 }));
    assert_eq!(news_since(&world, task), park);
}

#[test]
fn news_since_park_holds_at_twenty_four_hours_and_keeps_its_subscriptions_and_effect() {
    let mut world = plan(17230);
    let task = plain(&mut world);
    subscribe(&mut world, task, 3, plus(T, 26 * HOUR));
    subscribe(&mut world, task, 5, plus(T, 27 * HOUR));
    world.hold_writes = true;
    world.call(1, 9710);
    let key = world.call_key(1);
    assert_eq!(key.task, task);
    assert_eq!(world.pending_writes.len(), 1, "the task has a committed effect in flight");
    let pending = world.pending_writes[0].clone();
    mark_park(&mut world, task, T);
    let subscriptions = live_row(&world, task).subscriptions.clone();
    let bound = plus(T, NEWS);
    fire_at(&mut world, before(bound));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    fire_at(&mut world, bound);
    assert_eq!(
        held(&world, task, Hold::Waited),
        "Waited 24 h for news since 2026-11-24T06:07Z: subscriptions 3 and 5, a timer at 2026-11-25T08:07Z."
    );
    assert_eq!(live_row(&world, task).subscriptions, subscriptions);
    assert!(world.pending_writes.contains(&pending), "holding the task leaves the original write pending");
    world.release_writes();
    assert!(world.store.rows.values().any(|record| matches!(record,
        root::Record::Core(core::Record::Core(core::CoreRecord::Call(row))) if row.key == key && matches!(row.part,
            core::CallPart::Effect { outcome: Some(core::effects::connector::OutboxOutcome::Made), .. }))));
    assert_eq!(live_row(&world, task).subscriptions, subscriptions);
    assert!(matches!(
        live_row(&world, task).escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(1), .. }
    ));
}

#[test]
fn release_restarts_the_news_wait_after_a_quiet_wake_hold() {
    let mut world = plan(17231);
    let task = plain(&mut world);
    let wake = plus(T, 23 * HOUR);
    subscribe(&mut world, task, 3, wake);
    subscribe(&mut world, task, 5, plus(T, 99 * HOUR));
    mark_park(&mut world, task, T);
    fire_at(&mut world, wake);
    assert!(matches!(live_row(&world, task).phase, Phase::Active(Active::Running { .. })));
    read_timer(&mut world);
    mark_park(&mut world, task, plus(wake, 1800));
    let bound = plus(T, NEWS);
    fire_at(&mut world, before(bound));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    fire_at(&mut world, bound);
    let first = held(&world, task, Hold::Waited).to_owned();
    assert!(first.contains("2026-11-24T06:07Z, through 1 timer wake with no news"));
    release(&mut world, task, 2);
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    assert_eq!(live_row(&world, task).news_wait(), None);
    assert_eq!(news_since(&world, task), bound);
    fire_at(&mut world, before(plus(bound, NEWS)));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    fire_at(&mut world, plus(bound, NEWS));
    assert_ne!(held(&world, task, Hold::Waited), first);
    assert_eq!(live_row(&world, task).revisions.hold, 2);
}

#[test]
fn the_news_of_standing_work_and_a_conversation_without_a_deadline_does_not_hold() {
    let mut world = plan(17232);
    let chat = world.task();
    world.park_for_message(0);
    let mut request = jig_core_world::fixtures::chat(&world, 1, b"keep watching".as_slice().into());
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        request.ops.get_mut(0)
    else {
        panic!("create standing work")
    };
    let member = &mut batch[0];
    member.flags.ended_by = people::EndedBy::Standing;
    member.flags.conversation = false;
    member.tracked = None;
    member.budget = people::Budget::Named;
    member.authority.spend = 20;
    ask(&mut world, 79, request);
    let standing = world.task();
    assert_ne!(standing, chat);
    let period = 13 * HOUR;
    subscribe_timer(&mut world, standing, 3, plus(T, period), Some(Duration::from_secs(period)));
    mark_park(&mut world, standing, T);
    for n in 1..=4 {
        let wake = plus(T, n * period);
        fire_at(&mut world, wake);
        assert_eq!(world.task(), standing);
        read_timer(&mut world);
        mark_park(&mut world, standing, plus(wake, 60));
        assert_eq!(news_since(&world, standing), T);
    }
    for task in [chat, standing] {
        assert_eq!(
            world.domain.core().waits(task).first.expect("news wait").bound,
            core::Bound::None(core::Unbounded::Standing)
        );
        assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
        assert_eq!(live_row(&world, task).revisions.hold, 0);
    }
}

#[test]
fn a_waiting_run_is_cancelled_then_held_as_parked_with_its_turn() {
    let mut world = plan(17233);
    let task = plain(&mut world);
    let attempt = world.attempt();
    world.turn(1, 1, None, b"committed waiting turn");
    let (now, at) = clocks(&world, T);
    world.set_clock(now, at);
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(CHANNEL),
        jig_domain_core::engine::host::In::Up(jig_domain_link::LinkUp::Activity {
            run: Token::new(task),
            attempt: Token::new(attempt),
            activity: jig_domain_link::AgentActivity::Phase(jig_domain_link::Phase::Waiting),
        }),
    )));
    fire_at(&mut world, before(plus(T, NEWS)));
    assert_eq!(world.cancellations, []);
    fire_at(&mut world, plus(T, NEWS));
    assert_eq!(world.cancellations, [(task, attempt)]);
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Running { attempt }));
    world.end(tasks::End::Failed(tasks::Class::Agent), 2); // the host's engine-cancelled acknowledgement
    assert_eq!(held(&world, task, Hold::Waited), "Waited 24 h for news since 2026-11-24T06:07Z.");
    let row = live_row(&world, task);
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(row.run_spent(), 2);
    assert!(matches!(row.phase, Phase::Held { was: tasks::Was::Active(Active::Due), .. }));
    assert!(world.store.rows.values().any(|record| matches!(record,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Activity(line))) if line.task == task && matches!(line.line,
            tasks::Line::RunEnded { end: tasks::EndKind::Parked, .. }))));
    release(&mut world, task, 2);
    let transcript = world.assignment_transcripts.last().expect("the released run resumes");
    assert_eq!(transcript.task, task);
    assert_eq!(transcript.turns[0].as_ref(), b"committed waiting turn");
}

#[test]
fn dependency_deadline_holds_at_equality_and_again_on_release_but_not_the_working_run() {
    let deadline = plus(T, 3600);
    let mut world = jig_core_world::fixtures::run_with_deadline(17234, Some(deadline));
    let parent = world.assignments[0];
    let dependency = plain(&mut world);
    let mut child = member(&world, tasks::Executor::Agent { charter: 1 }, b"waiting for a dependency");
    child.dependencies = Box::new([core::Dependency::Existing(dependency)]);
    let task = delegate(&mut world, parent, 2, child);
    fire_at(&mut world, before(deadline));
    assert_eq!(live_row(&world, task).phase, Phase::Waiting);
    fire_at(&mut world, deadline);
    let first = held(&world, task, Hold::Deadline).to_owned();
    assert!(first.contains("dependency since "));
    assert!(held(&world, task, Hold::Deadline).contains(&format!("task {dependency}")));
    assert!(matches!(live_row(&world, dependency).phase, Phase::Active(Active::Running { .. })));
    assert_eq!(live_row(&world, parent.0).phase, Phase::Active(Active::Running { attempt: parent.1 }));
    release(&mut world, task, 3);
    fire_at(&mut world, plus(deadline, 1));
    let again = held(&world, task, Hold::Deadline);
    assert!(again.contains(&format!("task {dependency}")));
    assert!(again.contains("dependency since 2026-11-24T07:07Z"));
    assert_ne!(again, first);
    assert_eq!(live_row(&world, task).revisions.hold, 2);
}

#[test]
fn a_deadline_for_an_idle_task_with_a_delegate_names_the_delegate() {
    let deadline = plus(T, 3600);
    let mut world = jig_core_world::fixtures::run_with_deadline(17235, Some(deadline));
    let (task, attempt) = world.assignments[0];
    let child = plain(&mut world);
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: CHANNEL,
        task,
        attempt,
        cumulative: 0,
        end: tasks::End::Parked,
    });
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    fire_at(&mut world, deadline);
    let words = held(&world, task, Hold::Deadline);
    assert!(words.contains("delegate since ") && words.contains(&format!("task {child}")), "{words}");
    assert!(matches!(live_row(&world, child).phase, Phase::Active(Active::Running { .. })));
}

#[test]
fn a_due_wait_for_a_host_or_an_account_without_a_reset_holds_at_two_hours() {
    use jig_domain_accounts as accounts;
    for kind in [core::WaitKind::Host, core::WaitKind::Account] {
        let mut world = plan(17236);
        let event = if kind == core::WaitKind::Host {
            root::Event::Engine(jig_domain_core::Event::Host(
                jig_domain_core::engine::host::Channel(CHANNEL),
                jig_domain_core::engine::host::In::Up(jig_domain_link::LinkUp::Draining),
            ))
        } else {
            root::Event::Engine(core::Event::Account(accounts::Event::Limited { account: 1, reset: None }))
        };
        world.send(event);
        let task = 2;
        let member = jig_test_profile::fixtures::people_member(b"due without a run", 10);
        ask(
            &mut world,
            77,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::People(Box::new([member])),
                },
            ),
        );
        let wait = world.domain.core().waits(task).first.expect("due wait");
        assert_eq!(wait.kind, kind);
        let at = plus(wait.since, RUN);
        fire_at(&mut world, before(at));
        assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Due));
        fire_at(&mut world, at);
        let words = held(&world, task, Hold::Waited);
        let (kind, object) =
            if kind == core::WaitKind::Host { ("host", "no host has room") } else { ("account", "limited") };
        assert!(words.starts_with(&format!("Waited 2 h for {kind} since ")) && words.contains(object), "{words}");
    }
}

#[test]
fn a_bound_passed_at_restart_retries_an_uncommitted_hold_but_not_a_committed_hold() {
    let seed = 17237;
    for crash_before_commit in [false, true] {
        let mut world = plan(seed);
        let task = plain(&mut world);
        subscribe(&mut world, task, 3, plus(T, 99 * HOUR));
        mark_park(&mut world, task, T);
        let (now, at) = clocks(&world, plus(T, NEWS + 1));
        world.set_clock(now, at);
        if crash_before_commit {
            world.offer(root::Event::Timer(core::Timer::WaitBounds));
            world.collect();
            assert!(!world.store.pending.is_empty());
            assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
        }
        let config = || jig_core_world::faults::plan_fixture(seed).0;
        world.restart_with(config());
        assert!(held(&world, task, Hold::Waited).contains("subscriptions 3"));
        assert_eq!(live_row(&world, task).revisions.hold, 1);
        world.restart_with(config());
        assert_eq!(live_row(&world, task).revisions.hold, 1);
    }
}

#[test]
fn a_closed_suspension_moves_the_deadline_cap_and_the_hold_together() {
    let deadline = plus(T, HOUR);
    let mut world = jig_core_world::fixtures::run_with_deadline(17238, Some(deadline));
    let task = plain(&mut world);
    let (now, wall) = clocks(&world, T);
    world.set_clock(now, wall);
    world.end(
        tasks::End::Suspended(tasks::Suspended {
            worker: 2,
            why: tasks::SuspendWhy::Stopped,
            window: Duration::from_secs(600),
        }),
        0,
    );
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Due));
    let resumed = plus(T, 600);
    fire_at(&mut world, resumed);
    assert!(matches!(live_row(&world, task).phase, Phase::Active(Active::Running { .. })));
    world.park_for_message(0);
    let moved = plus(deadline, 600);
    assert_eq!(live_row(&world, task).run().expect("hosted fixture").suspended, Duration::from_secs(600).as_nanos());
    assert_eq!(
        world.domain.core().waits(task).first.unwrap().bound,
        core::Bound::At { at: moved, then: core::AtBound::Hold }
    );
    fire_at(&mut world, before(moved));
    assert_eq!(live_row(&world, task).phase, Phase::Active(Active::Idle));
    fire_at(&mut world, moved);
    assert!(held(&world, task, Hold::Deadline).starts_with("Deadline 2026-11-24T07:17Z"));
}

#[test]
fn a_hold_at_the_tasks_deadline_keeps_its_place_in_the_resource_queue() {
    use jig_core_world::fixtures::{configure_resources, resource_member};
    let mut world = plan(17239);
    configure_resources(&mut world);
    world.send(root::Event::Connector {
        number: 1,
        event: jig_test_connector::Event::System(jig_test_connector::SystemEvent::Pool {
            path: jig_test_connector_kit::path(1, 2),
            slots: 1,
            lost: Box::new([]),
        }),
    });
    let parent = world.assignments[0];
    let holder = resource_member(&world, 2, b"hold the slot");
    let holder = delegate(&mut world, parent, 1, holder);
    let mut child = resource_member(&world, 2, b"queue for a slot");
    let deadline = plus(world.clocks().1, 1);
    child.authority.budget.deadline = Some(deadline);
    let task = delegate(&mut world, parent, 2, child);
    let before = live_row(&world, task).clone();
    assert!(before.hold_wait_since.is_some());
    assert_eq!(world.domain.core().tasks.resource_wait(&before).unwrap().1, Some(holder));
    fire_at(&mut world, deadline);
    assert!(held(&world, task, Hold::Deadline).contains("resource since "));
    let after = live_row(&world, task);
    assert_eq!(before.hold_wait_since, after.hold_wait_since);
    assert_eq!(world.domain.core().tasks.resource_wait(&before), world.domain.core().tasks.resource_wait(after));
    release(&mut world, task, 3);
    assert_eq!(live_row(&world, task).hold_wait_since, before.hold_wait_since);
    assert!(held(&world, task, Hold::Deadline).contains("resource since "));
}

const QUESTION_SPAN: u64 = 2 * HOUR;
const PERSON_SPAN: u64 = 8 * HOUR;
const QUESTION_PROJECT: u32 = jig_core_world::fixtures::PROJECT;
const QUESTION_PERSON: u64 = jig_core_world::fixtures::PARTY;
const OWNER_SUBJECT: u64 = 7;
const LAST_ROLE: u32 = 0;
const QUESTION_TEXT: &[u8] = b"Which result should I use?";
const ANSWER_TEXT: &[u8] = b"Use the first result.";
const DEFER_TEXT: &[u8] = b"waiting on the result";

struct QuestionTree {
    world: World,
    covering: (u64, u64),
    first: (u64, u64),
    asker: u64,
    question: u64,
}

fn question_tree(seed: u64, cap: Option<Wall>) -> QuestionTree {
    question_tree_with_inbox_room(seed, cap, None)
}

fn question_tree_with_inbox_room(seed: u64, cap: Option<Wall>, inbox: Option<(u32, u32)>) -> QuestionTree {
    question_tree_with(seed, cap, inbox, None)
}

fn question_tree_with(seed: u64, cap: Option<Wall>, inbox: Option<(u32, u32)>, resume: Option<bool>) -> QuestionTree {
    let (mut configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    if let Some(resume) = resume {
        configuration.core.defaults.charters[0].policy.resume = resume;
    }
    if let Some((messages, bytes)) = inbox {
        limits.engine.tasks.inbox_messages = messages;
        limits.engine.tasks.inbox_bytes = bytes;
    }
    question_tree_configured(seed, cap, (configuration, limits), None)
}

fn question_tree_configured(
    seed: u64,
    cap: Option<Wall>,
    (configuration, limits): (root::Config, root::Limits),
    holder_delegation: Option<tasks::Delegation>,
) -> QuestionTree {
    let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
    let intent = jig_test_profile::fixtures::create_chat(
        &creating,
        QUESTION_PROJECT,
        LAST_ROLE,
        b"Decide for the plan".as_slice().into(),
    );
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        unreachable!()
    };
    batch[0].flags = people::Flags::PLAIN;
    let mut world = World::new(Setup {
        seed,
        configuration: Some(configuration),
        limits,
        initial: Some(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        )),
        ..Setup::default()
    });
    let covering = world.assignments[0];
    let mut goal = member(&world, tasks::Executor::Agent { charter: 1 }, b"Decide for the change");
    goal.authority.budget.spend = 40;
    if let Some(delegation) = holder_delegation {
        goal.authority.delegation = delegation;
    }
    let first = delegate(&mut world, covering, 1, goal);
    let first = run_for(&world, first);
    let mut change = member(&world, tasks::Executor::Agent { charter: 1 }, b"Ask for a decision");
    change.authority.delegation.tasks = 0;
    change.authority.delegation.depth = 0;
    // The task's own deadline is independent of its holders' deadlines.
    change.authority.budget.deadline = cap;
    let asker = delegate(&mut world, first, 1, change);
    let run = run_for(&world, asker);
    let (now, at) = clocks(&world, T);
    world.set_clock(now, at);
    question_call(&mut world, run, first.0, tasks::MessageKind::Question, QUESTION_TEXT, 2);
    let Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) = world.answers.last() else {
        panic!("question refused: {:?}", world.answers.last())
    };
    let question = *message;
    QuestionTree { world, covering, first, asker, question }
}

fn run_for(world: &World, task: u64) -> (u64, u64) {
    world.assignments.iter().rev().find(|run| run.0 == task).copied().expect("task has a run")
}

fn question_call(
    world: &mut World,
    run: (u64, u64),
    target: u64,
    kind: tasks::MessageKind,
    words: &[u8],
    completion: u32,
) {
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion, position: 0 },
        ReplyTo::new(Token::new(19_900 + u64::from(completion))),
        ops::Op::Message { task: target, kind, words: words.into() },
        None,
    ));
}

fn question_wait(tree: &QuestionTree) -> core::Wait {
    let waits = tree.world.domain.core().waits(tree.asker);
    let mut matching = waits.own.iter().filter(|wait| match wait.object {
        core::WaitObject::Question { number, .. } => number == tree.question,
        core::WaitObject::Entry { kind: people::EntryKind::Question { message }, .. } => message == tree.question,
        _ => false,
    });
    let wait = matching.next().expect("one open question").clone();
    assert!(matching.next().is_none(), "one question must have one wait");
    wait
}

fn at_first_holder(tree: &QuestionTree) -> &tasks::HoldingState {
    live_row(&tree.world, tree.first.0)
        .question_lines
        .iter()
        .find(|line| line.message == tree.question)
        .and_then(|line| line.holding.as_ref())
        .expect("the first holder keeps the question")
}

fn at_task(tree: &QuestionTree, task: u64, since: Wall) {
    let wait = question_wait(tree);
    assert_eq!(wait.object, core::WaitObject::Question { number: tree.question, answerer: task });
    assert_eq!(wait.kind, core::WaitKind::Question);
    assert_eq!(wait.since, since);
}

fn at_party(tree: &QuestionTree, at: tasks::EscalationHolder, since: Wall, then: core::AtBound) {
    let wait = question_wait(tree);
    assert_eq!(
        wait.object,
        core::WaitObject::Entry { kind: people::EntryKind::Question { message: tree.question }, at }
    );
    assert_eq!(wait.kind, core::WaitKind::Party);
    assert_eq!(wait.deferral, None, "a party holding keeps no deferral");
    assert_eq!(wait.since, since);
    assert_eq!(wait.bound, core::Bound::At { at: plus(since, PERSON_SPAN), then });
}

fn last_role() -> tasks::EscalationHolder {
    tasks::EscalationHolder::Role { project: QUESTION_PROJECT, role: LAST_ROLE }
}

#[test]
fn one_question_wait_moves_at_two_four_and_twelve_hours() {
    let mut tree = question_tree(17240, None);
    let task_bound = plus(T, QUESTION_SPAN);
    let person_bound = plus(task_bound, QUESTION_SPAN);
    let role_bound = plus(person_bound, PERSON_SPAN);
    fire_at(&mut tree.world, before(task_bound));
    at_task(&tree, tree.first.0, T);
    fire_at(&mut tree.world, task_bound);
    at_task(&tree, tree.covering.0, task_bound);
    fire_at(&mut tree.world, person_bound);
    at_party(&tree, tasks::EscalationHolder::Person(QUESTION_PERSON), person_bound, core::AtBound::PassUp);
    fire_at(&mut tree.world, role_bound);
    at_party(&tree, last_role(), role_bound, core::AtBound::Overdue);
    fire_at(&mut tree.world, plus(role_bound, PERSON_SPAN));
    assert_eq!(tree.world.domain.core().inspection_wait_bound(tree.asker), None);
    assert!(live_row(&tree.world, tree.asker).inbox.is_empty(), "the moves sent no words to the asker");
}

#[test]
fn restart_keeps_a_question_placement_and_rearms_its_bound() {
    let seed = 17241;
    let mut tree = question_tree(seed, None);
    let placed = plus(T, QUESTION_SPAN);
    let next = plus(placed, QUESTION_SPAN);
    fire_at(&mut tree.world, placed);
    tree.world.restart_with(jig_core_world::faults::plan_fixture(seed).0);
    at_task(&tree, tree.covering.0, placed);
    assert_eq!(tree.world.domain.core().inspection_wait_bound(tree.asker), Some(clocks(&tree.world, next).0));
}

#[test]
fn a_role_holders_answer_settles_the_original_question() {
    let mut tree = question_tree(17242, None);
    let task_bound = plus(T, QUESTION_SPAN);
    let person_bound = plus(task_bound, QUESTION_SPAN);
    for at in [task_bound, person_bound, plus(person_bound, PERSON_SPAN)] {
        fire_at(&mut tree.world, at);
    }
    tree.world.send(jig_core_world::fixtures::sign_in(
        Token::new(19_901),
        0,
        &OWNER_SUBJECT.to_be_bytes(),
        b"person",
        b"Person",
    ));
    let answer = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(QUESTION_PROJECT),
        jig_domain_contract::ops::Op::Message {
            task: tree.asker,
            words: ANSWER_TEXT.into(),
            kind: jig_domain_contract::ops::MessageKind::Answer { question: tree.question },
        },
    );
    ask(&mut tree.world, 95, answer.clone());
    assert!(live_row(&tree.world, tree.asker).questions.is_empty(), "{:?}", tree.world.people_answers.last());
    ask(&mut tree.world, 96, answer);
    assert_eq!(
        tree.world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::QuestionAnswered {
            question: tree.question,
            by: people::QuestionAnswerer::Person(QUESTION_PERSON),
        })))
    );
}

#[test]
fn a_question_passes_at_the_askers_earlier_deadline() {
    let cap = plus(T, HOUR);
    let mut tree = question_tree(17243, Some(cap));
    fire_at(&mut tree.world, cap);
    // Each onward wait is also capped by that same deadline.
    let wait = question_wait(&tree);
    assert_eq!(
        wait.object,
        core::WaitObject::Entry { kind: people::EntryKind::Question { message: tree.question }, at: last_role() }
    );
    assert_eq!(wait.bound, core::Bound::At { at: cap, then: core::AtBound::Overdue });
}

#[test]
fn an_answer_before_the_bound_disarms_the_question() {
    let mut tree = question_tree(17244, None);
    fire_at(&mut tree.world, plus(T, HOUR));
    question_call(
        &mut tree.world,
        tree.first,
        tree.asker,
        tasks::MessageKind::Answer { question: tree.question },
        ANSWER_TEXT,
        2,
    );
    fire_at(&mut tree.world, plus(T, QUESTION_SPAN));
    assert_eq!(tree.world.domain.core().inspection_wait_bound(tree.asker), None);
    assert!(live_row(&tree.world, tree.asker).questions.is_empty());
}

#[test]
fn the_first_task_hears_who_answered_after_the_pass() {
    let mut tree = question_tree(17245, None);
    let pass = plus(T, QUESTION_SPAN);
    fire_at(&mut tree.world, pass);
    let answer_at = plus(pass, HOUR);
    fire_at(&mut tree.world, answer_at);
    let kind = tasks::MessageKind::Answer { question: tree.question };
    question_call(&mut tree.world, tree.covering, tree.asker, kind.clone(), ANSWER_TEXT, 2);
    fire_at(&mut tree.world, plus(answer_at, 10 * 60));
    question_call(&mut tree.world, tree.first, tree.asker, kind, ANSWER_TEXT, 2);
    let (_, _, core::CallPart::MessageRefused(problem)) = tree.world.answers.last().expect("answer reply") else {
        panic!("expected late refusal: {:?}", tree.world.answers.last());
    };
    assert_eq!(
        problem.why,
        tasks::Refusal::QuestionAnswered {
            question: tree.question,
            by: tasks::QuestionAnswerer::Task(tree.covering.0)
        }
    );
}

fn defer_call(tree: &mut QuestionTree, run: (u64, u64), until: tasks::DeferUntil, completion: u32) -> core::CallPart {
    defer_in_turn(tree, run, until, (completion, 0))
}

fn defer_in_turn(
    tree: &mut QuestionTree,
    run: (u64, u64),
    until: tasks::DeferUntil,
    (completion, position): (u32, u32),
) -> core::CallPart {
    let key = core::CallKey { task: run.0, attempt: run.1, completion, position };
    tree.world.send(tree.world.run_act(
        key,
        ReplyTo::new(Token::new(19_900 + u64::from(completion))),
        ops::Op::Defer { task: tree.asker, question: tree.question, until, words: DEFER_TEXT.into() },
        None,
    ));
    let (_, answered, part) = tree.world.answers.last().expect("defer call answered");
    assert_eq!(*answered, key);
    part.clone()
}

#[test]
fn a_refused_instant_leaves_the_deadline_capped_wait_unchanged() {
    let cap = plus(T, HOUR);
    let mut tree = question_tree(17246, Some(cap));
    let first = tree.first;
    let original = question_wait(&tree);
    assert_eq!(original.bound, core::Bound::At { at: cap, then: core::AtBound::PassUp });
    for (completion, at) in [(2, cap), (3, before(cap))] {
        let refused = defer_call(&mut tree, first, tasks::DeferUntil::At { at }, completion);
        let core::CallPart::MessageRefused(problem) = refused else { panic!("expected instant refusal: {refused:?}") };
        assert_eq!(problem.deferral_check(), Some(tasks::DeferralRefusal::AtNotAllowed));
        let row = live_row(&tree.world, first.0);
        assert!(row.question_lines[0].holding.as_ref().and_then(|state| state.deferral.as_ref()).is_none());
        assert!(row.subscriptions.is_empty());
        assert_eq!(question_wait(&tree), original);
    }
}

#[test]
fn a_linked_deferral_is_projected_in_all_question_wait_reads() {
    use core::reads;
    use jig_core_world::reads::{Parties, ask, latest};
    let mut tree = question_tree(17246, None);
    let first = tree.first;
    let covering = tree.covering;
    let asker = tree.asker;
    let run = run_for(&tree.world, asker);
    jig_core_world::stories::per_wake::park_on_wakes(&mut tree.world, run, None);
    let at = plus(T, 60);
    fire_at(&mut tree.world, at);
    question_call(&mut tree.world, first, covering.0, tasks::MessageKind::Question, QUESTION_TEXT, 2);
    let Some((_, _, core::CallPart::Sent { message, deferred: false, passed: None, subject: None })) =
        tree.world.answers.last()
    else {
        panic!("requester's question refused: {:?}", tree.world.answers.last());
    };
    let until = tasks::DeferUntil::Answer { question: *message };
    let mut expected = question_wait(&tree);
    assert_eq!(expected.deferral, None);
    assert_eq!(
        defer_call(&mut tree, first, until, 3),
        core::CallPart::Sent { message: tree.question, deferred: true, passed: None, subject: None }
    );
    expected.deferral = Some(core::WaitDeferral { until, words: DEFER_TEXT.into(), since: at });
    expected.bound = core::Bound::None(core::Unbounded::Behind(first.0));

    tree.world.send(jig_core_world::fixtures::sign_in(
        Token::new(19_901),
        0,
        &OWNER_SUBJECT.to_be_bytes(),
        b"person",
        b"Person",
    ));
    tree.world.reads = Some(Parties::new(tree.world.store.applied));

    ask(&mut tree.world, 1, reads::Read::Task { task: asker });
    let reads::Answer::Document(document) = latest(&tree.world) else {
        panic!("task document: {:?}", latest(&tree.world))
    };
    let core::documents::Document::Task(document) = &**document else { panic!("asker's task") };
    assert_eq!(document.waits.as_slice().first(), Some(&expected));
    assert_eq!(document.wait.as_ref(), Some(&expected));

    let query = core::documents::TaskQuery {
        project: Some(QUESTION_PROJECT),
        requester: Some(tasks::Party::Task(first.0)),
        ..jig_test_profile::fixtures::own_tasks()
    };
    ask(&mut tree.world, 2, reads::Read::Tasks { query, live: None, ended: None });
    let reads::Answer::Tasks(page) = latest(&tree.world) else { panic!("tasks page") };
    let line = page.live.iter().find(|line| line.chip.number == asker).expect("asker's line");
    assert_eq!(line.wait.as_ref(), Some(&expected));

    let query =
        reads::WaitQuery { project: QUESTION_PROJECT, kind: Some(core::WaitKind::Question), party: None, due: None };
    ask(&mut tree.world, 3, reads::Read::Waits { query, after: None });
    let reads::Answer::Waits(page) = latest(&tree.world) else { panic!("waits page") };
    let row = page.rows.iter().find(|row| row.wait.task == asker).expect("asker's row");
    assert_eq!(row.wait, expected);

    let at = plus(at, 60);
    fire_at(&mut tree.world, at);
    let until = tasks::DeferUntil::Task { task: first.0 };
    assert_eq!(
        defer_call(&mut tree, first, until, 4),
        core::CallPart::Sent { message: tree.question, deferred: true, passed: None, subject: None }
    );
    expected.deferral = Some(core::WaitDeferral { until, words: DEFER_TEXT.into(), since: at });
    assert_eq!(question_wait(&tree), expected);
    let [watch] = live_row(&tree.world, first.0).subscriptions.as_ref() else { panic!("one deferral watch") };
    let subscription = watch.number;
    tree.world.send(tree.world.run_act(
        core::CallKey { task: first.0, attempt: first.1, completion: 5, position: 0 },
        ReplyTo::new(Token::new(19_905)),
        ops::Op::Unsubscribe { subscription },
        None,
    ));
    assert!(matches!(tree.world.answers.last(), Some((_, _, core::CallPart::Unsubscribed))));
    expected.deferral = None;
    assert_eq!(question_wait(&tree), expected);

    question_call(
        &mut tree.world,
        first,
        asker,
        tasks::MessageKind::Answer { question: tree.question },
        ANSWER_TEXT,
        6,
    );
    let waits = tree.world.domain.core().waits(asker);
    assert!(waits.own.iter().all(|wait| !matches!(
        wait.object,
        core::WaitObject::Question { .. } | core::WaitObject::Entry { kind: people::EntryKind::Question { .. }, .. }
    )));
}

pub(super) fn question_document(world: &World, task: u64, lines: u32) -> core::documents::Task {
    let mut limits = world.env().limits.engine;
    limits.documents.lines = lines;
    core::documents::task_from_row(
        world.domain.core(),
        &limits,
        QUESTION_PERSON,
        live_row(world, task),
        world.wall_time(),
    )
    .expect("visible task document")
}

pub(super) struct ReceivedQuestions {
    pub(super) world: World,
    pub(super) holder: (u64, u64),
    asker: u64,
    question: u64,
    passed_asker: u64,
    former: u64,
    before: core::documents::Task,
}

pub(super) fn received_questions_world() -> ReceivedQuestions {
    // A second child reserves room for its result and its question, in addition to the relay.
    let mut passed = question_tree_with_inbox_room(17246, None, Some((10, 2048)));
    let holder = passed.covering;
    let former = passed.first.0;
    let run = run_for(&passed.world, passed.asker);
    jig_core_world::stories::per_wake::park_on_wakes(&mut passed.world, run, None);
    let mut child = member(&passed.world, tasks::Executor::Agent { charter: 1 }, b"Ask the holder directly");
    child.authority.delegation.tasks = 0;
    child.authority.delegation.depth = 0;
    let asker = delegate(&mut passed.world, holder, 2, child);
    let run = run_for(&passed.world, asker);
    let at = plus(T, 60);
    fire_at(&mut passed.world, at);
    question_call(&mut passed.world, holder, asker, tasks::MessageKind::Question, QUESTION_TEXT, 3);
    let Some((_, _, core::CallPart::Sent { message, deferred: false, passed: None, subject: None })) =
        passed.world.answers.last()
    else {
        panic!("holder's question to its delegate refused: {:?}", passed.world.answers.last());
    };
    let until = tasks::DeferUntil::Answer { question: *message };
    let lines = passed.world.env().limits.engine.documents.lines;
    let before = question_document(&passed.world, holder.0, lines);
    assert_eq!(before.received_count, 0);
    assert_eq!(question_document(&passed.world, former, lines).received.as_slice(), &[question_wait(&passed)]);

    question_call(&mut passed.world, run, holder.0, tasks::MessageKind::Question, QUESTION_TEXT, 1);
    let Some((_, _, core::CallPart::Sent { message, deferred: false, passed: None, subject: None })) =
        passed.world.answers.last()
    else {
        panic!("delegate's question to its requester refused: {:?}", passed.world.answers.last());
    };
    let question = *message;
    let passed_asker = passed.asker;
    let passed_question = passed.question;
    let mut direct = QuestionTree { world: passed.world, covering: holder, first: holder, asker, question };
    assert_eq!(
        defer_call(&mut direct, holder, until, 4),
        core::CallPart::Sent { message: question, deferred: true, passed: None, subject: None }
    );
    assert_eq!(
        question_wait(&direct).deferral,
        Some(core::WaitDeferral { until, words: DEFER_TEXT.into(), since: at })
    );
    fire_at(&mut direct.world, plus(T, QUESTION_SPAN));
    let offer = live_row(&direct.world, passed_asker).questions[0].offer.as_ref().expect("passed at its bound");
    assert_eq!(offer.holder, tasks::EscalationHolder::Task(holder.0));
    assert!(offer.holding.is_none(), "the new holder had not seen or deferred it");
    assert!(passed_question < question, "arrival order differs from question number order");
    ReceivedQuestions { world: direct.world, holder, asker, question, passed_asker, former, before }
}

#[test]
fn a_task_lists_only_current_received_waits_apart_from_its_own() {
    let ReceivedQuestions { mut world, holder, asker, question, passed_asker, former, before } =
        received_questions_world();
    let lines = world.env().limits.engine.documents.lines;
    let document = question_document(&world, holder.0, lines);
    let direct = question_document(&world, asker, lines);
    let passed = question_document(&world, passed_asker, lines);
    assert_eq!(document.received_count, 2);
    assert_eq!(
        document.received.as_slice(),
        &[direct.waits.get(0).unwrap().clone(), passed.waits.get(0).unwrap().clone()]
    );
    assert!(document.received.get(0).unwrap().hears.is_some(), "the asker's route is part of its wait");
    assert!(document.received.get(0).unwrap().deferral.is_some());
    assert_eq!(document.received.get(1).unwrap().deferral, None);
    assert_eq!(document.waits, before.waits);
    assert_eq!(document.wait_count, before.wait_count);
    assert_eq!(document.wait, before.wait);
    assert_eq!(document.nearest, before.nearest);
    assert_eq!(document.waits_on, before.waits_on);
    assert_eq!(question_document(&world, former, lines).received_count, 0, "the former holder lost the question");
    assert_eq!(direct.received_count, 0, "a question from a requester is no wait of its own");
    assert!(direct.received.is_empty());

    question_call(&mut world, holder, asker, tasks::MessageKind::Answer { question }, ANSWER_TEXT, 5);
    let after = question_document(&world, holder.0, lines);
    assert_eq!(after.received_count, 1);
    assert_eq!(after.received.as_slice(), &[passed.waits.get(0).unwrap().clone()]);
    world.broken();
}

#[test]
fn a_task_lists_only_the_oldest_received_waits_that_fit_its_lines() {
    let ReceivedQuestions { mut world, holder, asker, .. } = received_questions_world();
    let document = question_document(&world, holder.0, 1);
    let oldest = question_document(&world, asker, 1);
    assert_eq!(document.received_count, 2);
    assert_eq!(document.received.as_slice(), oldest.waits.as_slice());
    world.broken();
}

#[test]
fn a_deferral_passes_at_the_same_bound_and_the_new_holder_can_defer_without_a_reference() {
    let mut tree = question_tree(17247, None);
    let first = tree.first;
    let covering = tree.covering;
    let watched = tasks::DeferUntil::Task { task: first.0 };
    assert_eq!(
        defer_call(&mut tree, first, watched, 2),
        core::CallPart::Sent { message: tree.question, deferred: true, passed: None, subject: None }
    );
    let row = live_row(&tree.world, first.0);
    let old = row.question_lines[0].holding.as_ref().unwrap().deferral.clone().unwrap();
    let old_number = old.condition.unwrap();
    assert_eq!(
        row.subscriptions.as_ref(),
        &[tasks::Subscription {
            number: old_number,
            kind: tasks::SubscriptionKind::Task { target: first.0, held: false, result: true },
        }]
    );

    let bound = plus(T, QUESTION_SPAN);
    fire_at(&mut tree.world, before(bound));
    at_task(&tree, first.0, T);
    fire_at(&mut tree.world, bound);
    at_task(&tree, covering.0, bound);
    assert_eq!(question_wait(&tree).deferral, None, "pass-up context is not the holding");
    assert!(live_row(&tree.world, first.0).subscriptions.is_empty());
    let offer = || live_row(&tree.world, tree.asker).questions[0].offer.as_ref().unwrap();
    assert_eq!(offer().context, Some(tasks::Deferral { condition: None, met: None, ..old }));
    assert_eq!(offer().holding, None);

    let key = core::CallKey { task: covering.0, attempt: covering.1, completion: 2, position: 0 };
    assert!(
        tree.world.domain.core().authorize_tool(key, core::ToolKind::Message { target: tree.asker }).is_some(),
        "the holder cannot send ordinary words to the asker"
    );
    let until = tasks::DeferUntil::Task { task: covering.0 };
    assert_eq!(
        defer_call(&mut tree, covering, until, 2),
        core::CallPart::Sent { message: tree.question, deferred: true, passed: None, subject: None }
    );
    let [watch] = &*live_row(&tree.world, covering.0).subscriptions else { panic!("one fresh watch") };
    assert!(watch.number > old_number);
    let held = live_row(&tree.world, tree.asker).questions[0].offer.as_ref().unwrap().holding.as_ref().unwrap();
    assert_eq!(held.deferral.as_ref().unwrap().condition, Some(watch.number));
    assert_eq!(held.deferral.as_ref().unwrap().since, bound);
    assert_eq!(
        question_wait(&tree).deferral,
        Some(core::WaitDeferral { until, words: DEFER_TEXT.into(), since: bound })
    );
    let person_bound = plus(bound, QUESTION_SPAN);
    fire_at(&mut tree.world, person_bound);
    at_party(&tree, tasks::EscalationHolder::Person(QUESTION_PERSON), person_bound, core::AtBound::PassUp);
}

fn defer_in_reading_turn(tree: &mut QuestionTree, until: tasks::DeferUntil, call: (u32, u32)) {
    assert_eq!(
        defer_in_turn(tree, tree.first, until, call),
        core::CallPart::Sent { message: tree.question, deferred: true, passed: None, subject: None }
    );
}

fn self_watch(tree: &mut QuestionTree) {
    defer_in_reading_turn(tree, tasks::DeferUntil::Task { task: tree.first.0 }, (1, 1));
}

fn await_covering_answer(tree: &mut QuestionTree) -> u64 {
    question_call(
        &mut tree.world,
        tree.first,
        tree.covering.0,
        tasks::MessageKind::Question,
        b"Confirm the direction?",
        2,
    );
    let Some((_, _, core::CallPart::Sent { message, .. })) = tree.world.answers.last() else {
        panic!("condition question asked")
    };
    let question = *message;
    defer_in_reading_turn(tree, tasks::DeferUntil::Answer { question }, (2, 1));
    question
}

fn answer_condition(tree: &mut QuestionTree, question: u64, at: Wall) {
    let (now, wall) = clocks(&tree.world, at);
    tree.world.set_clock(now, wall);
    question_call(
        &mut tree.world,
        tree.covering,
        tree.first.0,
        tasks::MessageKind::Answer { question },
        b"Confirmed",
        2,
    );
}

fn turn_and_read(tree: &mut QuestionTree, fence: u64, refused: Box<[u64]>) {
    read_entries(&mut tree.world, tree.first, fence, refused);
}

fn read_entries(world: &mut World, (task, attempt): (u64, u64), fence: u64, refused: Box<[u64]>) {
    world.send(root::Event::Turn {
        channel: CHANNEL,
        task,
        attempt,
        turn: 1,
        cumulative: 0,
        read: Some(fence),
        transcript: b"read the inbox".as_slice().into(),
        opens_window: true,
        refused,
    });
}

fn park_holder(tree: &mut QuestionTree, read: Option<u64>) {
    jig_core_world::stories::per_wake::park_on_wakes(&mut tree.world, tree.first, read);
    assert_eq!(live_row(&tree.world, tree.first.0).phase, Phase::Active(Active::Idle));
    assert_eq!(live_row(&tree.world, tree.first.0).tries(), tasks::Tries::NONE);
}

#[test]
fn deferring_in_the_reading_turn_records_seen_and_parks_idle() {
    let mut tree = question_tree(17248, None);
    self_watch(&mut tree);
    let question = tree.question;
    turn_and_read(&mut tree, question, Box::new([]));
    let row = live_row(&tree.world, tree.first.0);
    assert!(row.inbox.is_empty());
    let holding = row.question_lines[0].holding.as_ref().expect("deferred question keeps a holding");
    assert!(holding.heard.is_some() && holding.deferral.is_some());
    park_holder(&mut tree, Some(question));
}

// An agent delegate's end meets the deferral without linking the held question
// to the work above it. Its original offer clock still runs.
fn defer_until_agent_ends(seed: u64) -> (QuestionTree, u64) {
    let configured = jig_core_world::faults::plan_fixture(seed);
    let executor = tasks::Executor::Agent { charter: 1 };
    let leaf = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let delegation = tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]), tasks: 2, depth: 1 };
    let mut tree = question_tree_configured(seed, None, configured, Some(delegation));
    let asker = run_for(&tree.world, tree.asker);
    jig_core_world::stories::per_wake::park_on_wakes(&mut tree.world, asker, None);
    let mut work = member(&tree.world, executor, b"Check the result");
    work.authority.delegation = leaf;
    work.authority.budget.spend = 5;
    let watched = delegate(&mut tree.world, tree.first, 2, work);
    defer_in_reading_turn(&mut tree, tasks::DeferUntil::Task { task: watched }, (3, 0));
    let question = tree.question;
    turn_and_read(&mut tree, question, Box::new([]));
    park_holder(&mut tree, Some(question));
    (tree, watched)
}

fn end_watched_agent(tree: &mut QuestionTree, watched: u64, at: Wall) {
    let (now, wall) = clocks(&tree.world, at);
    tree.world.set_clock(now, wall);
    let (task, attempt) = run_for(&tree.world, watched);
    tree.world.send(root::Event::Answer {
        channel: CHANNEL,
        task,
        attempt,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: ANSWER_TEXT.into() },
            cancel_delegates: false,
        },
        read: None,
        refused: Box::new([]),
    });
}

#[test]
fn the_deferral_meets_just_before_the_question_bound() {
    let (mut tree, watched) = defer_until_agent_ends(17263);
    let bound = plus(T, QUESTION_SPAN);
    end_watched_agent(&mut tree, watched, before(bound));
    at_task(&tree, tree.first.0, T);
    let met = at_first_holder(&tree).deferral.as_ref().and_then(|deferral| deferral.met).expect("met before the bound");
    assert!(tree.world.assignment().messages.iter().any(|entry| {
        entry.number == met && entry.kind == tasks::MessageKind::DeferralMet { question: tree.question }
    }));
    assert_eq!(question_wait(&tree).bound, core::Bound::At { at: bound, then: core::AtBound::PassUp });
}

#[test]
fn the_question_bound_wins_over_a_meeting_at_equality() {
    let (mut tree, watched) = defer_until_agent_ends(17249);
    let bound = plus(T, QUESTION_SPAN);
    let question = tree.question;
    let first = tree.first.0;
    let old = at_first_holder(&tree).deferral.clone().expect("before its bound");
    // Settle the condition as the first input at equality, before WaitBounds fires.
    end_watched_agent(&mut tree, watched, bound);
    at_task(&tree, tree.covering.0, bound);
    let offer =
        live_row(&tree.world, tree.asker).questions[0].offer.as_ref().expect("the bound passed up the question");
    assert_eq!(offer.context, Some(tasks::Deferral { condition: None, met: None, ..old }));
    assert_eq!(offer.holding, None);
    let former = live_row(&tree.world, first);
    assert!(former.subscriptions.is_empty());
    assert!(!tree.world.inbound.iter().any(|entry| entry.kind == tasks::MessageKind::DeferralMet { question }));
}

#[test]
fn the_question_bound_wins_over_a_due_reminder() {
    const PACE_SECONDS: u64 = 30 * 60; // holdings.md, 6
    const WATCH: u64 = 19_902;
    let paced_at = plus(T, PACE_SECONDS);
    for (seed, bound) in [(17252, paced_at), (17253, before(paced_at))] {
        let mut tree = question_tree_with(seed, Some(bound), None, Some(false));
        task_event(
            &mut tree.world,
            tasks::Event::Subscribe {
                reply_to: ReplyTo::new(Token::new(WATCH)),
                task: tree.first.0,
                subscription: tasks::Subscription {
                    number: WATCH,
                    kind: tasks::SubscriptionKind::Task { target: tree.covering.0, held: false, result: true },
                },
                reads_project: false,
            },
        );
        let question = tree.question;
        turn_and_read(&mut tree, question, Box::new([]));
        park_holder(&mut tree, Some(question));
        // Take the tasks alarm first, including when WaitBounds is already overdue.
        let (now, wall) = clocks(&tree.world, paced_at);
        tree.world.set_clock(now, wall);
        tree.world.send(root::Event::Timer(core::Timer::Tasks));
        // The cap applies to every onward placement, all the way to the last role.
        let credit = &live_row(&tree.world, tree.asker).questions[0];
        assert_eq!(credit.offer.as_ref().map(|offer| offer.holder), Some(last_role()));
        assert_eq!(live_row(&tree.world, tree.first.0).phase, Phase::Active(Active::Idle));
        assert_eq!(run_for(&tree.world, tree.first.0), tree.first, "no run for the former holder");
    }
}

#[test]
fn a_live_runs_untaken_met_entry_starts_its_next_run() {
    use jig_core_world::stories::per_wake;
    let mut tree = question_tree(17250, None);
    let original = question_wait(&tree);
    let at = plus(T, HOUR);
    let condition = await_covering_answer(&mut tree);
    let question = tree.question;
    turn_and_read(&mut tree, question, Box::new([]));
    assert_eq!(question_wait(&tree).bound, core::Bound::None(core::Unbounded::Behind(tree.first.0)));
    answer_condition(&mut tree, condition, at);
    let recounted =
        core::Wait { bound: core::Bound::At { at: plus(at, QUESTION_SPAN), then: core::AtBound::PassUp }, ..original };
    let holding = at_first_holder(&tree);
    assert_eq!(holding.escalated, None);
    assert_eq!(holding.recount, Some(at), "answering above recounts before the fence");
    let met = tree
        .world
        .inbound
        .iter()
        .find(|word| word.kind == tasks::MessageKind::DeferralMet { question })
        .expect("the live run receives the met entry")
        .clone();
    assert_eq!(
        question_wait(&tree).deferral,
        Some(core::WaitDeferral {
            until: tasks::DeferUntil::Answer { question: condition },
            words: DEFER_TEXT.into(),
            since: T
        }),
        "a met deferral is still held until its entry is taken"
    );
    per_wake::park_on_wakes(&mut tree.world, tree.first, Some(question));
    let next = tree.world.assignment();
    assert_eq!(next.task, tree.first.0);
    assert!(next.attempt > tree.first.1);
    assert!(next.messages.contains(&met));
    let next_run = (next.task, next.attempt);
    fire_at(&mut tree.world, plus(at, 1));
    read_entries(&mut tree.world, next_run, met.number, Box::new([]));
    assert_eq!(question_wait(&tree), recounted, "taking the met entry clears the deferral without moving the recount");
}

#[test]
fn an_escalation_holder_wakes_for_words_not_its_deferred_question() {
    use jig_core_world::stories::per_wake;
    let mut tree = question_tree(17251, None);
    let first = tree.first;
    let held = tree.asker;
    let (_, attempt) = run_for(&tree.world, held);
    tree.world.send(root::Event::Answer {
        channel: CHANNEL,
        task: held,
        attempt,
        cumulative: 0,
        end: tasks::End::Exceeded(tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 }),
        read: None,
        refused: Box::new([]),
    });
    let entry = tree
        .world
        .inbound
        .iter()
        .find(|word| matches!(word.kind, tasks::MessageKind::Escalation { task, .. } if task == held))
        .expect("holder received its escalation")
        .number;
    self_watch(&mut tree);
    let question = tree.question;
    turn_and_read(&mut tree, entry, Box::new([question]));
    per_wake::park_on_wakes(&mut tree.world, first, Some(entry));
    // The owed escalation gets its own reminder at the park. Take only that
    // entry so the deferred question stays unread for the unrelated wake.
    let reminder_run = tree.world.assignment();
    let next = (reminder_run.task, reminder_run.attempt);
    assert_eq!(next.0, first.0);
    assert!(next.1 > first.1);
    let reminder = reminder_run
        .messages
        .iter()
        .find(|word| word.from == tasks::Party::Task(held) && word.kind == tasks::MessageKind::HoldingReminder)
        .expect("the escalation wakes for its reminder")
        .number;
    read_entries(&mut tree.world, next, reminder, Box::new([question]));
    per_wake::park_on_wakes(&mut tree.world, next, Some(reminder));
    let row = live_row(&tree.world, first.0);
    assert_eq!(row.phase, Phase::Active(Active::Idle));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(
        live_row(&tree.world, first.0).inbox.iter().any(|word| word.number == question),
        "the refused delivery still waits"
    );
    question_call(&mut tree.world, tree.covering, first.0, tasks::MessageKind::Words, b"unrelated words", 2);
    let row = live_row(&tree.world, first.0);
    assert!(row.attempt > next.1);
    assert!(row.run().expect("hosted fixture").reasons.contains(tasks::Reasons::WORDS));
    assert!(!row.run().expect("hosted fixture").reasons.contains(tasks::Reasons::QUESTION));
    let attempt = row.attempt;
    per_wake::park_on_wakes(&mut tree.world, (first.0, attempt), None);
}
