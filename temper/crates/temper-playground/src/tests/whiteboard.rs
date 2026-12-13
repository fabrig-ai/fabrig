//! Whiteboard's worker composition and its capacity for the laid arrival and tours.
use crate::{documents, programs::Process, stories::WHITEBOARD, story};
use serde_json::Value;
use skein_fake_forge_domain::api;
use skein_fake_forge_http::git;
use skein_lib::{Time, Wall};
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain_forge::playground_story::{Requester, Story};

const SEED: u64 = 7;
// The 56 authored files in the Whiteboard screenplay's root tree.
const WHITEBOARD_FILES: usize = 56;

#[test]
fn only_whiteboard_has_room_for_its_arrival_rate() {
    use crate::stories::A;
    assert_eq!(WHITEBOARD.configuration().temper_value("forge.client.rate"), 800);
    assert_eq!(A.configuration().temper_value("forge.client.rate"), 100);
    assert_eq!(documents::Configuration::stock(Value::Null).temper_value("forge.client.rate"), 100);
}

#[test]
fn whiteboards_agent_waits_longer_than_every_scripted_reply() {
    let screenplay = temper_fake::whiteboard::load().expect("checked screenplay");
    let scripts: Value = serde_json::from_slice(screenplay.scripts()).expect("expanded scripts");
    let longest = ["asked", "cued"]
        .into_iter()
        .flat_map(|group| scripts[group].as_array().expect("scripts"))
        .map(|script| {
            let reply = &script["pace"]["reply_ms"];
            reply.as_u64().or_else(|| reply["max"].as_u64()).expect("script reply pace")
        })
        .max()
        .expect("some scripts");
    let agent = WHITEBOARD.configuration().agent.expect("Whiteboard hosted agent").configuration();
    let head = agent.domain.limits[0].head;
    assert!(head > skein_lib::Duration::from_millis(longest), "{head:?} must leave margin past {longest} ms");
}

#[test]
fn whiteboard_worker_starts_at_its_default_forge() {
    let input = skein_ui_web::bridge::Start { story: b"whiteboard".as_slice().into(), seed: SEED, start: Wall::EPOCH };
    let mut slices = story::start_slices(&input, Time::ZERO).expect("the worker resolves Whiteboard");
    check_world(slices.world_mut(), documents::FORGE);
}

#[test]
fn whiteboard_world_starts_at_the_callers_forge() {
    let address = "127.0.0.1:10002".parse().expect("test forge address");
    let start = WHITEBOARD.start_at(SEED, Wall::EPOCH, address);
    let mut world = story::world(start);
    check_world(&mut world, address);
}

fn check_world(
    world: &mut skein_sim_world::World<Process<()>, crate::machine::Machine>,
    address: core::net::SocketAddr,
) {
    let expected = temper_fake::whiteboard::load().expect("checked screenplay");
    let parameters = story::parameters(world);
    assert_eq!(parameters.deployment.forge, address);
    assert_eq!(parameters.route.expect("hosted Git uses the live peer").documents.inner, 256);
    check_seed(&parameters.forge, expected.story());
    for _ in 0..10_000 {
        story::step(world);
        let [Process::Service(service), _, Process::Forge(peer), ..] = world.processes() else {
            panic!("the service and forge are in their compositions' places");
        };
        if let Some(engine) = service.service.engine_domain()
            && let Some(bound) = peer.address()
        {
            assert_eq!(bound, address);
            let config = engine.playground_config().expect("the live engine is configured for Whiteboard");
            assert_eq!(config.provider, 1);
            assert_eq!(config.story, *expected.story());
            assert_eq!(config.story.project.as_ref(), b"whiteboard");
            assert_eq!(
                config.story.tours.iter().map(|tour| tour.name.as_ref()).collect::<Vec<_>>(),
                [b"pair".as_slice(), b"milestone"]
            );
            return;
        }
    }
    panic!("the service and fake forge must start");
}

#[test]
fn whiteboard_has_room_for_its_arrival_and_both_tours() {
    let screenplay = temper_fake::whiteboard::load().expect("checked screenplay");
    let script: Value = serde_json::from_slice(screenplay.scripts()).expect("expanded scripts");
    let start = WHITEBOARD.start(SEED, Wall::EPOCH);
    let deployment = &start.deployment;
    let caps = &deployment.jig.core;
    let own = &deployment.limits;
    let shared = start.fakes.forge.forge.borrow();
    let fake = &shared.config.limits;
    let repo = b"playground/whiteboard";
    let api::Answer::Tree(seed) = shared.domain.inspect(&shared.config, repo, &api::Read::Tree { commit: 1 }).unwrap()
    else {
        panic!("seed tree")
    };
    let workload = workload(&script, &seed);
    assert_eq!(workload.batches, [5, 4], "offline and comments plans");
    assert_eq!(workload.fan_in, 2);
    let tours = screenplay.story().tours.len();
    let seed = screenplay.arrival();
    let chats = seed.chats.len() + tours;
    let goals = workload.batches.iter().sum::<usize>();
    // Count the pieces started by the person and the chats, then
    // both milestones' goals, including the ones the tour starts. Each goal
    // has an inner patch; milestones have none. Keep a landing, implementer
    // and review per patch, three rows for each repair, and eight for handoff.
    let work = seed.pieces.iter().filter(|piece| !matches!(piece.requester, Requester::Piece(_))).count();
    let pieces = work + goals + tours;
    let patches = pieces - workload.batches.len();
    let inner_changes = goals + 2; // The two standalone goals also delegate.
    let retained = chats + pieces + inner_changes + 3 * patches + 2 * 3 + 8;
    assert!(skein_lib::usize_of(caps.tasks.tasks.min(caps.tasks.project_tasks).min(caps.tasks.tree_tasks)) > retained);
    assert!(skein_lib::usize_of(caps.tasks.project_goals) > pieces);
    assert!(skein_lib::usize_of(caps.people.inbox_tasks) > 2 * retained);
    assert!(skein_lib::usize_of(own.forge.changes_landed.min(own.forge.landings_kept)) > patches);
    assert!(skein_lib::usize_of(fake.branches) > 1 + chats + pieces + inner_changes + 2);
    assert!(skein_lib::usize_of(fake.items) > 3 + patches + pieces + 2);
    assert!(skein_lib::usize_of(fake.statuses) > 3 * patches + 2 * 3 + 1);
    assert!(skein_lib::usize_of(fake.commits) > 5 * patches + 2 * 3 + 1);

    // Requester-ended chats, status, two live goal/child
    // pairs, and the cursor and translation tails can all hold places.
    let active = chats + 1 + 2 * 2 + 2;
    assert!(deployment["workers"][0]["slots"].as_u64().unwrap() > active as u64);
    assert!(skein_lib::usize_of(own.checkout.workspaces.min(own.git_component.operations)) > active);
    assert!(own.root.brief.briefs > 2 * 2 + 1, "two goal/child pairs beside Home");
    assert!(own.root.loads.loads > 2 * 2 + 1, "concurrent preparation and visitor reads");

    let members = 1 + workload.batches.iter().max().unwrap(); // milestone plus all goals
    assert!(skein_lib::usize_of(caps.tasks.batch) > members);
    assert!(skein_lib::usize_of(caps.tasks.dependencies) > workload.fan_in + 1); // join plus branch input
    let row = size_of::<jig_domain_tasks::New>() + (8 << 10); // generated contract, spec, authority and lists
    assert!(skein_lib::usize_of(caps.tasks.batch_bytes) > members * row + workload.plan_bytes);
    assert!(skein_lib::usize_of(caps.notes.scopes) > inner_changes + 16);
    assert!(skein_lib::usize_of(caps.notes.body_bytes.min(caps.notes.description_bytes)) > workload.note_bytes);
    assert!(skein_lib::usize_of(caps.brief.brief_bytes.min(caps.run_bytes)) > 2 * workload.plan_bytes + (8 << 10));
    let agent = deployment.agent.expect("Whiteboard hosted agent");
    assert!(skein_lib::usize_of(agent.profile.declared.calls_per_response) > workload.calls);
    assert!(skein_lib::usize_of(agent.profile.declared.tool_payload) > workload.plan_bytes);
    let loads = &own.root.loads;
    let turn = agent.settings().limits.bodies.turn_body;
    assert!(
        skein_lib::usize_of(loads.bytes.min(loads.reply_bytes))
            > skein_lib::usize_of(turn) + size_of::<temper_engine_domain::Record>()
    );
    assert!(loads.read_bytes > 2 * u64::from(turn));

    // The union takes the longest authored content at each path, even if a
    // repair removes it or the tours would never show both versions together.
    let wire = story::route(deployment).expect("Git route");
    assert!(git::fits(&wire, fake), "the wire holds a complete tree even at the fake's configured maximum");
    assert!(skein_lib::usize_of(fake.files.min(wire.documents.inner)) > workload.tree.len());
    let tree = workload
        .tree
        .into_iter()
        .map(|(path, length)| api::File { path: path.into(), content: vec![b'x'; length].into_boxed_slice() })
        .collect();
    let encoded = git::client::encode(
        &git::Call::CommitTree {
            parent: Some(1),
            merging: None,
            tree,
            message: b"Whiteboard file union".as_slice().into(),
        },
        &wire,
    )
    .expect("the union fits one Git transfer");
    assert!(encoded.body.len() < 32 << 10, "the authored union stays far below the private Git body cap");
}

struct Workload {
    batches: Vec<usize>,
    fan_in: usize,
    plan_bytes: usize,
    note_bytes: usize,
    calls: usize,
    tree: BTreeMap<Vec<u8>, usize>,
}
fn workload(scripts: &Value, seed: &[api::File]) -> Workload {
    let mut work = Workload {
        batches: Vec::new(),
        fan_in: 0,
        plan_bytes: 0,
        note_bytes: 0,
        calls: 0,
        tree: seed.iter().map(|file| (file.path.to_vec(), file.content.len())).collect(),
    };
    let mut plans = BTreeSet::new();
    for script in scripts["cued"].as_array().unwrap().iter().chain(scripts["asked"].as_array().unwrap()) {
        for turn in script["turns"].as_array().unwrap() {
            let lines = turn["lines"].as_array().unwrap();
            work.calls = work.calls.max(lines.iter().filter(|line| line["call"].is_string()).count());
            for line in lines {
                let args = &line["arguments"];
                if line["call"] == "note" {
                    work.note_bytes = work.note_bytes.max(args["description"].as_str().unwrap().len());
                }
                if line["call"] != "write" {
                    continue;
                }
                let path = args["path"].as_str().unwrap();
                let content = args["content"].as_str().unwrap();
                if path == "/documents/goals.md" {
                    if !plans.insert(content) {
                        continue;
                    }
                    work.plan_bytes = work.plan_bytes.max(content.len());
                    work.batches.push(content.lines().filter(|line| line.starts_with("## ")).count());
                    // The fake validates its goals files, so each `After: ` line lists a goal's waits.
                    for after in content.lines().filter_map(|line| line.strip_prefix("After: ")) {
                        work.fan_in = work.fan_in.max(after.split(", ").count());
                    }
                } else {
                    let length = work.tree.entry(path.as_bytes().to_vec()).or_default();
                    *length = (*length).max(content.len());
                }
            }
        }
    }
    work
}

fn check_seed(transport: &temper_fake_git::Typed, config: &Story) {
    let forge = transport.forge.borrow();
    let full = b"playground/whiteboard";
    assert_eq!(config.repository(), (b"playground".as_slice(), b"whiteboard".as_slice(), b"main".as_slice()));
    let read = |read| forge.domain.inspect(&forge.config, full, &read).expect("seeded repository read");
    assert_eq!(read(api::Read::Locate), api::Answer::Located { id: 1 });
    let api::Answer::Commit(head) = read(api::Read::Branch { branch: config.landing.clone() }) else {
        panic!("main exists")
    };
    assert_eq!(head, 1, "one root commit");
    let api::Answer::Tree(files) = read(api::Read::Tree { commit: head }) else { panic!("root tree") };
    assert_eq!(files.len(), WHITEBOARD_FILES);
    let api::Answer::Items { items, more: false, .. } = read(api::Read::Items {
        state: Some(api::State::Open),
        kind: Some(api::Kind::Issue),
        labels: Box::new([]),
        author: None,
        order: api::Order::LeastUpdated,
        since: Time::ZERO,
        page: 1,
        limit: 8,
    }) else {
        panic!("one page of seeded issues")
    };
    assert_eq!(items.iter().map(|issue| issue.number).collect::<Vec<_>>(), [12, 13, 14]);
}
