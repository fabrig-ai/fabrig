//! A new chat starts its own copy and takes the address from New chat (client/pages/README.md and client/view.md, 5).
use jig_client_kit::harness::Until;
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_world::fixtures;
type ChatWorld = jig_client_kit::harness::World<temper_client_world::app::Temper, temper_client_world::front::Joint>;

fn printed(world: &ChatWorld, person: jig_client_kit::harness::ClientId) -> String {
    let limits = fixtures::domain_limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    let mut print = skein_ui_text::Print::new(&bounds.tree).expect("print bounds");
    skein_ui_text::render(world.tree(person), b"temper", None, &mut print);
    String::from_utf8(print.text.as_slice().to_vec()).expect("printed UTF-8")
}

fn chat_from_new_chat(world: &mut ChatWorld, task: u64) -> jig_client_kit::harness::ClientId {
    use temper_client_domain::Address;
    let person = world.client(fixtures::PARTY, fixtures::chats_page());
    world.at_text_shell(person);
    let see = |find| Step::See { find, within: fixtures::WITHIN };
    let composer = || Find::exactly_named(Role::TextArea, b"What do you want done?");
    world.person(person, vec![see(Find::exactly_named(Role::Link, b"New chat"))]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    assert!(printed(world, person).contains("New chat"));
    world.person(person, fixtures::start_change().into_iter().chain([see(composer())]).collect());
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.root(person).person().pages().address(), &Address::NewChat);
    assert!(printed(world, person).contains("What do you want done?"));
    world.person(
        person,
        vec![
            Step::Type { find: composer(), words: b"Add CSV export".as_slice().into() },
            Step::Send { find: composer() },
            see(Find::exactly_named(Role::Heading { level: 1 }, "T1 · Add CSV export".as_bytes())),
            see(Find::exactly_named(Role::TextArea, b"Message")),
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.root(person).person().pages().address(), &Address::Chat { task });
    assert!(printed(world, person).contains("Add CSV export"));
    world.back(person);
    world.person(person, vec![see(Find::named(Role::Heading { level: 1 }, b"Talk to an agent"))]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "Back skips NewChat: {outcome:?}");
    assert_eq!(world.root(person).person().pages().address(), &fixtures::chats_page());
    world.forward(person);
    world.person(person, vec![see(Find::exactly_named(Role::TextArea, b"Message"))]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    person
}

#[test]
fn a_new_chat_starts_its_own_copy_and_replaces_the_address() {
    use temper_client_world::front::Joint;
    use temper_engine_domain_world::forge_stand::ForgeStand;
    let mut world = fixtures::world(fixtures::SEED);
    *world.front() = Joint::with_copy_chat_landing(fixtures::SEED, &fixtures::domain_limits());
    world.front().engine.forge = Some(ForgeStand::with(fixtures::REPOSITORIES));
    fixtures::adopt_change_repository(world.front());
    let task = 1;
    chat_from_new_chat(&mut world, task);
    assert!(
        world
            .front()
            .engine
            .store
            .rows
            .contains_key(&temper_engine_domain::Key::Forge(temper_engine_domain_forge::Key::Copy(task),)),
        "New chat creates its own copy"
    );
}
