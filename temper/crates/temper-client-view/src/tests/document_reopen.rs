//! A chat opened again starts in its conversation, whatever pane it was left in.
use super::fixtures::{
    self as f,
    document::{ProposalState, TASK, document_root},
};
use temper_client_domain::{self as d, pages::chat::document::Mode};

#[test]
fn a_chat_opened_again_starts_in_chat() {
    let mut root = document_root(Some(b"# Shop\n\nDraft.\n"), Mode::Draft, &[], ProposalState::NotProposed);
    assert_eq!(root.pages().chat().expect("the chat page").mode, Mode::Draft);
    for address in [d::Address::Inbox { filter: d::address::Filter::ALL }, d::Address::Chat { task: TASK }] {
        f::root_event(&mut root, d::Event::Went { place: d::Place::Address(address) });
    }
    assert_eq!(root.pages().chat().expect("the chat page").mode, Mode::Chat);
}
