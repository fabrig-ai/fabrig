#![allow(clippy::disallowed_types, clippy::disallowed_methods, reason = "test assertions inspect the semantic tree")]
use super::fixtures as f;
use super::fixtures::connect_forge::{GITHUB, HERE, connected, node, reread_deployment, row, words_in_order};
use skein_lib::List;
use skein_ui::{Role, State};
use temper_client_domain::{self as d, Address, Choice, Step};
use temper_client_protocol_wire::v1 as w;

const FAKE: u16 = 4;

// Rows reach the client in number order; the root asserts they were taken.
fn rooted(address: Address, rows: &[w::ForgeRow]) -> d::Domain {
    let mut list = List::with_capacity(rows.len().try_into().unwrap());
    for row in rows {
        list.push(row.clone()).unwrap();
    }
    let (mut root, me, ..) = f::root_at_with_forges(address, &f::domain_limits(), b"Shop", None, None, Some(list));
    reread_deployment(&mut root, me, true);
    let d::forge::forges::State::Rows(_) = root.forges() else { panic!("rows are in number order") };
    root
}
fn choose(rows: &[w::ForgeRow]) -> d::Domain {
    rooted(Address::ConnectForge { forge: None }, rows)
}
fn regions(tree: &skein_ui::Tree) -> Vec<String> {
    tree.nodes()
        .iter()
        .filter(|n| n.role == Role::Region)
        .filter_map(|n| n.name.as_deref())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .filter(|name| name != "LLM account")
        .collect()
}

#[test]
fn choose_orders_owned_before_github_then_elsewhere_and_omits_fakes() {
    let fake = row(FAKE, w::Kind::Forgejo, w::Mode::Fake, connected(), w::Offer::NotOffered);
    for rows in [&[][..], &[fake][..]] {
        let root = choose(rows);
        let view = f::page_view(&root);
        let tree = view.tree();
        assert_eq!(regions(tree), ["Local", "GitHub"], "no card for a fake forge");
        words_in_order(tree, &["Local", "GitHub", "Or a server of your own", "Connect your Forgejo"]);
        assert!(f::find(tree, Role::Region, b"Playground forge").is_none());
    }
}

#[test]
fn an_unoffered_forge_has_no_owned_choose_card() {
    for (mode, connection) in
        [(w::Mode::Managed, w::Connection::NotConnected), (w::Mode::Owned, w::Connection::NotSetUp)]
    {
        let github = row(GITHUB, w::Kind::Github, w::Mode::Managed, w::Connection::NotConnected, w::Offer::NotOffered);
        let forgejo = row(HERE, w::Kind::Forgejo, mode, connection, w::Offer::NotOffered);
        for address in [Address::ConnectForge { forge: None }, Address::Welcome { step: Step::Forge { forge: None } }] {
            let root = rooted(address, &[github.clone(), forgejo.clone()]);
            let view = f::page_view(&root);
            let tree = view.tree();
            node(tree, Role::Button, b"Start over");
            for card in [&b"Local"[..], b"Forgejo on this machine"] {
                assert!(f::find(tree, Role::Region, card).is_none());
            }
            assert!(f::find(tree, Role::Link, b"Run Forgejo here").is_none());
        }
    }
}

#[test]
fn unknown_and_fake_choices_fall_back_to_choose() {
    let fake = row(FAKE, w::Kind::Forgejo, w::Mode::Fake, connected(), w::Offer::NotOffered);
    for number in [u16::MAX, FAKE] {
        let root = rooted(Address::ConnectForge { forge: Some(Choice::Forge(number)) }, core::slice::from_ref(&fake));
        let view = f::page_view(&root);
        node(view.tree(), Role::Link, b"Connect your Forgejo");
        assert!(f::find(view.tree(), Role::Link, b"Other forges").is_none(), "forge {number}");
    }
}

#[test]
fn a_fresh_github_card_offers_connect_github_and_says_what_it_makes() {
    let root = choose(&[]);
    let view = f::page_view(&root);
    let tree = view.tree();
    let button = node(tree, Role::Button, b"Connect GitHub");
    assert!(!tree.nodes().iter().find(|n| n.id == button).unwrap().states.as_slice().contains(&State::Disabled));
    words_in_order(
        tree,
        &[
            "Your repositories on GitHub. temper makes its own App there; you choose the account and the repositories it may use.",
        ],
    );
}
