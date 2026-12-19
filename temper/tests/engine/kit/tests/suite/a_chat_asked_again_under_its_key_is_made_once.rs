//! A chat start whose answer was lost is asked again under its key: the engine answers as it did and the person has
//! the one chat. Another key is another chat. A port of the client world's `a_chat_cut_by_a_lost_answer_asked_
//! again_under_its_name_is_made_once` and `a_chat_cut_by_an_engine_restart_asked_again_from_another_directory_is_
//! made_once`; what the tools print of a kept request is `temper-client-shell-cli`'s.
use temper_engine_kit::deploy;

const FIRST: u8 = 41;
const SECOND: u8 = 42;

#[test]
fn a_chat_asked_again_under_its_key_is_made_once() {
    let mut d = deploy();
    let before = d.live_tasks();
    let chat = d.chat_under_key(FIRST, None, "Hello");
    assert_eq!(d.live_tasks(), before + 1);
    let again = d.chat_under_key(FIRST, None, "Hello");
    assert_eq!(again, chat, "the replay is the first answer");
    assert_eq!(d.live_tasks(), before + 1, "no second chat");
    assert_eq!(d.runs(chat), 1);
    let other = d.chat_under_key(SECOND, None, "Again");
    assert_ne!(other, chat, "another key is another chat");
    assert_eq!(d.live_tasks(), before + 2);
    d.close();
}
