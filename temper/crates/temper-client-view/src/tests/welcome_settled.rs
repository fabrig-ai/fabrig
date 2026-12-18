//! What a settled welcome and the project chooser keep once the playground's answer is known or never comes.
use super::fixtures as f;
use skein_ui::Role;
use temper_client_domain::{Address, ChatsFilter, Step};

const SENTENCE: &str = "Your forge: a Forgejo temper runs for you, or GitHub. Your model: ChatGPT or Claude.";

fn count(text: &[u8], phrase: &str) -> usize {
    let mut found = 0;
    for window in text.windows(phrase.len()) {
        if window == phrase.as_bytes() {
            found = usize::saturating_add(found, 1);
        }
    }
    found
}

#[test]
fn a_decided_welcome_keeps_its_heading_and_the_live_link_state() {
    let root = f::welcome_root(Step::Welcome, false);
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Welcome to temper").is_some());
        assert!(f::find(view.tree(), Role::Status, b"Live").is_some());
    }
}

#[test]
fn the_setup_sentence_names_the_supported_plans_beside_a_running_playground() {
    let root = f::welcome_root(Step::Welcome, true);
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        let shown = f::text(view.tree());
        assert_eq!(count(&shown, SENTENCE), 1);
        assert_eq!(count(&shown, "Your model:"), 1);
        for other in ["Other fake", "Scripted", "API key"] {
            assert_eq!(count(&shown, other), 0, "{other}");
        }
    }
}

#[test]
fn a_playground_nobody_answered_leaves_the_project_button() {
    let (root, ..) =
        f::root_at_with_playground(Address::Chats { filter: ChatsFilter::All }, &f::domain_limits(), b"Shop", None);
    assert!(root.forge().playground().is_none());
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        assert!(f::person_find(view.tree(), Role::Button, b"Shop").is_some());
    }
}
