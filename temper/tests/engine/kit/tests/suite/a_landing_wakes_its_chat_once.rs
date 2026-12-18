//! A chat offers its copy by the `change` exit; when the change it started lands, the chat is woken once, and
//! is told so in one line naming the change and where it landed.
//!
//! A port of `work/copies/ending.rs`'s `a_landing_wakes_once_and_its_quiet_line_settles`. The port drops the
//! connector's holding slot, the fence that takes the line, the news class and the activity rows: it reads the
//! runs the chat had and the words they were handed.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_landing_wakes_its_chat_once() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1, "the offer wakes nothing");
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()), "the change landed");
    let prefix = format!("Your work landed: task {change}, `Add files`, into main at ");
    let told: Vec<_> =
        d.told(Who::Task(chat)).iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    let lines: Vec<_> = told.iter().filter(|words| words.starts_with(&prefix)).collect();
    assert_eq!(lines.len(), 1, "one line told of the landing: {told:#?}");
    assert!(lines[0].ends_with(" (offer 1)."), "{:?}", lines[0]);
    assert_eq!(d.runs(chat), 2, "the landing woke the chat once");
}
