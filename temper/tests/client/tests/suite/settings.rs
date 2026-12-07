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
fn a_projects_questions_set_on_the_tab_reach_its_next_change() {
    let mut world = world();
    let person = world.client(fixtures::PARTY, Address::Settings { project: PROJECT });
    run(&mut world, person, vec![see(Find::named(Role::Select, b"Questions a goal can answer from its plan"))]);
    let option = world
        .tree(person)
        .nodes()
        .iter()
        .find(|node| node.role == Role::Option && node.name.as_deref() == Some(b"Asked of me too".as_slice()))
        .expect("up option")
        .id;
    world.act(person, option, skein_ui::Act::Press);
    run(&mut world, person, vec![see(Find::named(Role::Option, b"Asked of me too"))]);
    assert_eq!(
        world.root(person).person().forge().questions(PROJECT),
        Some(temper_client_domain::forge::ways::Route::Up)
    );
    let agent = fixtures::agent(&mut world);
    assert_eq!(start_change(&mut world, agent), temper_engine_domain_forge_change::Route::Up);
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
