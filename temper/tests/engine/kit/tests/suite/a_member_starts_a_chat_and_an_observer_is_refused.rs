//! A person the roster makes a member starts a chat; one it makes an observer is refused, naming the role held.
//!
//! A port of `root_routes.rs`'s `a_member_starts_a_chat_and_an_observer_is_refused`. The port drops the reply
//! tokens and the session keys: the kit starts the chat as each person's own session and reads the start's answer.
use temper_engine_kit::{Ask, CHAT, Role, deploy_with};

#[test]
fn a_member_starts_a_chat_and_an_observer_is_refused() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let (mia, olu) = (d.sign_in_person("mia"), d.sign_in_person("olu"));
    d.set_roles(owner, &[(owner, Role::Owner), (mia, Role::Member), (olu, Role::Observer)]).expect("the roster");
    let why = d.try_work_as(olu, &CHAT, Ask::words("hello")).expect_err("an observer starts nothing");
    assert!(why.contains("Observer"), "the refusal names the role held: {why}");
    let chat = d.try_work_as(mia, &CHAT, Ask::words("hello")).expect("a member starts a chat");
    d.run_until_quiet();
    assert!(!d.task(chat).done, "the member's chat is at work: {:?}", d.task(chat).phase);
}
