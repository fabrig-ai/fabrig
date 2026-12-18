//! A change whose producer fails is held in the producer's words, the hold reaches the person's Needs you, and
//! releasing it makes a fresh producer, whose change lands.
//! A port of `producer_failure.rs`'s `a_failed_producers_words_reach_its_hold_and_its_requesters_reply` and
//! `a_failed_producer_holds_notifies_and_restarts_on_release`.
//!
//! The port drops the requester's reply to the failure (a chat turn), the goal as the requester, the reads the
//! ending waits for, and the replacement's charter, model and spec equalling the first's. It keeps what a
//! person sees: the hold with the producer's words (a stated reason, or the words for none), the need, and the
//! release that lands the change. An empty reason is the words a run that declares none gets.
use temper_engine_kit::{Act, Ask, CHANGE, NeedKind, Who, deploy};

#[test]
fn a_failed_producer_holds_and_reaches_its_persons_needs() {
    for (reason, words) in [
        ("out of turns", "out of turns"),
        ("missing cargo", "missing cargo"),
        ("", "Its run declared failure without a reason."),
    ] {
        let mut d = deploy();
        let change = d.work(&CHANGE, Ask::words("Fix the empty search state").file("search.md", "fixed"));
        d.next(Who::Task(change), Act::Fail(reason));
        d.run_until_quiet();
        let hold = d.task(change).hold.expect("the change is held");
        let shown = String::from_utf8_lossy(&hold);
        assert!(shown.contains(words), "the hold carries the producer's words: {shown}");
        let needs = d.needs();
        let need = needs.iter().find(|need| need.task == change).unwrap_or_else(|| panic!("no need: {needs:?}"));
        assert_eq!(need.kind, NeedKind::Escalation);
        assert_eq!(need.words, hold, "the need carries the hold's words");
        assert_eq!(d.file(b"main", b"search.md"), None, "nothing landed");
        d.release(change);
        d.run_until_quiet();
        let view = d.task(change);
        assert!(view.done, "the released change ended done: {:?}", view.result);
        assert_eq!(d.file(b"main", b"search.md").as_deref(), Some(b"fixed".as_slice()), "a fresh producer's file");
        d.close();
    }
}
