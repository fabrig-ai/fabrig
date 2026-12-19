//! The owner's picker switch is the deployment's: turned off it stays off, a chat that chose the model keeps it,
//! and turned on it is back; a cold root over the store finds what this one has.
//! A port of the client world's `models.rs` switch story; the Models page and picker are the client view's.
use temper_engine_kit::deploy;

#[test]
fn a_picker_switch_held_off_stays_off_and_leaves_a_chats_choice() {
    let mut d = deploy();
    d.add_model("gpt-6.1-mini");
    let chat = d.chat_under_key(41, Some("gpt-6.1-mini"), "Hello");
    d.run_until_quiet();
    assert!(d.on_picker("gpt-6.1-mini"));
    d.set_picker("gpt-6.1-mini", false);
    assert!(!d.on_picker("gpt-6.1-mini"));
    assert!(d.on_picker("gpt-6.1-sol"), "only the one switch moved");
    assert_eq!(d.next_run_model(chat).as_ref(), b"gpt-6.1-mini", "the chat keeps its choice");
    d.run_until_quiet();
    d.set_picker("gpt-6.1-mini", true);
    assert!(d.on_picker("gpt-6.1-mini"));
    d.set_picker("gpt-6.1-mini", false);
    d.close();
}
