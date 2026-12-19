//! A chat is closed while its accepted change is under way; the change lands and the chat, closed, hears nothing.
//!
//! A port of `work/copies/ending.rs`'s `a_closing_chat_does_not_hear_its_changes_end`. The port drops the close
//! grace, the work-line count and the activity rows, and lets the change land where the original cancelled it:
//! it closes the chat as its person does and reads the change in main, the words the chat was handed and its runs.
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

#[test]
fn a_closed_chat_does_not_hear_its_former_work_land() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()), "the change landed");
    let told = d.told(Who::Task(chat));
    assert!(told.iter().all(|words| !words.starts_with(b"Your work")), "the closed chat heard: {told:?}");
    assert_eq!(d.runs(chat), 1);
}
