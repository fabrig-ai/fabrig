//! A parked open chat hears its person's words in one new run, which replies in its turn; both replies are kept.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_persons_words_wake_a_parked_open_chat_once() {
    let mut d = deploy();
    d.next(Who::Charter("chat"), Act::Wait);
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    d.chat_replies(chat, "First reply");
    d.report_run(chat);
    d.next(Who::Charter("chat"), Act::Wait);
    d.tell(chat, "And one more thing");
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 2, "one wake");
    let told = d.told(Who::Task(chat));
    assert_eq!(told.iter().filter(|words| words.as_ref() == b"And one more thing").count(), 1, "{told:?}");
    d.chat_replies(chat, "Next reply");
    d.report_run(chat);
    assert_eq!(d.runs(chat), 2);
    assert_eq!(d.replies(chat).len(), 2);
    assert!(matches!(d.task(chat).phase, PhaseLine::Active(_)));
}
