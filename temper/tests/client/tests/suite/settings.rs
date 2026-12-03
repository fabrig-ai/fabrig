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
const WORKER: skein_lib::Token = skein_lib::Token::new(7);
const CHANGE_CALL: u64 = 1;

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: fixtures::WITHIN }
}
fn run(world: &mut ClientWorld, person: ClientId, steps: Vec<Step<Address>>) {
    world.person(person, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
#[test]
fn a_projects_questions_set_on_the_tab_reach_its_next_change() {
    let mut world = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        Joint::with_settings_changes(fixtures::SEED, &fixtures::domain_limits()),
    );
    fixtures::adopt_change_repository(world.front());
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
    let call = fixtures::give(
        &mut world,
        agent,
        &[
            b"chat",
            b"start",
            b"--project",
            b"1",
            b"--template",
            b"1",
            b"Make the next change",
            b"--key",
            b"next-change",
        ],
    );
    let printed = fixtures::answered(&mut world, agent, call);
    assert_eq!(printed.status, 0, "{printed:?}");
    let chat = fixtures::done_task(&printed);
    let driver = &mut world.front().engine;
    let attempt = driver.task(chat).expect("chat run").attempt;
    driver.call(
        WORKER,
        chat,
        attempt,
        CHANGE_CALL,
        engine::Call {
            completion: 1,
            position: 0,
            tool: engine::Tool::Change {
                changes: Box::new([engine::ChangeCall::words(
                    b"Follow the project's questions".as_slice().into(),
                    None,
                )]),
            },
        },
    );
    // The chat holds the worker; admission is observed with its fleet deadline armed.
    driver.pump();
    let Some(engine::CallAnswer::Delegated(changes)) = driver.answered(CHANGE_CALL) else {
        panic!("change delegated: {:?}", driver.answered(CHANGE_CALL))
    };
    let [change] = changes.as_ref() else { panic!("one change") };
    let row = driver
        .store
        .rows
        .values()
        .find_map(|record| {
            if let engine::Record::Forge { row } = record
                && let temper_engine_domain_forge::Stored::ChangeHot(row) = row.as_ref()
                && row.task == change.task
            {
                Some(row.clone())
            } else {
                None
            }
        })
        .expect("stored change");
    assert_eq!(row.questions.route, temper_engine_domain_forge_change::Route::Up);
}
