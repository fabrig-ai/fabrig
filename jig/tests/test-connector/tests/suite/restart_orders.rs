//! The scripted root's restart order, jig/docs/design/domain/connectors.md, section 14.

use jig_domain_core::test_access;
use std::collections::{BTreeMap, BTreeSet};

use jig_test_connector::{Effect, Event, Hold, HoldMode, Outcome, Request, ResourceRole, ResourceSpec};
use jig_test_connector_world::{LIMITS, World, config, kind, path};
use jig_test_system::Fault;
use skein_lib::Token;

// Ten live resources exceed the reference connector's nine-request carrier.
const LIVE_RESOURCES: u8 = 10;
const EFFECT_RESOURCE: u8 = 1;
const KEYED_KIND: u16 = 1; // config() assigns keyed creation to local kind one.
const SEED: u8 = 44;
const PROJECT: u32 = 1;
const EFFECT_OWNER: u64 = 4;
const EFFECT_ENTRY: u64 = 1;
const EFFECT_PURPOSE: u64 = 10;
const EFFECT_TARGET: u64 = 7;
const FIRST_CLOSING_OWNER: u64 = 100;

fn loaded_world() -> World {
    let mut bounds = LIMITS;
    bounds.resources = u32::from(LIVE_RESOURCES);
    bounds.facts = u32::from(LIVE_RESOURCES);
    bounds.adoptions = u32::from(LIVE_RESOURCES);
    let mut configuration = config(SEED);
    let mut resources = Vec::new();
    for number in 1..=LIVE_RESOURCES {
        resources.push(ResourceSpec {
            credential: None,
            path: path(SEED, number),
            hold: Hold::Exclusive { mode: HoldMode::Wait },
            writable: true,
        });
    }
    configuration.resources = resources.into_boxed_slice();
    let mut world = World::with_config(SEED, configuration, bounds);
    for number in 1..=LIVE_RESOURCES {
        world.event(Event::Adopt { project: PROJECT, resource: path(SEED, number), role: ResourceRole::Owned });
    }
    let token = Token::new(EFFECT_ENTRY);
    world.event(Event::Describe {
        token,
        effect: Effect {
            kind: kind(SEED, KEYED_KIND),
            resources: Box::from([path(SEED, EFFECT_RESOURCE)]),
            purpose: EFFECT_PURPOSE,
            condition: None,
            target: EFFECT_TARGET,
            state: EFFECT_TARGET,
        },
    });
    world.event(Event::Keep {
        token,
        entry: EFFECT_ENTRY,
        task: EFFECT_OWNER,
        key: world.key(EFFECT_OWNER, EFFECT_PURPOSE),
    });
    for request in world.event(Event::Make { entry: EFFECT_ENTRY }) {
        if let Request::System(call) = request {
            // The fake makes the effect, but the connector loses its answer before restart.
            world.system.answer(call, Fault::None);
        }
    }
    world.seen.clear();
    world
}

fn assert_results(world: &World) {
    let mut refreshes = BTreeMap::new();
    let mut closed = BTreeSet::new();
    let mut outcomes = Vec::new();
    let mut restarted = 0;
    let mut read_afresh = 0;
    for request in world.trace() {
        if let Request::System(jig_test_connector::SystemRequest::ReadFact { resource, .. }) = request {
            *refreshes.entry(resource.clone()).or_insert(0) += 1;
        }
        if let Request::Closed { task } = request {
            assert!(closed.insert(*task), "one close per task");
        }
        if let Request::Outcome { entry, outcome } = request {
            outcomes.push((*entry, *outcome));
        }
        if *request == Request::ReadAfreshDone {
            read_afresh += 1;
        }
        if *request == Request::RestartDone {
            restarted += 1;
        }
    }
    assert_eq!(refreshes.len(), usize::from(LIVE_RESOURCES));
    for number in 1..=LIVE_RESOURCES {
        assert_eq!(refreshes.get(&path(SEED, number)), Some(&1));
        assert!(closed.remove(&(FIRST_CLOSING_OWNER + u64::from(number))));
    }
    assert_eq!(closed, BTreeSet::from([EFFECT_OWNER]));
    assert_eq!(outcomes, [(EFFECT_ENTRY, Outcome::Made { state: EFFECT_TARGET, found: true })]);
    assert_eq!(restarted, 1);
    assert_eq!(read_afresh, 1);
}

/// Ten fresh reads and a lookup stay outstanding beyond the request carrier.
/// Each half reports once its last answer arrives, after the engine has opened.
#[test]
fn each_catch_up_half_reports_only_after_ending_with_the_engine_open() {
    let mut engine = jig_core_kit::fixtures::opened_before_catch_up(714);
    let core = test_access::core_mut(&mut engine);
    let mut world = loaded_world();
    assert!(core.ready() && !core.caught_up(1));
    let calls = world.begin_catch_up();
    world.event(Event::Close { task: EFFECT_OWNER });
    let mut held = None;
    let mut looked = None;
    for request in calls {
        if let Request::System(call) = request {
            let reply = world.system.answer(call, Fault::None);
            match &reply {
                jig_test_connector::SystemEvent::Fact { resource, .. } if *resource == path(SEED, EFFECT_RESOURCE) => {
                    held = Some(reply);
                }
                jig_test_connector::SystemEvent::Looked { .. } => looked = Some(reply),
                _ => {
                    world.system_event(reply);
                }
            }
        }
        assert!(!world.trace().contains(&Request::ReadAfreshDone));
        assert!(!world.trace().contains(&Request::RestartDone));
        assert!(!world.trace().contains(&Request::Closed { task: EFFECT_OWNER }));
    }
    for number in 1..=LIVE_RESOURCES {
        let task = FIRST_CLOSING_OWNER + u64::from(number);
        world.event(Event::Names { task, project: PROJECT, resources: Box::from([path(SEED, number)]) });
        world.event(Event::Close { task });
        world.event(Event::Unnamed { task });
        assert!(!world.trace().contains(&Request::RestartDone));
        assert!(!world.trace().contains(&Request::ReadAfreshDone));
    }
    let fact = held.expect("the effect resource's fact is held");
    world.system_event(fact.clone());
    assert!(core.ready(), "the engine is open before either report");
    assert!(world.trace().contains(&Request::ReadAfreshDone));
    core.catch_up_done(1, jig_domain_core::effects::connector::RestartStage::ReadAfresh);
    assert!(!core.caught_up(1));
    world.system_event(fact);
    assert!(!world.trace().contains(&Request::RestartDone));
    assert!(!world.trace().contains(&Request::Closed { task: EFFECT_OWNER }));
    let reply = looked.expect("the restored effect's lookup is held");
    world.event(Event::System(reply.clone()));
    world.event(Event::System(reply));
    world.fire();
    assert_results(&world);
    core.catch_up_done(1, jig_domain_core::effects::connector::RestartStage::Settled);
    assert!(core.ready() && core.caught_up(1));
}
