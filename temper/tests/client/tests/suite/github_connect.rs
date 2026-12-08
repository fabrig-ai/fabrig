//! GitHub scenarios on the joint engine/client world, with scripted setup boundaries.
use temper_client_world::fixtures;

#[test]
#[ignore = "gap: Joint does not bridge App paste requests"]
fn the_web_app_form_masks_and_erases_a_rejected_paste() {
    let world = fixtures::world(fixtures::SEED);
    drop(world);
    // client/forge/deployment.md: visit own App Details, fill App id and secret key;
    // submit a refused paste; id stays, key is empty, no key in saved page state.
    panic!("gap: the joint world does not bridge App paste requests");
}

use jig_client_kit::harness::{App, ClientId, Front};
use skein_lib::{Queue, Time, Wall};
use skein_ui::Role;
use temper_client_domain::{self as d, Address, Choice};
use temper_client_world::{
    app::Root,
    front::{Joint, account_acts},
};
use temper_engine_domain_forge as forge;

const CLIENT: ClientId = ClientId(0);

fn view(root: &Root) -> temper_client_view::View {
    let limits = fixtures::domain_limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    let mut view = temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE);
    temper_client_view::build(&mut view, root.person(), Wall::EPOCH, &mut Queue::with_capacity(bounds.tree.patches));
    view
}
fn node(view: &temper_client_view::View, role: Role, name: &[u8]) -> skein_ui::NodeId {
    view.tree()
        .nodes()
        .iter()
        .find(|n| n.role == role && n.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "missing {role:?}: {}; page: {:?}",
                String::from_utf8_lossy(name),
                view.tree()
                    .nodes()
                    .iter()
                    .filter_map(|n| n.name.as_ref().map(|name| (n.role, String::from_utf8_lossy(name))))
                    .collect::<Vec<_>>()
            )
        })
        .id
}
fn revisit(front: &mut Joint, root: &mut Root) {
    account_acts::event(
        front,
        root,
        d::Event::Went { place: d::Place::Address(Address::ConnectForge { forge: Some(Choice::Forge(1)) }) }.into(),
    );
}
fn install(front: &mut Joint, root: &mut Root, url: &[u8]) {
    let mut page = view(root);
    let button = node(&page, Role::Button, b"Install on GitHub");
    let action = temper_client_view::act(&mut page, button, skein_ui::Act::Press).expect("Install action");
    account_acts::event(front, root, d::Event::Act { action }.into());
    let (forge, request) = *front.installs.last().expect("Install reaches the setup boundary");
    front.engine.send(temper_engine_domain::Event::Forge(Box::new(forge::Event::InstallAnswered {
        forge,
        request,
        answer: forge::InstallAnswer::Link(url.into()),
        stopped: None,
    })));
    front.engine.settle();
    account_acts::settle(front, root);
}

fn points(front: &Joint) -> Vec<&[u8]> {
    front
        .tabs
        .iter()
        .filter_map(|tab| match tab {
            d::Tab::Point { to } | d::Tab::PointOnOrigin { to } => Some(to.as_ref()),
            d::Tab::Open { .. } | d::Tab::Close => None,
        })
        .collect()
}

#[test]
fn an_abandoned_install_stays_connecting_and_install_again_can_accept() {
    // F-m3-2: no fake cancellation response exists. The first install tab is abandoned.
    let (mut front, mut root) = Joint::github_fixture_with(fixtures::SEED, false, false);
    node(&view(&root), Role::Heading { level: 2 }, "Install temper’s App".as_bytes());
    let before = root.person().pages().address().clone();
    install(&mut front, &mut root, b"https://github.test/apps/app/installations/new?state=first");
    assert_eq!(root.person().pages().address(), &before);
    assert_eq!(front.installs.len(), 1);
    assert_eq!(
        *points(&front).last().expect("first tab departure"),
        b"https://github.test/apps/app/installations/new?state=first"
    );
    let d::forge::forges::State::Rows(rows) = root.person().forges() else { panic!("forge rows") };
    assert!(rows[0].installations.is_empty());
    assert!(d::forge::connect::underway(&rows[0]));
    assert!(front.reachable_reads.is_empty(), "an abandoned install gives no repository rows");
    node(&view(&root), Role::Status, b"Waiting for GitHub");
    // Reloading keeps the row, not the abandoned client-only way.
    front.reload(CLIENT, Time::ZERO);
    root = Root::Person(Box::new(d::unlinked(&fixtures::domain_limits(), fixtures::SEED + 1)));
    account_acts::event(
        &mut front,
        &mut root,
        temper_client_world::app::Temper::start(Address::ConnectForge { forge: Some(Choice::Forge(1)) }, Vec::new(), 0),
    );
    revisit(&mut front, &mut root);
    node(&view(&root), Role::Heading { level: 2 }, "Install temper’s App".as_bytes());
    install(&mut front, &mut root, b"https://github.test/apps/app/installations/new?state=second");
    assert_eq!(front.installs.len(), 2);
    assert_ne!(front.installs[0].1, front.installs[1].1, "Install again is a new request");
    let points = points(&front);
    assert!(front.leaves.is_empty(), "neither press leaves the page");
    assert_eq!(points.len(), 2, "one point per answered link");
    assert_ne!(points[0], points[1], "the new install shows its fresh state");
    front.engine.send(temper_engine_domain::Event::Forge(Box::new(forge::Event::Installation {
        forge: 1,
        installation: 2,
        state: Some(forge::Installation {
            account: Some((1, b"acme".as_slice().into())),
            suspended: false,
            stray: false,
        }),
    })));
    front.engine.settle();
    account_acts::settle(&mut front, &mut root);
    assert_eq!(root.person().pages().address(), &Address::Forges);
    assert_eq!(root.person().pages().forges_opened(), Some(1));
    assert!(!view(&root).tree().nodes().iter().any(|n| n.role == Role::Choice));
    assert_eq!(front.reachable_reads.len(), 0);
    let d::forge::forges::State::Rows(rows) = root.person().forges() else { panic!("ready rows") };
    assert_eq!(rows[0].installations.len(), 1);
    assert!(!d::forge::connect::underway(&rows[0]));
}

#[test]
fn ready_for_an_account_without_repositories_adopts_nothing() {
    let (front, root) = Joint::github_fixture_with(fixtures::SEED, true, true);
    assert_eq!(front.reachable_reads.len(), 0);
    let ready = view(&root);
    node(&ready, Role::Paragraph, b"Connected GitHub.");
    node(&ready, Role::Description, "app[bot] · user 1".as_bytes());
    assert!(!ready.tree().nodes().iter().any(|n| n.role == Role::Choice));
    assert!(!ready.tree().nodes().iter().any(|n| n.role == Role::Button && n.name.as_deref() == Some(b"More")));
}

#[test]
fn ready_creates_one_home_through_the_guarded_github_path_or_leaves_adoption_manual() {
    use temper_client_protocol_wire::v1 as w;
    for proved in [true, false] {
        let (mut front, mut root) = Joint::github_fixture(fixtures::SEED);
        if proved {
            front.welcome_proof = Some(w::Reached {
                id: 8,
                owner: w::Account { id: 1, login: b"acme".as_slice().into() },
                name: b"second".as_slice().into(),
                private: true,
            });
        }
        account_acts::event(
            &mut front,
            &mut root,
            temper_client_world::app::Temper::went(Address::Welcome { step: d::Step::Ready }),
        );
        assert_eq!(front.welcome_reads, [(1, 1)]);
        assert!(front.reachable_reads.is_empty(), "not the manual picker");
        let first = root.person().pages().welcome_first();
        if proved {
            assert_eq!(first.unwrap().name.as_ref(), b"second");
        } else {
            assert!(first.is_none());
        }
        let mut ready = view(&root);
        let id = node(&ready, Role::Button, b"Create your project");
        let action = temper_client_view::act(&mut ready, id, skein_ui::Act::Press).expect("Ready act");
        let before = front.shows.len();
        account_acts::event(&mut front, &mut root, d::Event::Act { action }.into());
        let Address::Home { project } = *root.person().pages().address() else { panic!("Ready reaches Home") };
        assert_eq!(
            front.shows[before..].iter().filter(|(address, _)| *address == Address::Home { project }).count(),
            1
        );
        assert!(!front.engine_adopted(1, 7));
        assert_eq!(front.engine_adopted(1, 8), proved);
        if !proved {
            let mut home = view(&root);
            let id = node(&home, Role::Link, b"Adopt");
            let action =
                temper_client_view::act_event(&mut home, id, skein_ui::Act::Press).expect("standard adoption form");
            account_acts::event(&mut front, &mut root, action.into());
            assert_eq!(root.person().pages().address(), &Address::Adopt { project });
            let form = view(&root);
            assert!(form.tree().nodes().iter().any(|entry| entry.role == Role::Disclosure
                && entry.name.as_deref() == Some(b"More")
                && entry.states.as_slice().contains(&skein_ui::State::Expanded)));
            node(&form, Role::TextField, b"Landing branch");
        }
    }
}
