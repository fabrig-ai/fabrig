//! A chat's accepted change goes red on CI and holds; the chat is told the hold, and is not told its work ended.
//!
//! A port of `work/copies/ending.rs`'s `red_ci_holds_the_change_without_an_end_line`. The port drops the activity
//! rows, the news classes and the change's ending row: it reads the hold on the change's page, the words the chat
//! was handed and the runs it had.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_red_change_holds_without_an_end_line_to_its_chat() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.next(Who::Charter("chat"), Act::Rest); // the change wakes the chat once it has news
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.ci_fails(change, 1);
    d.next(Who::Task(change), Act::Deliver(vec![("docs.md", "fixed")]));
    d.next(Who::Task(change), Act::Fail("no repair found"));
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("red CI holds the change");
    let hold = String::from_utf8_lossy(&hold).into_owned();
    let told: Vec<_> =
        d.told(Who::Task(chat)).iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    assert!(told.iter().all(|words| !words.starts_with("Your work")), "no end line: {told:#?}");
    assert!(hold.contains("no repair found"), "the hold names the failed repair: {hold}");
    assert!(told.iter().any(|words| words.contains("no repair found")), "the chat was told the hold: {told:#?}");
    assert_eq!(d.runs(chat), 2, "the hold woke the chat once, and no end line did");
}
