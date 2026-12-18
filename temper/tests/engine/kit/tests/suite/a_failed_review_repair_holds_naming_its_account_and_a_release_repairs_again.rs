//! A repair that a review asked for and that fails, or ends with no change, holds its change in its own words;
//! released, the change asks for a fresh repair and lands.
//! A port of `reviews.rs`'s `a_failed_review_repair_names_its_task_account_and_release`.
//!
//! The port drops the landing member's checkout, the repair count and the merge count: it reads the hold's
//! words (a reason, the words for none, or the words for a repair that ended with no change), the fresh repair
//! among the change's tasks, and the file in main.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_failed_review_repair_holds_naming_its_account_and_a_release_repairs_again() {
    for (act, account) in [
        (Act::Fail("cannot preserve both lines"), "cannot preserve both lines"),
        (Act::Fail(""), "Its run declared failure without a reason."),
        (Act::NoChange(""), "gave no account"),
    ] {
        let mut d = deploy();
        d.next(Who::Charter("reviewer"), Act::Verdict { pass: false, words: "keep both lines" });
        d.next(Who::Charter("implementer"), Act::Deliver(vec![("lines.md", "one")]));
        d.next(Who::Charter("implementer"), act);
        let change = d.work(&CHANGE, Ask::words("Keep both lines"));
        d.run_until_quiet();
        let [_producer, _review, repair] = d.children(change)[..] else {
            panic!("a producer, a review and its repair: {:?}", d.children(change))
        };
        let hold = d.task(change).hold.expect("the change is held");
        let words = String::from_utf8_lossy(&hold);
        for said in [
            format!("its repair, task {repair}"),
            account.into(),
            "release this change to ask for a fresh repair".into(),
        ] {
            assert!(words.contains(&said), "the hold lacks {said:?}: {words}");
        }
        assert_eq!(d.file(b"main", b"lines.md"), None, "nothing landed");
        d.release(change);
        d.run_until_quiet();
        assert!(d.children(change).iter().any(|task| *task > repair), "the release asked for a fresh repair");
        let view = d.task(change);
        assert!(view.done && view.hold.is_none(), "the change landed: {view:?}");
        assert_eq!(d.file(b"main", b"lines.md").as_deref(), Some(b"one".as_slice()));
        d.close();
    }
}
