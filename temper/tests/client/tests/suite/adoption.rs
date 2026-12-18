use jig_client_kit::harness::{FrontFault, Until};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_world::fixtures;
#[test]
fn a_repository_adopted_from_the_navigation_link_is_held_by_the_engine() {
    let mut world = fixtures::adoption_world(fixtures::SEED);
    let person = world.client(fixtures::PARTY, fixtures::project());
    world.person(person, fixtures::adopt_and_see_outcome(b"acme", b"shop"));
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.front().applications_admitted(), 1);
    assert!(world.front().engine_adopted(1, 7), "the engine holds acme/shop, id 7, in the project, owned");
}
#[test]
fn a_reload_with_an_adoption_pending_sends_it_once() {
    let mut world = fixtures::adoption_world(fixtures::SEED);
    let person = world.client(fixtures::PARTY, fixtures::project());
    world.person(
        person,
        vec![Step::See {
            find: Find::exactly_named(Role::Link, b"How work runs for project-1"),
            within: fixtures::WITHIN,
        }],
    );
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    let mut steps = fixtures::adopt(b"acme", b"shop");
    steps.pop().expect("send is last");
    world.person(person, steps);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    world.fault(FrontFault::NoAnswer);
    world.person(
        person,
        vec![
            Step::Press { find: Find::exactly_named(Role::Button, b"Adopt acme/shop") },
            Step::Reload,
            Step::See { find: Find::named(Role::Status, b"Live"), within: fixtures::WITHIN },
            Step::Pause { span: skein_lib::Duration::from_millis(50) },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.front().applications_admitted(), 1);
    assert!(world.kept(person).is_empty(), "the retried adoption's record retired");
}

#[test]
fn ready_adopts_the_first_repository_with_nothing_typed() {
    use jig_client_kit::harness::App;
    use temper_client_domain::Address;
    use temper_client_world::{app::Temper, front::account_acts as accounts};
    let (mut front, mut root, project) = owned_project();
    assert_eq!(root.person().pages().address(), &Address::Home { project });
    assert!(front.engine_adopted(1, 42), "Ready adopts work/hello as owned");
    // The delivered repository fact can retire the local handoff there and then.
    let handoff = root.person().pages().adopting(project);
    assert_eq!(handoff.and_then(|adoption| adoption.out), None);
    assert_eq!(handoff.and_then(|adoption| adoption.ended.as_ref()), None);
    accounts::event(&mut front, &mut root, Temper::went(fixtures::chats_page()));
    let chats = super::connect_forge::view(&root);
    assert!(
        !chats.tree().nodes().iter().any(|node| node.text.iter().any(|run| run.text.as_ref() == b"No repository yet"))
    );
}

fn press_adoption(
    front: &mut temper_client_world::front::Joint,
    root: &mut temper_client_world::app::Root,
    role: Role,
    name: &[u8],
) {
    let mut view = super::connect_forge::view(root);
    let node = super::connect_forge::node(&view, role, name);
    let action = temper_client_view::act(
        &mut view,
        node,
        if role == Role::Choice { skein_ui::Act::Toggle } else { skein_ui::Act::Press },
    )
    .unwrap_or_else(|| panic!("bound {role:?} {}", String::from_utf8_lossy(name)));
    temper_client_world::front::account_acts::event(front, root, temper_client_domain::Event::Act { action }.into());
}

fn owned_project() -> (temper_client_world::front::Joint, temper_client_world::app::Root, u32) {
    use jig_client_kit::harness::App;
    use temper_client_domain::{self as d, Address};
    use temper_client_world::{app::Temper, front::account_acts as accounts};
    use temper_engine_domain_forge as forge;
    let (mut front, mut root, mut now) = super::connect_forge::owned_welcome();
    super::connect_forge::accept_owned(&mut front, &mut root, &mut now);
    for event in [
        forge::Event::Connection {
            forge: 1,
            state: forge::Connection::Connected { id: 1, login: b"temper".as_slice().into() },
        },
        forge::Event::FirstMade { forge: 1, id: 42 },
    ] {
        front.engine.send(temper_engine_domain::Event::Forge(Box::new(event)));
    }
    front.engine.settle();
    accounts::settle(&mut front, &mut root);
    accounts::event(&mut front, &mut root, Temper::went(Address::Welcome { step: d::Step::Ready }));
    press_adoption(&mut front, &mut root, Role::Button, b"Create your project");
    let project = root.person().pages().project().expect("Ready's project");
    (front, root, project)
}
