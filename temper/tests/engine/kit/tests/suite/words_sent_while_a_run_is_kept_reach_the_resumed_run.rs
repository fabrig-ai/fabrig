//! Words sent to a chat while its dependency keeps it do not wake it: they wait, and the run it gets once the
//! dependency has landed is handed them.
//!
//! A port of `kept_change.rs`'s `words_received_while_kept_wait_for_the_resumed_run`.
use temper_engine_kit::{Act, Ask, CHANGE, CHAT, Who, deploy};

#[test]
fn words_sent_while_a_run_is_kept_reach_the_resumed_run() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store"));
    d.next(Who::Task(chat), Act::Wait);
    d.next(Who::Task(chat), Act::Rest);
    let change = d.work(&CHANGE, Ask::words("Prerequisite").file("pre.md", "ready"));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    d.try_depend(chat, &[change]).expect("the chat waits for the change");
    d.report_run(chat);
    d.tell(chat, "Keep the layout small");
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1, "words do not bypass the dependency");
    d.resume(change);
    d.run_until_quiet();
    assert!(d.runs(chat) > 1, "the dependency landed, the chat goes on");
    let told = d.told(Who::Task(chat));
    assert!(
        told.iter().any(|words| words.as_ref() == b"Keep the layout small"),
        "the run is handed the words: {told:?}"
    );
}
