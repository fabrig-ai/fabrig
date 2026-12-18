//! A person who names the model for their chat gets it, and is told nothing was ignored.
use temper_engine_kit::{Ask, deploy};

#[test]
fn a_copy_chat_keeps_its_persons_named_model() {
    let mut d = deploy();
    let (chat, ignored) = d.chat_on(Ask::words("Hello"), Some("gpt-6.1-sol"), None);
    assert_eq!(ignored, Vec::<String>::new());
    assert_eq!(d.run_model(chat), "gpt-6.1-sol");
}
