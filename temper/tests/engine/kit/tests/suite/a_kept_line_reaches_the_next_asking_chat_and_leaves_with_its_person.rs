//! A line an asking chat keeps about its person reaches their next asking chat, not an ordinary one, and is
//! gone from the chat after the person deletes it.
//! A port of `configuring/remembering.rs`'s `a_kept_line_reaches_the_next_chat_and_leaves_with_its_person`.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy, remember};

#[test]
fn a_kept_line_reaches_the_next_asking_chat_and_leaves_with_its_person() {
    let mut d = deploy();
    let owner = d.owner();
    d.next(Who::Charter("ask-temper"), Act::Call(vec![remember("I want short answers.")]));
    d.asking_chat("Explain how our work runs");
    let [line] = d.kept_lines(owner, owner).try_into().expect("one line kept");
    assert_eq!(line.words.as_ref(), b"I want short answers.");
    let ordinary = d.work(&CHAT, Ask::words("Keep what we learn"));
    d.run_until_quiet();
    assert_eq!(d.preferences(ordinary), None, "an ordinary chat reads no preferences");
    let second = d.asking_chat("Explain it again");
    assert_eq!(d.preferences(second).as_deref(), Some("1. I want short answers.\n"));
    d.delete_kept_line(owner, owner, &line).expect("the person deletes their line");
    let third = d.asking_chat("Once more");
    assert_eq!(d.preferences(third).as_deref(), Some("None kept.\n"));
}
