//! Settings at the client/engine meeting point (temper/docs/design/client/pages/settings.md, 2 and temper/docs/design/client/testing.md).
use jig_client_kit::harness::{ClientId, Settings, Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::Address;
use temper_client_world::{
    app::Temper,
    fixtures,
    front::{HostAnswer, Joint},
};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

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
pub(super) fn world() -> ClientWorld {
    let mut world = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        Joint::with_settings_changes(fixtures::SEED, &fixtures::domain_limits()),
    );
    fixtures::adopt_change_repository(world.front());
    world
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

pub(super) fn start_change(world: &mut ClientWorld, agent: ClientId) -> temper_engine_domain_forge_change::Route {
    // A person's change does not relay questions. This role starts the same way
    // with an upstream requester to which the change can relay them.
    let call = fixtures::give(
        world,
        agent,
        &[
            b"role",
            b"start",
            b"--project",
            b"1",
            b"--budget",
            b"4.00",
            b"--way",
            b"change",
            b"Triage questions",
            b"--key",
            b"triage",
        ],
    );
    let printed = fixtures::answered(world, agent, call);
    assert_eq!(printed.status, 0, "{}", String::from_utf8_lossy(&printed.stderr));
    let role = fixtures::done_task(&printed);
    let call = engine::ChangeCall::words(b"Follow the project's questions".as_slice().into(), None);
    let answer = world.front().host_tool(
        role,
        1,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]),
        },
    );
    let HostAnswer::Tool(engine::CallAnswer::Delegated(changes)) = answer else { panic!("start: {answer:?}") };
    let [change] = changes.as_ref() else { panic!("one change") };
    let change = change.task;
    let key = engine::Key::Forge(forge::Key::ChangeHot(change));
    let Some(engine::Record::Forge { row }) = world.front().engine.store.rows.get(&key) else {
        panic!("stored change")
    };
    let forge::Stored::ChangeHot(row) = row.as_ref() else { panic!("stored change state") };
    row.questions.route
}
