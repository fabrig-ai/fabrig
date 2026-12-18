#![allow(clippy::disallowed_types, clippy::disallowed_methods, reason = "test assertions inspect the semantic tree")]
//! A first repository whose making failed holds the welcome's last step shut and sends the person to set it up again.
use super::{connect_forge as forge, fixtures as f};
use skein_ui::{Role, State};
use temper_client_domain::{Address, Step};
use temper_client_protocol_wire::v1 as w;

fn failed(step: w::CreateStep) -> skein_lib::List<w::ForgeRow> {
    forge::first_rows(w::Connection::Connecting, w::FirstState::Failed(w::CreateFailed { step }))
}

#[test]
fn ready_waits_while_the_first_repository_is_failed_and_offers_to_set_it_up_again() {
    let (mut root, account) =
        f::forge_root_accounts(Address::Welcome { step: Step::Ready }, failed(w::CreateStep::Repository));
    f::welcome_account(&mut root, account);
    let view = f::page_view(&root);
    let lead = b"Your first project can be created once your forge and model are ready.";
    forge::node(view.tree(), Role::Paragraph, lead);
    let create = forge::node(view.tree(), Role::Button, b"Create your project");
    assert!(view.tree().nodes().iter().find(|n| n.id == create).unwrap().states.as_slice().contains(&State::Disabled));
    forge::node(view.tree(), Role::Alert, b"Making work/hello failed: making the repository");
    forge::node(view.tree(), Role::Button, b"Set up again");
}

#[test]
fn the_forges_page_offers_to_try_a_failed_first_repository_again_and_names_the_step() {
    for (step, words) in [
        (w::CreateStep::Admin, "checking the admin's token"),
        (w::CreateStep::Org, "making the organization"),
        (w::CreateStep::Repository, "making the repository"),
        (w::CreateStep::File, "adding the starter workflow"),
    ] {
        let root = f::forge_root(Address::Forges, failed(step));
        let view = f::page_view(&root);
        forge::node(view.tree(), Role::Button, b"Try again");
        let page: String = view
            .tree()
            .nodes()
            .iter()
            .flat_map(|node| &node.text)
            .map(|run| String::from_utf8_lossy(&run.text))
            .collect();
        assert!(page.contains(words), "the page names {words}: {page}");
    }
}
