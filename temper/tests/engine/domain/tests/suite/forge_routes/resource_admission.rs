//! Admission pressure and actionable holds through the root and fake Forgejo.
use super::*;
use skein_forge::api::Read;
use std::collections::BTreeSet;
use temper_engine_domain_forge_change as change_step;
use temper_engine_domain_world::observed_run::ObservedRun;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000; // The world's durable-round-trip allowance.
const CHAT_GAP: Duration = Duration::from_secs(11);
const SLOTS: u32 = 8; // The world prices eight worker slots.
const TASKS: u32 = 12; // Three chats, changes and producers fit the twelve-task world.

fn branch_owner_world() -> World {
    World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { goal_closer: true, ..StoryLimits::default() },
    )
}

fn adopted_method(mut world: World) -> World {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method};
    world.env.limits.tasks.project_goals = 3;
    let bound = world.env.limits.tasks.result_bytes;
    change_method(world, ChangeOwner::Branch, false, bound)
}

fn adopted_watch_method(world: World) -> World {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method};
    let bound = world.env.limits.tasks.result_bytes;
    change_method(world, ChangeOwner::Untracked, false, bound)
}

fn owner(world: &mut World, key: u8) -> ObservedRun {
    temper_engine_domain_world::forge_routes::start_change_owner(
        world,
        key,
        b"Make the fix",
        tasks::TemplateBudget::AsAllowed { cap: Some(100) },
    )
}

fn row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

pub(super) fn names(world: &World, task: u64) -> Box<[forge_top::Name]> {
    let Some(Record::Forge { row }) = world.store.rows.get(&Key::Forge(forge_top::Key::Names(task))) else {
        panic!("named resources")
    };
    let forge_top::Stored::Names { resources, .. } = row.as_ref() else { panic!("names row") };
    resources.clone()
}

fn watch_count(world: &World) -> u32 {
    let mut watches = BTreeSet::new();
    for record in world.store.rows.values() {
        if let Record::Forge { row } = record
            && let forge_top::Stored::Names { task, resources } = row.as_ref()
            && matches!(
                world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(*task)))),
                Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_))))
            )
        {
            watches.extend(resources.iter().cloned());
        }
    }
    u32::try_from(watches.len()).expect("small watch set")
}

fn finish(world: &mut World, producer: &engine::Assignment) {
    let branch = producer.workspace.repositories[0].push.clone().expect("producer branch");
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"fixed", 1)
        .expect("producer pushed");
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: head,
            context: b"build".as_slice().into(),
            state: raw::Check::Pending,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Change".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
}

fn verifying(world: &mut World, producer: &engine::Assignment) -> u64 {
    let tasks::Party::Task(task) = live_task(world, producer.task).requester else { panic!("change requester") };
    finish(world, producer);
    for _ in 0..STEPS {
        world.tick();
        if row(world, task).pull.is_some()
            && matches!(row(world, task).change.state, change_step::State::Checking { .. })
        {
            return task;
        }
    }
    panic!("change did not reach verification: {:?}; {:?}", row(world, task), live_task(world, task).phase);
}

fn start_change(world: &mut World, key: u8) -> (u64, ObservedRun) {
    let chat = owner(world, key);
    let before = world.assigned.len();
    let engine::CallAnswer::Delegated(made) =
        super::change_tool::change(world, &chat, u64::from(key), None, b"Small fix")
    else {
        panic!("change delegated")
    };
    let task = made[0].task;
    for _ in 0..STEPS {
        world.tick();
        if let Some(producer) = world
            .assigned
            .iter()
            .skip(before)
            .find(|run| live_task(world, run.task).requester == tasks::Party::Task(task))
        {
            return (task, producer.clone());
        }
    }
    panic!("producer not assigned");
}

pub(super) fn kept_branch(world: &World, branch: &[u8]) -> bool {
    world.store.rows.values().any(|record| {
        matches!(record,
        Record::Forge { row } if matches!(row.as_ref(),
            forge_top::Stored::Client(skein_forge_client::Stored::Live(live))
                if matches!(&live.watch.resource.what, skein_forge_client::What::Branch(name)
                    if name.as_ref() == branch)))
    })
}

pub(super) fn branch_reads(world: &World, branch: &[u8]) -> usize {
    world
        .forge_reads
        .as_ref()
        .expect("request log enabled")
        .iter()
        .filter(|(_, read)| matches!(read, Read::Branch { branch: name } if name.as_ref() == branch))
        .count()
}

#[test]
fn a_producing_change_watches_only_its_base_until_a_head_is_known() {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        StoryLimits {
            goal_closer: true,
            stall: Some(Duration::from_secs(1800)),
            slots: Some(SLOTS),
            ..StoryLimits::default()
        },
    );
    world.forge_reads = Some(Vec::new());
    let mut world = adopted_method(world);
    world.send(protocol::hello_slots(CHANNEL, SLOTS, Box::new([])));
    let (task, producer) = start_change(&mut world, 92);
    let branch = row(&world, task).branch.clone();
    let base = forge_top::Name {
        forge: 1,
        repository: 2,
        what: forge_top::What::Branch(Box::new([b"main".as_slice().into()])),
    };
    assert_eq!(names(&world, task).as_ref(), &[base]);
    assert!(!kept_branch(&world, &branch), "neither the change nor its producer keeps an unpushed branch");
    let before = branch_reads(&world, &branch);
    world.advance_ticks(STEPS);
    assert_eq!(branch_reads(&world, &branch), before, "no polling while the producer runs");
    assert!(kept_branch(&world, b"main"));
    assert_eq!(verifying(&mut world, &producer), task);
    assert!(kept_branch(&world, &branch));
    assert!(branch_reads(&world, &branch) > before, "the result reads the pushed branch afresh");
    let resources = names(&world, task);
    assert_eq!(resources.len(), 2);
    assert!(resources.iter().any(|name| name.what == forge_top::What::Pull(row(&world, task).pull.unwrap())));
    assert!(resources.iter().any(|name| matches!(&name.what, forge_top::What::Branch(parts)
        if parts.iter().map(AsRef::as_ref).eq(branch.split(|byte| *byte == b'/')))));
    world.close();
}

fn held_words(world: &World, task: u64) -> &[u8] {
    let tasks::Phase::Held { why: tasks::Hold::ResourceUnavailable, source: Some(source), .. } =
        &live_task(world, task).phase
    else {
        panic!("resource hold: {:?}", live_task(world, task).phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold account") };
    words
}

fn verified_world() -> (World, u64) {
    let (mut world, _, producer, _) = change_world(true, STEPS, None);
    let task = verifying(&mut world, &producer);
    (world, task)
}

fn await_hold(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(world, task).phase, tasks::Phase::Held { .. }) {
            return;
        }
    }
    panic!("change was not held");
}

fn release(world: &mut World, task: u64) {
    let revision = live_task(world, task).revisions.hold;
    let before = world.forge_calls;
    send_release(world, task, revision);
    for _ in 0..STEPS {
        world.tick();
        if !matches!(live_task(world, task).phase, tasks::Phase::Held { .. }) && world.forge_calls > before {
            return;
        }
    }
    panic!("release did not resume the change and read afresh");
}

#[test]
fn backend_read_holds_name_the_permission_failure_and_recover() {
    let (mut world, task) = verified_world();
    fake::grant(&mut world.fake, b"org/repo", 1, raw::Permission::None);
    let branch = row(&world, task).branch.clone();
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(branch),
            key: None,
        },
    })));
    await_hold(&mut world, task);
    let words = std::str::from_utf8(held_words(&world, task)).expect("hold words");
    assert!(words.contains("read branch on branch") && words.contains("org/repo"), "{words}");
    assert!(
        words.contains("forge refused permission")
            && words.contains("restore forge access or permission, then release"),
        "{words}"
    );
    fake::grant(&mut world.fake, b"org/repo", 1, raw::Permission::Admin);
    release(&mut world, task);
}

fn fill_chat_watches(world: &mut World, task: u64) {
    let mut resources = names(world, task).to_vec();
    if resources.is_empty() {
        // A coordinator without a checkout can still occupy a branch watch.
        resources.push(forge_top::Name {
            forge: 1,
            repository: 2,
            what: forge_top::What::Branch(Box::new([b"departing".as_slice().into()])),
        });
    }
    resources.push(forge_top::Name { forge: 1, repository: 2, what: forge_top::What::Issue(100) });
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Names { task, resources: resources.into() })));
    world.until(Until::Ready);
}

fn send_release(world: &mut World, task: u64, revision: u64) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task, revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(950)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [95; 16],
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
}

#[path = "resource_admission/raises.rs"]
mod raises;

pub(crate) fn limit_held_change() -> (World, u64) {
    let mut configured = branch_owner_world();
    configured.env.limits.forge.holds = 2;
    let client = skein_forge_client::Limits { resources: 2, ..configured.env.limits.forge.client };
    let mut world = adopted_watch_method(configured.with_forge_client(client));
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let chat = owner(&mut world, 92);
    fill_chat_watches(&mut world, chat.task);
    let engine::CallAnswer::Delegated(made) = super::change_tool::change(&mut world, &chat, 93, None, b"Small fix")
    else {
        panic!("change delegated")
    };
    let task = made[0].task;
    await_hold(&mut world, task);
    world.oracle_settle();
    (world, task)
}

fn kept_limit(world: &World, task: u64) -> forge_top::LimitHold {
    let Some(Record::Forge { row }) = world.store.rows.get(&Key::Forge(forge_top::Key::LimitHold(task))) else {
        panic!("durable limit hold for {task}")
    };
    let forge_top::Stored::LimitHold(row) = row.as_ref() else { panic!("limit hold row") };
    row.clone()
}

#[test]
fn restart_retries_a_kept_limit_hold_and_freed_room_resumes_its_work() {
    let mut configured = branch_owner_world();
    configured.env.limits.forge.holds = 2;
    let client = skein_forge_client::Limits { resources: 2, ..configured.env.limits.forge.client };
    let mut world = adopted_watch_method(configured.with_forge_client(client));
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let chat = owner(&mut world, 92);
    let original = names(&world, chat.task);
    fill_chat_watches(&mut world, chat.task);
    let engine::CallAnswer::Delegated(made) = super::change_tool::change(&mut world, &chat, 93, None, b"Small fix")
    else {
        panic!("change delegated")
    };
    let task = made[0].task;
    await_hold(&mut world, task);
    world.until(Until::Ready);
    let first = kept_limit(&world, task);
    assert_eq!(first.member.as_ref(), b"forge.client.resources");
    assert_eq!((first.configured, first.needed), (2, 3));
    assert_eq!(first.revision, live_task(&world, task).revisions.hold);
    for _ in 0..STEPS {
        if world.pending.is_empty() && world.events.is_empty() && world.store.pending.is_empty() {
            break;
        }
        world.tick_without_resume();
    }
    world.restart_same();
    let mut retried = false;
    for _ in 0..STEPS {
        world.tick();
        if live_task(&world, task).revisions.hold > first.revision
            && matches!(live_task(&world, task).phase, tasks::Phase::Held { .. })
        {
            retried = true;
            break;
        }
    }
    assert!(retried, "startup must release even when the work will meet the limit again");
    world.until(Until::Ready);
    let again = kept_limit(&world, task);
    assert!(again.revision > first.revision);
    assert_eq!(again.revision, live_task(&world, task).revisions.hold);
    let assigned = world.assigned.len();
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Names { task: chat.task, resources: original })));
    let mut resumed = false;
    for _ in 0..STEPS {
        world.tick();
        if world
            .assigned
            .iter()
            .skip(assigned)
            .any(|run| live_task(&world, run.task).requester == tasks::Party::Task(task))
        {
            resumed = true;
            break;
        }
    }
    assert!(resumed, "freed watches must resume the held procedure and assign its producer");
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::LimitHold(task))));
    assert!(!matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
    world.close();
}

fn stock_overlap_world() -> World {
    let stock = temper_limits_fixtures::small();
    World::configured_limits(
        true,
        true,
        false,
        STEPS,
        Gate::default(),
        None,
        StoryLimits {
            goal_closer: true,
            forge_resources_per_task: Some(stock.forge.resources_per_task),
            forge_tasks: Some(stock.forge.tasks),
            forge_resources: Some(stock.forge.client.resources),
            forge_repositories: Some(stock.forge.client.repositories),
            // Use the rest of the stock watch geometry rather than deriving
            // a landing hold table larger than the stock client can watch.
            forge_holds: Some(stock.forge.holds),
            turn: true,
            ci_contexts: Some(&[b"build"]),
            tier: Some(temper_engine_domain_world::tier_runs::Tier { silent: true, ..Default::default() }),
            tasks: Some(TASKS),
            slots: Some(SLOTS),
            spec_bytes: Some(4096),
            ..StoryLimits::default()
        },
    )
}

#[test]
fn stock_resources_fit_three_chats_changes_and_a_pending_tier() {
    use temper_engine_domain_world::tier_runs::{self, change, task, tier};
    let mut world = adopted_watch_method(stock_overlap_world());
    world.send(protocol::hello_slots(CHANNEL, SLOTS, Box::new([])));
    let mut changes = Vec::new();
    for key in 92..95 {
        world.advance_to(world.env.now.saturating_add(CHAT_GAP));

        super::tiers::sign_in(&mut world);
        let chat = owner(&mut world, key);
        // A separate requester watch occupies the same room as its own branch.
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Names {
            task: chat.task,
            resources: Box::new([forge_top::Name {
                forge: 1,
                repository: 2,
                what: forge_top::What::Branch(Box::new([format!("request-{key}").into_bytes().into_boxed_slice()])),
            }]),
        })));
        let bound = world.env.limits.tasks.result_bytes;
        let member = temper_engine_domain_world::forge_routes::scripted_change(&world, &chat, b"Small fix", 20, bound);
        let answer = world.scripted_call(&chat, u64::from(key), engine::Tool::Delegate { batch: Box::new([member]) });
        let number = tier_runs::produce_delegated(&mut world, answer, b"main", b"file", &[key]);
        assert_eq!(
            world.assigned.iter().filter(|run| task(&world, run.task).requester == tasks::Party::Task(number)).count(),
            1,
            "each scripted change assigns its producer, not a stock reviewer"
        );
        changes.push(number);
        assert!(matches!(change(&world, number).change.state, change_step::State::Landed { .. }));
        for number in &changes {
            assert!(!matches!(task(&world, *number).phase, tasks::Phase::Held { .. } | tasks::Phase::Ended(_)));
        }
        assert_eq!(tier(&world).record.sequence, 0, "the baseline must remain pending");
    }
    eprintln!("distinct task watches={}, stock={}", watch_count(&world), world.env.limits.forge.client.resources);
    assert_eq!(watch_count(&world), 9, "three chat branches, three change branches and pulls");
    assert!(tier(&world).record.run.is_some(), "the tier still watches shared main");
}

#[test]
fn resource_hold_account_survives_short_documents_and_unchanged_release() {
    let mut documents = jig_protocol_config_fixtures::small().core.documents;
    documents.text_bytes = 128;
    let mut configured = World::configured_limits(
        true,
        true,
        false,
        STEPS,
        Gate::default(),
        Some(documents),
        StoryLimits { goal_closer: true, slots: Some(SLOTS), ..StoryLimits::default() },
    );
    configured.env.limits.forge.holds = 2;
    let client = skein_forge_client::Limits { resources: 2, ..configured.env.limits.forge.client };
    let mut world = adopted_watch_method(configured.with_forge_client(client));
    world.send(protocol::hello_slots(CHANNEL, SLOTS, Box::new([])));
    let chat = owner(&mut world, 92);
    fill_chat_watches(&mut world, chat.task);
    let engine::CallAnswer::Delegated(made) = super::change_tool::change(&mut world, &chat, 93, None, b"Small fix")
    else {
        panic!("change delegated")
    };
    let task = made[0].task;
    await_hold(&mut world, task);
    let words = String::from_utf8(held_words(&world, task).to_vec()).expect("hold words");
    assert!(words.contains("forge.client.resources is 2, and this needs 3"), "{words}");
    assert!(
        words.len() > 128 && words.ends_with("This goes on by itself once room frees or the limit rises."),
        "{words}"
    );
    super::tiers::task_show::assert_hold_words(&mut world, task, &words);
    let revision = live_task(&world, task).revisions.hold;
    send_release(&mut world, task, revision);
    for _ in 0..STEPS {
        world.tick();
        if live_task(&world, task).revisions.hold > revision {
            let again = std::str::from_utf8(held_words(&world, task)).expect("hold words").to_owned();
            assert_eq!(again.split(" for branch").next(), words.split(" for branch").next());
            super::tiers::task_show::assert_hold_words(&mut world, task, &again);
            return;
        }
    }
    panic!("unchanged capacity must hold again");
}
