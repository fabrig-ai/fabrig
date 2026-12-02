//! Opened changes delegate their gates and trouble as any change (forge/change/opened.md, 5).
use super::light_rules::change_row;
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_forge_change as change;

const SOURCE: &[u8] = b"docs/x";
const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000;

fn open(world: &mut World, connector: u16, spend: u64) -> (u64, u64) {
    world.external(2, raw::Op::Git(raw::Git::Create { branch: SOURCE.into(), commit: 1 }));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", SOURCE, b"file", b"fixed", 2)
        .expect("person pushed source");
    let intent = world.chat(1, b"Opened from docs/x");
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("batch")
    };
    let member = &mut batch[0];
    member.executor = people::TaskExecutor::Procedure { connector, code: 2 };
    member.contract = people::Contract::Change { connector, kind: 1, words: world.env.limits.tasks.result_bytes };
    member.parameters = Box::new([
        people::Parameter::Resource {
            name: 1,
            connector,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        },
        people::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
        people::Parameter::Bytes { name: 10, value: b"Opened fix".as_slice().into() },
        people::Parameter::Bytes { name: 19, value: SOURCE.into() },
    ]);
    member.symbols = Box::new([]);
    member.tracked = None;
    member.flags = people::Flags {
        ended_by: people::EndedBy::Result,
        conversation: false,
        listed: true,
        retention: people::Retention::Kept,
    };
    member.budget = people::Budget::Named;
    member.authority.spend = spend;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(project),
                jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(92)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [92; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for _ in 0..STEPS {
        world.tick();
        if let Some(outcome) = world.store.rows.values().find_map(|row| match row {
            Record::Core(jig_domain_core::Record::People(people::Stored::Answer { key, outcome, .. }))
                if key.key == [92; 16] =>
            {
                Some(outcome)
            }
            _ => None,
        }) {
            let people::Outcome::Created { first, last, .. } = outcome else { panic!("opened: {outcome:?}") };
            assert_eq!(first, last);
            return (*first, head);
        }
    }
    panic!("person's batch did not answer")
}

fn probe_forge(world: &mut World) {
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Client(skein_forge_client::Event::Read {
        owner: Token::new(17),
        repository: forge_world::REPO,
        read: skein_forge::api::Read::Branch { branch: b"main".as_slice().into() },
    }))));
}

// Park taking on its ordinary retry rather than leaving a jig step in flight:
// this exercises the idle task's news alarm as well as the forge's own stall.
fn taking_retry(world: &mut World) -> u64 {
    use skein_forge::api::{Error, Op, Read};
    world.busy_reads = true;
    let (task, _) = open(world, 0, 100);
    for _ in 0..STEPS {
        world.tick();
        if world.held_reads.as_ref().is_some_and(|reads| reads.iter().any(|request| {
            matches!(request, engine::Request::Forge { op: Op::Read(Read::Branch { branch }), .. } if branch.as_ref() == SOURCE)
        })) {
            break;
        }
    }
    world.busy_reads = false;
    let mut source = None;
    for request in world.held_reads.take().expect("the source read is out") {
        if let engine::Request::Forge { call, op: Op::Read(Read::Branch { branch }), .. } = &request
            && branch.as_ref() == SOURCE
        {
            source = Some(*call);
        } else {
            world.out.push(request);
        }
    }
    world.collect();
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Client(skein_forge_client::Event::Answered {
        free: 0,
        rate: None,
        call: source.expect("taking asks for its source"),
        cost: 1,
        result: Err(Error::InvalidAnswer),
    }))));
    for _ in 0..STEPS {
        world.tick();
        if live_task(world, task).phase == tasks::Phase::Active(tasks::Active::Idle) {
            return task;
        }
    }
    panic!("taking parks on its retry");
}

#[test]
fn an_opened_change_is_not_held_during_its_forges_outage() {
    use jig_domain_core::{AtBound, Bound, Unbounded, WaitKind, WaitObject};
    use temper_client_protocol_wire::waits::{CHANGE_TAKING, THING_FORGE};

    let stall = Duration::from_secs(30);
    let news = Duration::from_secs(10);
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            turn: true,
            create_branches: true,
            forge_charter: Some(2),
            stall: Some(stall),
            news: Some(news),
            ..StoryLimits::default()
        },
    );
    let client = skein_forge_client::Limits { read_attempts: 1, ..world.env.limits.forge.client };
    world = world.with_forge_client(client);
    world.adopt();
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let task = taking_retry(&mut world);
    let forge = forge_world::REPO.forge;
    let original = world.root.forge().inspection_change_read_bound(task).expect("taking's original bound");
    world.unavailable = true;
    probe_forge(&mut world);
    for _ in 0..STEPS {
        world.tick();
        if world.root.forge().inspection_outage(forge).is_some() {
            break;
        }
    }
    let away = world.root.forge().inspection_outage(forge).expect("the probe found the forge away");
    let entered = change_row(&world, task).change.since;
    world.jump(stall.saturating_add(news));
    world.until(Until::Ready);
    assert_eq!(world.root.forge().inspection_outage(forge), Some(away));
    assert!(matches!(change_row(&world, task).change.state, change::State::Taking { .. }));
    assert_eq!(
        live_task(&world, task).phase,
        tasks::Phase::Active(tasks::Active::Idle),
        "neither the stall nor jig's news alarm may hold it"
    );
    let waits = test_access::core(world.root.test_engine()).waits(task).own;
    let [wait] = waits.as_slice() else { panic!("one wait behind the outage: {waits:?}") };
    assert_eq!(
        (wait.kind, wait.bound, wait.since),
        (WaitKind::Step, Bound::None(Unbounded::Outage), away.max(entered))
    );
    assert!(matches!(&wait.object, WaitObject::Procedure { step: CHANGE_TAKING, things }
        if things.len() == 1 && things.as_slice()[0].what == THING_FORGE && things.as_slice()[0].number == u64::from(forge)));

    world.held_reads = Some(Vec::new());
    world.hold_read_for = Some(task);
    world.unavailable = false;
    probe_forge(&mut world);
    for _ in 0..STEPS {
        world.tick();
        if world.root.forge().inspection_outage(forge).is_none() {
            break;
        }
    }
    assert_eq!(world.root.forge().inspection_outage(forge), None);
    let expected = original.as_nanos() + world.env.wall.as_nanos() - away.as_nanos();
    let due = skein_lib::Wall::from_nanos(expected);
    for _ in 0..STEPS {
        let core = test_access::core(world.root.test_engine());
        if core.waits(task).own.iter().any(|w| w.bound == Bound::At { at: due, then: AtBound::Hold }) {
            break;
        }
        world.tick();
    }
    assert!(
        test_access::core(world.root.test_engine())
            .waits(task)
            .own
            .iter()
            .any(|w| w.bound == Bound::At { at: due, then: AtBound::Hold })
    );
    world.advance_to(Time::from_nanos(expected - 1));
    assert!(!matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
    // Let the world's next tick land on the exact bound.
    let interval = world.tick_interval;
    world.tick_interval = Duration::from_nanos(1);
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    let change::State::Held { hold, .. } = change_row(&world, task).change.state else { panic!("stalled taking") };
    assert_eq!((hold.cause, hold.since), (change::Cause::Stalled, due));
    assert!(matches!(live_task(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Stalled, .. }));
    world.tick_interval = interval;
    world.hold_read_for = None;
    world.close();
}

fn delegate(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..STEPS {
        world.tick();
        if let Some(run) = world.assigned.first() {
            return run.clone();
        }
    }
    panic!("delegate missing for change {task}: {:?}", world.store.change(task))
}

fn trouble_world(red: bool) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            turn: true,
            create_branches: true,
            forge_charter: Some(2),
            dispatch_tests: red.then_some(b"file"),
            ..StoryLimits::default()
        },
    );
    world.adopt();
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    world
}

fn bounded_delegate(world: &World, task: u64, run: &engine::Assignment, head: u64) {
    let row = change_row(world, task);
    assert_eq!(row.opened_source, Some(forge_top::ChangeSource { branch: SOURCE.into(), at: None, finish: None }));
    assert_eq!(row.kept, Some(translate::commit(head)));
    assert_eq!((row.producing_charter, row.review_charter), (2, 4));
    assert_eq!(run.charter, row.producing_charter);
    let child = live_task(world, run.task);
    assert_eq!(child.executor(), tasks::Executor::Agent { charter: row.producing_charter });
    assert_eq!(child.requester, tasks::Party::Task(task));
    let parent = live_task(world, task);
    let remaining = parent.numbers.budget - parent.numbers.spent - parent.numbers.spent_below;
    assert!(child.authority.budget.spend > 0);
    assert!(child.authority.budget.spend <= remaining);
    assert!(parent.spec.parameters.iter().all(|parameter| !matches!(
        parameter,
        tasks::Parameter::Bytes { name: 11, .. } | tasks::Parameter::Number { name: 11, .. }
    )));
}

#[test]
fn an_opened_changes_prepare_conflict_delegates_a_bounded_resolution_under_the_forges_charter() {
    let mut world = trouble_world(false);
    world.manual_prepare_jobs();
    let (task, head) = open(&mut world, 0, 100);
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"base conflict", 2)
        .expect("base moved");
    let job = catch_up::next_job(&mut world, task);
    assert_eq!(job.kind, jig_domain_link::JobKind(1));
    catch_up::finish_job(
        &mut world,
        &job,
        br#"{"conflicts":[{"member":1,"with":"branch","files":["file"],"cut":false}]}"#,
    );
    let run = delegate(&mut world, task);
    bounded_delegate(&world, task, &run, head);
    let row = change_row(&world, task);
    assert_eq!(row.delegate, Some((run.task, change::Delegate::Resolve { base: translate::commit(base) })));
    assert_eq!(row.change.resolutions, 1);
    assert_eq!(
        run.workspace.repositories[0].start,
        engine::ForgeStart::Merge { branch: row.branch.clone(), base: translate::commit(base) }
    );
    assert_eq!(run.workspace.repositories[0].push.as_deref(), Some(row.branch.as_ref()));
}

#[test]
fn an_opened_changes_blamed_red_delegates_a_bounded_repair_under_the_forges_charter() {
    let mut world = trouble_world(true);
    let (task, head) = open(&mut world, 0, 100);
    for _ in 0..STEPS {
        world.prepare_tick();
        if !world.assigned.is_empty() {
            break;
        }
    }
    let run = world.assigned.first().expect("repair assigned after red proof").clone();
    bounded_delegate(&world, task, &run, head);
    let row = change_row(&world, task);
    assert!(matches!(row.delegate, Some((child, change::Delegate::Repair(_))) if child == run.task));
    assert_eq!(row.change.repairs, 1);
    assert!(world.store.rows.values().any(|record| matches!(record, Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Landing(row) if row.landing.members.iter().any(|member| member.change == task && matches!(member.left, Some(temper_engine_domain_forge_landing::Leave::Failed { .. } | temper_engine_domain_forge_landing::Leave::Blamed { .. })))))));
    assert_eq!(run.workspace.repositories[0].start, engine::ForgeStart::Branch(row.branch.clone()));
    assert_eq!(world.merges, 0);
}

#[test]
fn an_opened_changes_landing_repair_is_judged_against_the_failed_rounds_newer_base() {
    let mut world = trouble_world(true);
    let (task, head) = open(&mut world, 0, 100);
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"other", b"base moved", 2)
        .expect("main moved after the source was pushed");
    for _ in 0..STEPS {
        world.prepare_tick();
        if !world.assigned.is_empty() {
            break;
        }
    }
    let run = world.assigned.first().expect("repair assigned after candidate failed");
    let row = change_row(&world, task);
    assert_eq!(row.kept, Some(translate::commit(head)));
    let Some((child, change::Delegate::Repair(change::Repair::LandingAt { gate, candidate, .. }))) = row.delegate
    else {
        panic!("landing repair: {:?}", row.delegate)
    };
    assert_eq!(child, run.task);
    let receipt = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Receipt { receipt, .. } if receipt.candidate == candidate && !receipt.passed => {
                    Some(receipt)
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("failed candidate receipt");
    assert_eq!(receipt.base, Some(translate::commit(base)));
    assert_ne!(receipt.base, row.kept, "the landing used a newer base than the opened source");
    assert_eq!(run.workspace.repositories[0].pin, receipt.base);
    assert_eq!(run.workspace.repositories[0].start, engine::ForgeStart::Branch(row.branch.clone()));
    assert_eq!(run.workspace.repositories[0].landing, None);
    let base = String::from_utf8(engine::commit_text(&translate::commit(base)).into_vec()).expect("full hex base");
    assert_eq!(
        row.result.repairs.bytes.as_ref(),
        format!("landing gate {gate} failed, judged against {base}").as_bytes()
    );
}

#[test]
fn an_opened_change_waits_for_stocks_gate_one_review_then_lands() {
    let defaults = goal_branch::stock_defaults();
    let model = stock::box_model();
    let mut world =
        World::configured_stock_turn(&defaults, &model, &temper_engine_domain_world::forge_routes::box_limits());
    world.adopt();
    let mut bounds = protocol::bounds();
    bounds.turns = 800;
    bounds.time = Duration::from_secs(28_800);
    bounds.spend = defaults.rules.maximum_run_spend;
    bounds.message_bytes = world.env.limits.tasks.message_bytes.max(world.env.limits.tasks.result_bytes);
    bounds.inbox = world.env.limits.tasks.run_inbox;
    bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    let mut hello = protocol::hello_slots(CHANNEL, 2, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: offer, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    offer.bounds = bounds;
    world.send(hello);
    let (task, head) = open(&mut world, 1, 67_560);
    let reviewer = delegate(&mut world, task);
    assert_eq!(reviewer.charter, 4);
    let row = change_row(&world, task);
    assert_eq!((row.producing_charter, row.review_charter), (2, 4));
    assert_eq!(row.kept, Some(translate::commit(head)));
    assert_eq!(
        row.delegate,
        Some((reviewer.task, change::Delegate::Gate { number: 1, head: translate::commit(head) }))
    );
    assert!(row.change.gates.iter().any(|gate| gate.number == 1
        && gate.blocking
        && gate.kind == change::GateKind::Agent
        && gate.freshness == change::Freshness::Clean));
    assert_eq!(live_task(&world, reviewer.task).executor(), tasks::Executor::Agent { charter: row.review_charter });
    for _ in 0..10 {
        world.prepare_tick();
    }
    assert_eq!(world.merges, 0, "no landing before the review approves");
    reviews::finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict { code: 1, fields: Box::new([]), words: b"approved".as_slice().into() },
    );
    for _ in 0..STEPS {
        world.prepare_tick();
        if goal_landing::ended(&world, task).is_some() {
            break;
        }
    }
    assert!(
        matches!(change_row(&world, task).change.state, change::State::Landed { .. }),
        "{:?}",
        change_row(&world, task)
    );
    assert_eq!(world.assigned.len(), 1, "no producing task and no second review of a clean prefix");
    assert!(goal_landing::ended(&world, task).is_some(), "opened change ended");
    world.close();
}
