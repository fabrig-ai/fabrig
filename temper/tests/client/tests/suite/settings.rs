//! Settings at the client/engine meeting point (temper/docs/design/client/pages/settings.md, 2 and temper/docs/design/client/testing.md).
use jig_client_kit::harness::{ClientId, Settings, Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::Address;
use temper_client_world::{app::Temper, fixtures, front::Joint};
use temper_engine_domain as engine;

type ClientWorld = World<Temper, Joint>;
const PROJECT: u32 = 1;

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: fixtures::WITHIN }
}
fn run(world: &mut ClientWorld, person: ClientId, steps: Vec<Step<Address>>) {
    world.person(person, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
#[test]
fn how_work_runs_hands_a_rule_to_an_unsent_chat() {
    use skein_lib::List;
    use temper_client_protocol_wire::v1 as w;
    const PROMPT: &[u8] = b"Help me change the project's landing rules in .temper/landing.toml.";
    let mut world = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        Joint::with_change_landing(fixtures::SEED, &fixtures::domain_limits()),
    );
    fixtures::adopt_client_ways(world.front(), &[b"build"], &fixtures::landing_way_files());
    world.front().ways_rules = Some(w::PathRules {
        rows: List::from_boxed(Box::new([w::PathRule {
            paths: b"src/**".as_slice().into(),
            review: Box::default(),
            sign_off: b"you".as_slice().into(),
            lands: b"once you sign off".as_slice().into(),
        }])),
        note: Box::default(),
    });
    let person = world.client(fixtures::PARTY, Address::Settings { project: PROJECT });
    run(
        &mut world,
        person,
        vec![
            see(Find::named(Role::Heading { level: 2 }, b"Rules by path")),
            Step::Gone {
                find: Find::named(Role::Select, b"Questions a goal can answer from its plan"),
                within: fixtures::WITHIN,
            },
            see(Find::named(Role::Link, b"+ A rule")),
            Step::Press { find: Find::named(Role::Link, b"+ A rule") },
            see(Find::named(Role::TextArea, b"What do you want done?")),
        ],
    );
    let pages = world.root(person).person().pages();
    assert_eq!(pages.address(), &Address::NewChat);
    assert_eq!(pages.project(), Some(PROJECT));
    let chats = pages.chats().expect("NewChat opens a composer");
    assert_eq!(chats.words.as_ref(), PROMPT);
    assert!(chats.start.is_none());
    assert_eq!(world.front().settings_changes, [], "handing off words changes no settings");
    assert!(
        !world.front().engine.store.rows.keys().any(|key| matches!(
            key,
            engine::Key::Core(jig_domain_core::Key::Tasks(
                jig_domain_tasks::Key::Live(_) | jig_domain_tasks::Key::Ended(_)
            ))
        )),
        "handing off words creates no task"
    );
}
