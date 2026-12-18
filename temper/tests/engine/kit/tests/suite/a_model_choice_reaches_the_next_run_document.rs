//! A person's model choice on a chat is kept on its task: the document of the next run names it, and a chat
//! started without one takes the charter's default.
//! A port of the client world's `choice.rs`; the picker's buttons are the client view's.
use temper_engine_kit::{Ask, CHAT, deploy};

#[test]
fn a_model_choice_reaches_the_next_run_document() {
    let mut d = deploy();
    let plain = d.work(&CHAT, Ask::words("Hello"));
    d.add_model("gpt-6.1-mini");
    let chosen = d.chat_on("gpt-6.1-mini", "Hello");
    d.run_until_quiet();
    assert_eq!(d.next_run_model(chosen).as_ref(), b"gpt-6.1-mini");
    assert_eq!(d.next_run_model(plain).as_ref(), b"gpt-6.1-sol", "no choice leaves the default");
}
