//! An open chat's first run is handed its person's question, once, as its opening.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn an_open_chat_opens_with_its_question() {
    let mut d = deploy();
    d.next(Who::Charter("chat"), Act::Wait);
    let chat = d.work(&CHAT, Ask::words("Which crate decides this?"));
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1);
    let told = d.told(Who::Task(chat));
    let asked = told.iter().filter(|words| String::from_utf8_lossy(words).contains("Which crate decides this?"));
    assert_eq!(asked.count(), 1, "the question is the opening, said once: {told:?}");
}
