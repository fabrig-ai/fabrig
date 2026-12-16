//! Owner asks and deployment projections through the core world's store and peers.
use crate::settings_support::{self as support, OWNER, SEED, ask, sign_in};
use jig_core_world::world::World;
use jig_domain_core::{self as core, documents, reads};
use jig_domain_link::{Hello, PauseMode, PauseState};
use jig_domain_people as people;
use jig_test_domain as root;
use skein_lib::{Duration, ReplyTo, Token};

const CHANNEL: Token = Token::new(7);
fn linked(world: &mut World) {
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(CHANNEL),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(1),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
}
fn pause(world: &mut World, signed: u64) -> PauseState {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Read {
        reader: core::reads::Reader::Party { reply: ReplyTo::new(Token::new(SEED)), sign_in: signed },
        read: reads::Read::Deployment,
    })));
    let (_, root::Delivery::Party(core::engine::party::Out::Read { answer: reads::Answer::Document(document), .. })) =
        world.client_peer.as_mut().expect("client").delivered.pop().expect("deployment reply")
    else {
        panic!("deployment reply")
    };
    let documents::Document::Deployment(document) = *document else { panic!("deployment") };
    document.worker_settings.get(0).expect("configured worker").pause
}

#[test]
fn each_owner_pause_ask_is_carried_and_its_document_follows_the_worker() {
    let mut world = support::start(64);
    let signed = sign_in(&mut world);
    assert_eq!(pause(&mut world, signed), PauseState::Taking);
    linked(&mut world);
    for (key, mode) in [(1, PauseMode::Pause), (2, PauseMode::Drain), (3, PauseMode::Drain)] {
        assert_eq!(
            ask(
                &mut world,
                signed,
                key,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    jig_domain_contract::ops::Op::PauseWorker { worker: 1, mode }
                )
            ),
            people::Reply::Outcome(people::Outcome::WorkerPauseAsked { worker: 1 })
        );
        assert_eq!(world.worker_pauses.last(), Some(&(CHANNEL, mode)));
        assert_eq!(pause(&mut world, signed), PauseState::Paused);
    }
    assert_eq!(world.worker_pauses.len(), 3, "a repeated ask is carried again");
    for state in [PauseState::Draining, PauseState::Drained, PauseState::Paused] {
        world.send(root::Event::Engine(jig_domain_core::Event::Host(
            jig_domain_core::engine::host::Channel(CHANNEL),
            jig_domain_core::engine::host::In::Up(jig_domain_link::LinkUp::Paused { state }),
        )));
        assert_eq!(pause(&mut world, signed), state);
    }
    assert_eq!(
        ask(
            &mut world,
            signed,
            4,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::PauseWorker { worker: 1, mode: PauseMode::Resume }
            )
        ),
        people::Reply::Outcome(people::Outcome::WorkerPauseAsked { worker: 1 })
    );
    assert_eq!(world.worker_pauses.last(), Some(&(CHANNEL, PauseMode::Resume)));
    assert_eq!(pause(&mut world, signed), PauseState::Paused);
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(CHANNEL),
        jig_domain_core::engine::host::In::Up(jig_domain_link::LinkUp::Paused { state: PauseState::Taking }),
    )));
    assert_eq!(pause(&mut world, signed), PauseState::Taking);
}

#[test]
fn unlinked_workers_and_nonowners_are_refused_before_a_pause_is_carried() {
    let mut world = support::start(64);
    let signed = sign_in(&mut world);
    for (key, worker) in [(1, 0), (2, 1), (3, 2)] {
        assert_eq!(
            ask(
                &mut world,
                signed,
                key,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    jig_domain_contract::ops::Op::PauseWorker { worker, mode: PauseMode::Pause }
                )
            ),
            people::Reply::Outcome(people::Outcome::refused(people::Refusal::Unlinked { worker }))
        );
    }
    linked(&mut world);
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: people::DEPLOYMENT,
            holdings: Box::new([people::Holding { person: OWNER, role: people::Role::Member }]),
        },
    )));
    assert_eq!(
        ask(
            &mut world,
            signed,
            4,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::PauseWorker { worker: 1, mode: PauseMode::Drain }
            )
        ),
        people::Reply::Outcome(people::Outcome::refused(people::Refusal::Role { held: Some(people::Role::Member) }))
    );
    assert_eq!(world.worker_pauses.len(), 0);
}
