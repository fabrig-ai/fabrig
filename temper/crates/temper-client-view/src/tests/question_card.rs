//! A question's card in the inbox says what it asks and how long it has waited, and leads to its task.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary tests inspect semantic subtrees and actions"
)]
use super::fixtures;
use super::inbox::{question_root, subtree};
use skein_ui::{Act, Role};
use temper_client_domain::{Action, Address, pages};

#[test]
fn a_question_card_names_its_wait_and_links_to_its_task() {
    let root = question_root();
    let mut view = fixtures::page_view(&root);
    let tree = view.tree();
    let at = tree
        .nodes()
        .iter()
        .position(|node| node.role == Role::Item && node.name.as_deref() == Some(b"Question from T9".as_slice()))
        .expect("the question's card");
    let card = subtree(tree, at);
    let paragraphs: Vec<&[u8]> = card
        .iter()
        .filter(|node| node.role == Role::Paragraph)
        .map(|node| node.name.as_deref().expect("named paragraph"))
        .collect();
    assert_eq!(paragraphs, [b"Question".as_slice(), b"Waiting under 1 min", b"Which path?"]);
    let source = fixtures::node_text(tree, at);
    assert!(skein_lib::bytes::find(&source, "Shop › T9".as_bytes()).is_some(), "its project and task");
    let open = card
        .iter()
        .find(|node| node.role == Role::Link && node.name.as_deref() == Some("Open T9 ↗".as_bytes()))
        .expect("its link to the task")
        .id;
    assert_eq!(
        crate::act(&mut view, open, Act::Press),
        Some(Action::Pages(pages::Act::Go { address: Address::Task { task: fixtures::INBOX_TASK } }))
    );
}
