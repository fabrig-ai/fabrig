//! A chat offers its copy by the `land` exit; its landing is cancelled before it lands, and the chat that asked is
//! woken once and told it won't land.
//!
//! A port of `work/copies/ending.rs`'s `a_cancelled_change_wakes_the_chat_that_asked`. The port drops the news
//! class and the activity rows: it reads the words the woken run was handed and that main never got the file.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_cancelled_change_wakes_the_chat_that_asked() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "Fix the typo" });
    d.next(Who::Charter("chat"), Act::Rest); // the end wakes the chat
    d.run_until_quiet();
    d.hold_landings(true);
    let landing = d.accept_offer(chat, 1);
    d.run_until_quiet();
    d.cancel(landing);
    d.run_until_quiet();
    let line = format!("Your work won't land: task {landing}, `Fix the typo`, was cancelled (offer 1).");
    let told: Vec<_> =
        d.told(Who::Task(chat)).iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    assert_eq!(told.iter().filter(|words| **words == line).count(), 1, "one line told of the cancelling: {told:#?}");
    assert_eq!(d.runs(chat), 2, "the end woke the chat once");
    assert_eq!(d.file(b"main", b"docs.md"), None);
}
