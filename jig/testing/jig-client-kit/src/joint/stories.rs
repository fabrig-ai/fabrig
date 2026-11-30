//! People act on the public tree over actual core, worker and applied store doors
//! (client/domain/testing.md, sections 5–6; domain/people/README.md, section 10).
use super::{Joint, session::Session};
use crate::{Settings, Test, Until, World};
use jig_client_domain::contract as client;
use jig_domain_core::engine::host;
use jig_domain_link::{AgentActivity, LinkUp, Operation, Phase};
use jig_domain_people as people;
use jig_fake_workers::Script;
use skein_fake_person::{Find, Step};
use skein_lib::{Duration, Time, Token};
use skein_ui::Role;

use super::fixture::{bounded_world, clock, configured_world, turn, world};

mod shared {
    #[test]
    fn signing_in_and_starting_a_chat() {
        let mut world = super::world(super::turn());
        crate::stories::shared::signing_in_and_starting_a_chat(&mut world);
    }
}

fn report(world: &mut World<Test, Joint>, assignment: &jig_fake_workers::Assignment, activity: AgentActivity) {
    let now = world.now();
    world.front().session.driver.send(
        now,
        clock(now),
        jig_test_domain::Event::Engine(jig_domain_core::Event::Host(
            host::Channel(Token::new(1)),
            host::In::Up(LinkUp::Activity {
                run: Token::new(assignment.task),
                attempt: Token::new(assignment.attempt),
                activity,
            }),
        )),
    );
}

#[test]
fn signing_in_and_starting_a_chat_on_the_engine() {
    let body = turn();
    let mut world = world(body.clone());
    let client = world.client(1, crate::stories::conversation());
    let within = Duration::from_secs(1);
    world.person(
        client,
        vec![
            Step::See { find: Find::named(Role::Button, b"Sign in with Test"), within },
            Step::Press { find: Find::named(Role::Button, b"Sign in with Test") },
            Step::See { find: Find::named(Role::TextArea, b"First words"), within },
            Step::Type { find: Find::named(Role::TextArea, b"First words"), words: b"Hello".as_slice().into() },
            Step::Press { find: Find::named(Role::Button, b"Start a conversation") },
            Step::See { find: Find::text(b"Reported work starting"), within },
            Step::See { find: Find::text(b"Reported work writing"), within },
            Step::See { find: Find::text(b"abc"), within },
            Step::Pause { span: Duration::from_millis(350) },
            Step::See { find: Find::text(b"abc"), within },
        ],
    );
    world.run(Until::Time(Time::from_nanos(30_000_000)));
    let assignment = world.front().session.driver.world.peers.as_ref().expect("ordinary peers").workers[0]
        .seen
        .first()
        .expect("worker received actual assignment")
        .clone();
    report(&mut world, &assignment, AgentActivity::Phase(Phase::Starting));
    world.run(Until::Time(Time::from_nanos(80_000_000)));
    report(&mut world, &assignment, completion());
    world.run(Until::Time(Time::from_nanos(180_000_000)));
    assert!(world.tree(client).nodes().iter().any(|node| node.name.as_deref() == Some(b"Provisional".as_slice())));
    assert!(!world.front().session.driver.world.store.rows.values().any(|value| matches!(
        value,
        jig_test_domain::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(_)))
    )));
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, skein_world::domain::Verdict::Passed);
    assert!(outcome.judged.0 > 0);
    let rows = &world.front().session.driver.world.store.rows;
    assert_eq!(
        rows.values()
            .filter(|value| matches!(value,
                jig_test_domain::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(value)))
                if value.task == assignment.task && value.attempt == assignment.attempt && value.turn == 1
                    && value.transcript == body
            ))
            .count(),
        1
    );
    assert_eq!(
        rows.values()
            .filter(|value| matches!(
                value,
                jig_test_domain::Record::Core(jig_domain_core::Record::People(people::Stored::Answer { .. }))
            ))
            .count(),
        1
    );
    assert!(!world.tree(client).nodes().iter().any(|node| node.name.as_deref() == Some(b"Provisional".as_slice())));
}

#[test]
fn a_person_reads_actual_project_settings_and_returns_to_its_overview() {
    let mut world = world(turn());
    crate::stories::shared::a_person::reading_project_settings(&mut world);
    let rows = &world.front().session.driver.world.store.rows;
    assert_eq!(
        rows.values()
            .filter(|value| matches!(
                value,
                jig_test_domain::Record::Core(jig_domain_core::Record::People(people::Stored::Answer { .. }))
            ))
            .count(),
        0
    );
    assert_eq!(
        rows.values()
            .filter(|value| matches!(
                value,
                jig_test_domain::Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { .. }))
            ))
            .count(),
        1
    );
    assert!(!rows.values().any(|value| matches!(
        value,
        jig_test_domain::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(_)))
    )));
}

#[path = "people_stories.rs"]
mod person_stories;

#[path = "role_stories.rs"]
mod role_stories;

#[path = "offered_acts.rs"]
mod offered_acts;

mod fault_stories;

mod job_stories;
mod referee_stories;

fn is_party_act(event: &str, operation: &str) -> bool {
    event.starts_with("input Engine(Party(Act { act: Act { by: Party {")
        && event.split_once(", ops: List { items: [").is_some_and(|(_, ops)| ops.starts_with(operation))
}

fn party_act_key(event: &str) -> &str {
    let (_, tail) = event.split_once("key: [").expect("party act's request key");
    let (key, _) = tail.split_once(']').expect("closing bracket of the party act's key");
    key
}

fn completion() -> AgentActivity {
    AgentActivity::Long { operation: Operation::Completion, span: Duration::from_secs(1) }
}

mod a_shared;
