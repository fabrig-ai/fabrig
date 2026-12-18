//! What the forges page, the connect flow and the navigation draw from given rows, and what a press sends.
#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test assertions inspect the semantic tree"
)]
use super::connect_forge as cf;
use super::fixtures as f;
use crate::look;
use cf::{GITHUB, HERE, connected, node};
use jig_client::{Down, UnlinkedRequest};
use skein_lib::{List, Queue, Token};
use skein_ui::{Act, Role, State};
use temper_client_domain::ChatsFilter;
use temper_client_domain::{self as d, Address, Choice, Step};
use temper_client_protocol_wire::v1 as w;

const FAKE: u16 = 4;
const REMOTE: u16 = 5;
const FAILURE: &[u8] = b"preparing: fake disk full";
const OWNED_NAME: &[u8] = b"Forgejo on this machine";

fn github(connection: w::Connection) -> w::ForgeRow {
    cf::row(GITHUB, w::Kind::Github, w::Mode::Managed, connection, w::Offer::NotOffered)
}
fn owned(connection: w::Connection) -> w::ForgeRow {
    cf::row(HERE, w::Kind::Forgejo, w::Mode::Owned, connection, w::Offer::Offered)
}
/// A GitHub connection with an accepted installation, which is all it takes to be ready.
fn github_ready() -> w::ForgeRow {
    let mut row = cf::github_rows(true).get(0).unwrap().clone();
    row.ended = None;
    row
}
fn fake(connection: w::Connection) -> w::ForgeRow {
    cf::row(FAKE, w::Kind::Forgejo, w::Mode::Fake, connection, w::Offer::NotOffered)
}
fn remote(connection: w::Connection) -> w::ForgeRow {
    cf::row(REMOTE, w::Kind::Forgejo, w::Mode::Managed, connection, w::Offer::NotOffered)
}
fn list(rows: &[w::ForgeRow]) -> List<w::ForgeRow> {
    let mut list = List::with_capacity(rows.len().try_into().unwrap());
    for row in rows {
        list.push(row.clone()).unwrap();
    }
    list
}
fn at(forge: u16) -> Address {
    Address::ConnectForge { forge: Some(Choice::Forge(forge)) }
}
fn go(address: Address) -> d::Action {
    d::Action::Pages(d::pages::Act::Go { address })
}
fn setting_up(step: Option<w::SetUpStep>) -> w::Connection {
    w::Connection::SettingUp(w::SettingUp { step, fetched: None })
}
fn failed() -> w::Connection {
    w::Connection::SetUpFailed(w::SetUpFailed { why: FAILURE.into(), at: None })
}
fn stopped() -> w::Connection {
    w::Connection::Stopped(w::Stopped { reason: b"token refused".as_slice().into() })
}
/// Every name, description and text run drawn, one per line.
fn drawn(tree: &skein_ui::Tree) -> String {
    let mut words = Vec::new();
    for node in tree.nodes() {
        for part in [node.name.as_deref(), node.description.as_deref()].into_iter().flatten() {
            words.push(String::from_utf8_lossy(part).into_owned());
        }
        for run in &node.text {
            words.push(String::from_utf8_lossy(&run.text).into_owned());
        }
    }
    words.join("\n")
}
fn no_steps(tree: &skein_ui::Tree) {
    assert!(f::find(tree, Role::List, b"Steps").is_none(), "{}", drawn(tree));
}
fn subtree(tree: &skein_ui::Tree, id: skein_ui::NodeId) -> &[skein_ui::Node] {
    let at = tree.nodes().iter().position(|n| n.id == id).unwrap();
    &tree.nodes()[at..at.checked_add(usize::try_from(tree.nodes()[at].size).unwrap()).unwrap()]
}
fn state_of(tree: &skein_ui::Tree, role: Role, name: &[u8]) -> skein_ui::Node {
    tree.nodes().iter().find(|n| n.id == node(tree, role, name)).unwrap().clone()
}
fn sends(mut out: Queue<d::Request>) -> Vec<Token> {
    let mut sent = Vec::new();
    while let Some(request) = out.pop() {
        if let d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { attempt, .. } } } = request {
            sent.push(attempt);
        }
    }
    sent
}
/// The control's action, as a person's press makes it.
fn pressed(root: &d::Domain, role: Role, name: &[u8]) -> d::Action {
    let mut view = f::page_view(root);
    let id = node(view.tree(), role, name);
    crate::act(&mut view, id, Act::Press).expect("bound control")
}
fn disabled(root: &d::Domain, role: Role, name: &[u8]) -> bool {
    state_of(f::page_view(root).tree(), role, name).states.as_slice().contains(&State::Disabled)
}

#[test]
fn the_flow_marks_the_reported_setup_step_current() {
    for (connection, current) in [
        (setting_up(None), None),
        (setting_up(Some(w::SetUpStep::Fetch)), Some(0)),
        (setting_up(Some(w::SetUpStep::Prepare)), Some(1)),
        (setting_up(Some(w::SetUpStep::Run)), Some(2)),
        (w::Connection::Connecting, Some(3)),
    ] {
        let root = f::forge_root(at(HERE), list(&[github(w::Connection::NotConnected), owned(connection)]));
        let view = f::page_view(&root);
        let tree = view.tree();
        node(tree, Role::Disclosure, OWNED_NAME);
        let words = drawn(tree);
        let (start, progress) = tree
            .nodes()
            .iter()
            .enumerate()
            .find(|(_, n)| n.role == Role::List && n.styles.as_slice().contains(&look::CONNECT_LIVE))
            .expect("setup progress list");
        let progress = &tree.nodes()[start..start + usize::try_from(progress.size).unwrap()];
        let items = progress.iter().enumerate().filter(|(_, n)| n.role == Role::Item).collect::<Vec<_>>();
        let labels = [
            if current > Some(0) { "Fetched Forgejo" } else { "Fetching Forgejo" },
            "Preparing Forgejo",
            "Starting Forgejo",
            "Connecting as temper",
            "Making the first repository",
        ];
        assert_eq!(items.len(), labels.len(), "{words}");
        for (stage, ((index, item), label)) in items.iter().zip(labels).enumerate() {
            let inside = &progress[*index..*index + usize::try_from(item.size).unwrap()];
            assert!(drawn_nodes(inside).contains(label), "stage {stage}: {words}");
            assert_eq!(item.states.as_slice().contains(&State::Current), current == Some(stage), "stage {stage}");
            let later = current.is_none_or(|current| stage > current);
            assert_eq!(item.styles.as_slice().contains(&look::CONNECT_LATER), later, "stage {stage}");
            for status in [b"under way".as_slice(), b"done"] {
                assert!(
                    !inside.iter().any(|n| n.role == Role::Status && n.name.as_deref() == Some(status)),
                    "stage {stage}: {words}"
                );
            }
        }
        if current.is_none() {
            node(tree, Role::Status, b"under way");
        }
        no_steps(tree);
    }
}
fn drawn_nodes(nodes: &[skein_ui::Node]) -> String {
    let mut words = Vec::new();
    for node in nodes {
        for run in &node.text {
            words.push(String::from_utf8_lossy(&run.text).into_owned());
        }
    }
    words.join("\n")
}

#[test]
fn connecting_and_connected_rows_keep_their_rows_without_flow_steps() {
    let state = |connecting: bool| if connecting { w::Connection::Connecting } else { connected() };
    for connecting in [true, false] {
        for (number, name) in [(HERE, OWNED_NAME), (GITHUB, b"GitHub".as_slice()), (REMOTE, b"Your Forgejo")] {
            let rows = [
                if number == GITHUB { github(state(connecting)) } else { github(w::Connection::NotConnected) },
                if number == HERE { owned(state(connecting)) } else { owned(w::Connection::NotSetUp) },
                if number == REMOTE { remote(state(connecting)) } else { remote(w::Connection::NotConnected) },
            ];
            let root = f::forge_root(at(number), list(&rows));
            let view = f::page_view(&root);
            let tree = view.tree();
            node(tree, Role::Heading { level: 1 }, b"Where your code lives.");
            node(tree, Role::Disclosure, name);
            no_steps(tree);
        }
    }
}

#[test]
fn the_forges_page_omits_a_fake_row_and_lists_an_unstarted_owned_one() {
    let root = f::forge_root(Address::Forges, list(&[owned(w::Connection::NotSetUp), fake(connected())]));
    let view = f::page_view(&root);
    let tree = view.tree();
    node(tree, Role::Link, b"+ Connect a forge");
    node(tree, Role::Disclosure, OWNED_NAME);
    assert!(f::find(tree, Role::Disclosure, b"Playground forge").is_none());
}

#[test]
fn forges_rows_are_folded_and_keep_state_account_and_actions() {
    for (connection, words, action, live, account) in [
        (setting_up(None), "Setting up", "Remove", true, false),
        (setting_up(Some(w::SetUpStep::Fetch)), "Setting up: fetching", "Remove", true, false),
        (setting_up(Some(w::SetUpStep::Prepare)), "Setting up: preparing", "Remove", true, false),
        (setting_up(Some(w::SetUpStep::Run)), "Setting up: starting", "Remove", true, false),
        (failed(), "Set up failed: preparing: fake disk full", "Try again", true, false),
        (w::Connection::Connecting, "Connecting", "Remove", true, false),
        (connected(), "Connected as temper", "Adopt a repository", false, true),
        (stopped(), "Stopped: token refused", "Restart temper box: its preparation mends it", false, false),
    ] {
        let root = f::forge_root(Address::Forges, list(&[owned(connection)]));
        let view = f::page_view(&root);
        let tree = view.tree();
        let row = state_of(tree, Role::Disclosure, OWNED_NAME);
        assert_eq!(row.states.as_slice().contains(&State::Expanded), live, "running and failed rows open: {words}");
        node(tree, Role::Term, b"Access");
        node(tree, Role::Description, b"Site admin, with temper's own token");
        assert_eq!(f::find(tree, Role::Term, b"Account").is_some(), account, "{words}");
        if account {
            node(tree, Role::Description, "temper \u{b7} user 42".as_bytes());
        }
        let drawing = drawn(tree);
        for absent in ["First password", "Your first password is in", "Runs", "Forgejo 17.0.0"] {
            assert!(!drawing.contains(absent), "{absent}: {drawing}");
        }
        for expected in [&format!("Forge {HERE} \u{b7} Forgejo")[..], words, action] {
            assert!(drawing.contains(expected), "missing {expected}: {drawing}");
        }
    }
}

#[test]
fn managed_and_github_connected_rows_keep_their_names_and_accounts() {
    let root = f::forge_root(Address::Forges, list(&[github(connected()), remote(connected())]));
    let view = f::page_view(&root);
    node(view.tree(), Role::Disclosure, b"Your Forgejo");
    node(view.tree(), Role::Disclosure, b"GitHub");
    let words = drawn(view.tree());
    assert!(words.contains("temper \u{b7} user 42"), "Account line: {words}");
}

#[test]
fn the_navigation_dot_names_and_colours_follow_real_rows_only() {
    for (rows, label, style) in [
        (vec![owned(setting_up(None))], Some(b"a forge is setting up".as_slice()), look::NAV_LIMITED),
        (vec![github(w::Connection::Connecting)], Some(b"a forge is setting up"), look::NAV_LIMITED),
        (vec![remote(w::Connection::Connecting)], Some(b"a forge is setting up"), look::NAV_LIMITED),
        (vec![owned(failed())], Some(b"a forge needs you"), look::NAV_NEEDS),
        (vec![owned(stopped())], Some(b"a forge needs you"), look::NAV_NEEDS),
        // A failure outranks progress on another row.
        (vec![github(w::Connection::Connecting), owned(failed())], Some(b"a forge needs you"), look::NAV_NEEDS),
        // Connected forges and a fake forge's failure draw no mark.
        (vec![github_ready(), owned(connected())], None, look::NAV_NEEDS),
        (vec![owned(connected()), fake(failed())], None, look::NAV_NEEDS),
    ] {
        let root = f::forge_root(Address::Chats { filter: ChatsFilter::All }, list(&rows));
        let view = f::page_view(&root);
        let tree = view.tree();
        let marks = [b"a forge is setting up".as_slice(), b"a forge needs you"];
        let Some(label) = label else {
            for mark in marks {
                assert!(f::find(tree, Role::Text, mark).is_none(), "{}", drawn(tree));
            }
            continue;
        };
        for mark in marks.into_iter().filter(|mark| *mark != label) {
            assert!(f::find(tree, Role::Text, mark).is_none(), "only {label:?}: {}", drawn(tree));
        }
        let dot = node(tree, Role::Text, label);
        let (deployment, _) = tree
            .nodes()
            .iter()
            .enumerate()
            .rev()
            .find(|(_, n)| n.role == Role::Link && n.name.as_deref() == Some(b"Deployment"))
            .expect("rail's Deployment link");
        let held = subtree(tree, tree.nodes()[deployment].id);
        assert!(held.iter().any(|n| n.id == dot), "Deployment holds its mark");
        assert!(state_of(tree, Role::Text, label).styles.as_slice().contains(&style), "wrong colour");
    }
}

#[test]
fn a_setup_or_retry_press_sends_once_is_disabled_until_the_box_answers_and_each_refusal_is_said() {
    for (address, connection, button) in [
        (at(HERE), w::Connection::NotSetUp, b"Set up a Forgejo here".as_slice()),
        (Address::Forges, failed(), b"Try again"),
        (at(HERE), failed(), b"Try again"),
    ] {
        for (refusal, words) in [
            (w::SetUpRefusal::NotOffered, "not offered"),
            (w::SetUpRefusal::NotUnderTheBox, "not under the box"),
            (w::SetUpRefusal::Busy, "busy"),
        ] {
            let mut root = f::forge_root(address.clone(), list(&[owned(connection.clone())]));
            // Both presses reach the root before the page is drawn again.
            let action = pressed(&root, Role::Button, button);
            let first = sends(cf::drive(&mut root, d::Event::Act { action: action.clone() }));
            assert_eq!(first.len(), 1, "one request for one press");
            assert!(sends(cf::drive(&mut root, d::Event::Act { action })).is_empty(), "a second press");
            assert!(disabled(&root, Role::Button, button));
            cf::answer(&mut root, first[0], w::Outcome::SetUpRefused(w::SetUpRefused { why: refusal.clone() }));
            assert!(!disabled(&root, Role::Button, button), "{refusal:?} re-enables the press");
            let drawing = drawn(f::page_view(&root).tree());
            assert!(drawing.contains(words), "{refusal:?}: expected {words}: {drawing}");
        }
    }
}

#[test]
fn a_failed_setup_flow_keeps_its_reason_and_draws_no_steps() {
    let root = f::forge_root(at(HERE), list(&[owned(failed())]));
    let view = f::page_view(&root);
    no_steps(view.tree());
    node(view.tree(), Role::Alert, b"Set up failed: preparing: fake disk full");
    node(view.tree(), Role::Button, b"Try again");
}

#[test]
fn the_welcome_follows_its_forge_from_setting_up_to_ready() {
    let first = |connection| cf::first_rows(connection, w::FirstState::Making);
    let root = f::forge_root(
        Address::Welcome { step: Step::Model { way: None } },
        first(setting_up(Some(w::SetUpStep::Prepare))),
    );
    let view = f::page_view(&root);
    node(view.tree(), Role::Heading { level: 1 }, b"Connect a model");
    node(view.tree(), Role::Disclosure, b"Each step");
    assert!(drawn(view.tree()).contains("Forgejo on this machine \u{b7} work/hello \u{b7} Setting up: preparing"));
    let (mut root, accounts) =
        f::forge_root_accounts(Address::Welcome { step: Step::Ready }, cf::first_rows(connected(), cf::made()));
    f::welcome_account(&mut root, accounts);
    let view = f::page_view(&root);
    let tree = view.tree();
    node(tree, Role::Heading { level: 1 }, b"Ready");
    node(tree, Role::TextField, b"Your first project");
    assert!(drawn(tree).contains("Forgejo on this machine \u{b7} connected as temper \u{b7} work/hello made"));
    node(tree, Role::Disclosure, b"Each step");
    assert!(f::find(tree, Role::Heading { level: 2 }, b"Setting up Forgejo on this machine").is_none());
    assert!(f::find(tree, Role::Link, b"Later").is_none());
    assert!(!disabled(&root, Role::Button, b"Create your project"));
}

#[test]
fn strip_exclusions_and_forges_navigation_through_deployment_match_pages() {
    for page in [
        Address::Forges,
        Address::ConnectForge { forge: None },
        Address::Accounts,
        Address::Welcome { step: Step::Forge { forge: None } },
        Address::Welcome { step: Step::Model { way: None } },
        Address::Welcome { step: Step::Ready },
    ] {
        let root = f::forge_root(page, list(&[owned(w::Connection::NotSetUp)]));
        let view = f::page_view(&root);
        for region in [b"Setup".as_slice(), b"Playground"] {
            assert!(f::find(view.tree(), Role::Region, region).is_none(), "{region:?}: {}", drawn(view.tree()));
        }
    }
    for page in [Address::Forges, Address::ConnectForge { forge: None }] {
        let root = f::forge_root(page, list(&[owned(w::Connection::NotSetUp)]));
        let view = f::page_view(&root);
        let tree = view.tree();
        assert!(
            tree.nodes().iter().any(|n| n.role == Role::Link
                && n.name.as_deref() == Some(b"Deployment")
                && n.states.as_slice().contains(&State::Current)),
            "{}",
            drawn(tree)
        );
        let mut view = f::page_view(&root);
        let id = node(view.tree(), Role::Link, b"Deployment");
        assert_eq!(crate::act(&mut view, id, Act::Press), Some(go(Address::Accounts)));
    }
    let root = f::forge_root(Address::Accounts, list(&[owned(w::Connection::NotSetUp)]));
    let mut view = f::page_view(&root);
    for current in [b"Deployment".as_slice(), b"Accounts"] {
        assert!(
            view.tree().nodes().iter().any(|n| n.role == Role::Link
                && n.name.as_deref() == Some(current)
                && n.states.as_slice().contains(&State::Current)),
            "{current:?}"
        );
    }
    let id = node(view.tree(), Role::Link, b"Forges");
    assert_eq!(crate::act(&mut view, id, Act::Press), Some(go(Address::Forges)));
}

#[test]
fn the_accounts_banner_stays_without_the_setup_strip() {
    for page in [
        Address::Home { project: f::PROJECT },
        Address::Settings { project: f::PROJECT },
        Address::Chats { filter: ChatsFilter::All },
        Address::Inbox { filter: temper_client_domain::address::Filter::ALL },
        Address::Adopt { project: f::PROJECT },
        Address::Forges,
        Address::ConnectForge { forge: None },
    ] {
        let (mut root, _) = super::choice::banner(Some(false));
        f::root_event(&mut root, d::Event::Went { place: d::Place::Address(page.clone()) });
        let view = f::page_view(&root);
        let tree = view.tree();
        assert!(
            f::find(tree, Role::Alert, b"Agents need an LLM account to run.").is_some()
                || drawn(tree).contains("Agents need an LLM account to run."),
            "{page:?}: {}",
            drawn(tree)
        );
        assert!(f::find(tree, Role::Region, b"Setup").is_none(), "{page:?}: the setup strip is absent");
    }
}

#[test]
fn a_refused_forges_watch_says_so_and_offers_no_setup() {
    let (mut root, watch) = f::forge_root_watch(Address::Forges, list(&[owned(w::Connection::NotSetUp)]));
    f::root_event(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::WatchEnded { watch, end: jig_client::contract::WatchEnd::NotAllowed },
            },
        },
    );
    let view = f::page_view(&root);
    let tree = view.tree();
    node(tree, Role::Link, b"Forges");
    assert!(tree.nodes().iter().any(|n| n.role == Role::Status && n.styles.as_slice().contains(&look::REFUSAL)));
    assert!(f::find(tree, Role::Button, b"Set up a Forgejo here").is_none());
    assert!(f::find(tree, Role::Disclosure, OWNED_NAME).is_none(), "{}", drawn(tree));
}

#[test]
fn a_forge_row_says_how_far_its_fetch_has_gone() {
    let fetching = |binary, done, total| {
        w::Connection::SettingUp(w::SettingUp {
            step: Some(w::SetUpStep::Fetch),
            fetched: Some(w::SetUpFetched { binary, done, total }),
        })
    };
    let (mut root, watch) = f::forge_root_watch(Address::Forges, list(&[owned(setting_up(Some(w::SetUpStep::Fetch)))]));
    for (connection, words) in [
        (fetching(w::SetUpBinary::Forgejo, 42_000_000, Some(100_000_000)), "Setting up: fetching Forgejo \u{b7} 42%"),
        (fetching(w::SetUpBinary::Forgejo, 67_000_000, Some(100_000_000)), "Setting up: fetching Forgejo \u{b7} 67%"),
        (fetching(w::SetUpBinary::Runner, 8_000_000, Some(10_000_000)), "Setting up: fetching its runner \u{b7} 80%"),
        (fetching(w::SetUpBinary::Runner, 41_999_999, None), "Setting up: fetching its runner \u{b7} 41 MB"),
        (setting_up(Some(w::SetUpStep::Prepare)), "Setting up: preparing"),
    ] {
        cf::deliver(&mut root, watch, list(&[owned(connection)]));
        let view = f::page_view(&root);
        let row = state_of(view.tree(), Role::Disclosure, OWNED_NAME);
        assert_eq!(row.description.as_deref(), Some(format!("Forge {HERE} \u{b7} Forgejo \u{b7} {words}").as_bytes()));
    }
}
