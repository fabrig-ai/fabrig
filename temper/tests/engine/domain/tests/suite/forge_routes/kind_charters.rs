//! A change keeps the forge's charters from its start (temper/docs/design/domain/forge/change/gates.md, 3).
use super::*;
use jig_domain_core::settings as s;
use temper_engine_domain_forge::settings;

const STEPS: u32 = 200;

fn world(producer: u32) -> World {
    World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        StoryLimits { kinds: true, forge_charter: Some(producer), ..StoryLimits::default() },
    )
}

fn row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

fn revision(world: &World) -> u32 {
    world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                s::Record::Revision { history: false, revision },
            ))) => Some(revision.head.number),
            _ => None,
        })
        .max()
        .expect("settings head")
}

fn charter(number: u32, value: u32) -> (s::Item, engine::KindValue) {
    (
        s::Item {
            setting: s::Setting::Application { kind: 3, scope: 0, number },
            edit: s::Edit::Set(s::Value::Application(value.to_le_bytes().into())),
        },
        engine::KindValue {
            kind: 3,
            scope: 0,
            number,
            value: settings::SizedValue { size: 4, value: settings::Value::Charter(value) },
        },
    )
}

fn apply(world: &mut World, items: Box<[s::Item]>, kinds: Box<[engine::KindValue]>) {
    let against = revision(world);
    world.send(engine::Event::Party({
        let change = Box::new(s::Change { against, items, running: s::Running::Stays });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(300)),
                    sign_in: world.signed_in.expect("deployment owner"),
                    key: [30; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [30; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }
    }));
    world.until(Until::Ready);
    assert_eq!(revision(world), against + 1, "the settings change commits: {:?}", world.web_replies);
}

fn delegate(world: &mut World, change: u64, charter: u32) -> engine::Assignment {
    for _ in 0..STEPS {
        world.tick();
        if let Some(run) = world.assigned.iter().find(|run| {
            run.charter == charter
                && world
                    .store
                    .rows
                    .get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task))))
                    .or_else(|| {
                        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(run.task))))
                    })
                    .is_some_and(|record| {
                        matches!(record,
                    Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
                    if row.requester == tasks::Party::Task(change))
                    })
        }) {
            return run.clone();
        }
    }
    panic!(
        "change {change} has no charter {charter} delegate; phase={:?}, row={:?}, assigned={:?}",
        live_task(world, change).phase,
        row(world, change),
        world.assigned.iter().map(|run| (run.task, run.charter)).collect::<Vec<_>>()
    );
}

fn make(world: &mut World, owner: &engine::Assignment, words: &[u8], key: u64, bound: u32) -> u64 {
    let member = temper_engine_domain_world::forge_routes::scripted_change(world, owner, words, 40, bound);
    let engine::CallAnswer::Delegated(made) =
        world.scripted_call(owner, key, engine::Tool::Delegate { batch: Box::new([member]) })
    else {
        panic!("change delegated: {:?}", world.answers)
    };
    made[0].task
}

#[test]
fn a_change_reads_the_forges_charters_when_made() {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner};
    let configured = world(1);
    let bound = configured.env.limits.tasks.result_bytes;
    let mut world = change_method(configured, ChangeOwner::Untracked, false, bound);
    host_change_owner(&mut world);
    let chat = start_change_owner(&mut world, 92, b"Make the first fix", tasks::TemplateBudget::Amount(100));
    let first = make(&mut world, &chat, b"Small fix", 93, bound);
    let producer = delegate(&mut world, first, 1);
    let branch = row(&world, first).branch.clone();
    assert_eq!(row(&world, first).review_charter, 4);
    let (item, value) = charter(2, 2);
    apply(&mut world, Box::new([item]), Box::new([value]));
    assert_eq!(world.root.forge().charters().review, 2, "the selected review charter changes");
    reviews::produce(&mut world, &producer, &branch);
    let first_review = delegate(&mut world, first, 4);
    assert_eq!(first_review.charter, 4, "a live change keeps its review charter");

    let event =
        world.protocol.answer(Token::new(7), chat.task, chat.attempt, 0, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    let owner = temper_engine_domain_world::forge_routes::start_change_owner(
        &mut world,
        97,
        b"Make the next fix",
        tasks::TemplateBudget::Amount(100),
    );
    let second = make(&mut world, &owner, b"Next fix", 94, bound);
    let event =
        world.protocol.answer(Token::new(7), owner.task, owner.attempt, 0, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    let producer = delegate(&mut world, second, 1);
    let branch = row(&world, second).branch.clone();
    assert_eq!(row(&world, second).review_charter, 2);
    reviews::produce(&mut world, &producer, &branch);
    let second_review = delegate(&mut world, second, 2);
    assert_eq!(second_review.charter, 2);
    assert_eq!(row(&world, first).review_charter, 4);
    assert!(matches!(live_task(&world, first_review.task).executor(), tasks::Executor::Agent { charter: 4 }));
    world.close();
}

#[test]
fn a_change_whose_charter_is_no_longer_offered_is_held() {
    let (mut world, _, producer, branch) = change_world_in(world(2), Change::default());
    let tasks::Party::Task(change) = live_task(&world, producer.task).requester else { panic!("producer's change") };
    let mut rules = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                s::Record::Default {
                    setting: s::Setting::Rules,
                    default: s::Default { value: s::Value::Rules(rules), .. },
                },
            ))) => Some(rules.as_ref().clone()),
            _ => None,
        })
        .expect("default rules");
    rules.ceiling.delegation.kinds = rules
        .ceiling
        .delegation
        .kinds
        .iter()
        .filter(|kind| **kind != authority::Executor::Charter(2))
        .copied()
        .collect();
    let (item, value) = charter(1, 1);
    apply(
        &mut world,
        Box::new([item, s::Item { setting: s::Setting::Rules, edit: s::Edit::Set(s::Value::Rules(Box::new(rules))) }]),
        Box::new([value]),
    );
    reviews::produce(&mut world, &producer, &branch);
    let reviewer = delegate(&mut world, change, 4);
    let assigned = world.assigned.len();
    reviews::finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::default(),
            words: b"repair the unsafe edge".as_slice().into(),
        },
    );
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, change).phase else {
        panic!("unoffered producer holds its change");
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("forge's hold account") };
    assert_eq!(
        words.as_ref(),
        b"the change's producer charter 2 is no longer offered; cancel the change or make it again"
    );
    assert_eq!(world.assigned.len(), assigned, "the repair never starts");
    world.close();
}
