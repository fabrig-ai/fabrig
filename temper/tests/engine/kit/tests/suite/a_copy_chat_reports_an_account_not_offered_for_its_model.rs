//! A person who names an account their chat's model is not offered on is told so, and the chat runs on the
//! account it is offered.
use temper_engine_kit::{Ask, deploy};

#[test]
fn a_copy_chat_reports_an_account_not_offered_for_its_model() {
    let mut d = deploy();
    let (chat, ignored) = d.chat_on(Ask::words("Hello"), None, Some(99));
    assert_eq!(ignored, ["account 99: not offered for the starting model"]);
    assert_eq!(d.run_account(chat), 0);
}
