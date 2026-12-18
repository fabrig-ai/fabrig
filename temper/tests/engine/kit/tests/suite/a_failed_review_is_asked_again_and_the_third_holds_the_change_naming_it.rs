//! A review that fails is asked again at the same head, the retry naming the failure; the third failure holds
//! the change in the last failure's words, and the hold reaches the person's Needs you.
//! A port of `reviews.rs`'s `a_failed_review_is_asked_again_at_the_same_head`,
//! `a_reviews_retry_says_it_is_asked_again_naming_the_failure` and `a_third_failed_review_holds_the_change_naming_it`.
//!
//! The port drops the gate's failure counts, the pinned head and gate number of each retry's spec, the requester's
//! inbox, and the count of merges: it reads the words each review was told, the hold's words and Needs you, and
//! that no fourth review is asked and nothing landed.
use temper_engine_kit::{Act, Ask, CHANGE, NeedKind, Who, deploy};

fn read(told: &[Box<[u8]>], words: &str) -> bool {
    told.iter().any(|one| one.windows(words.len()).any(|part| part == words.as_bytes()))
}

#[test]
fn a_failed_review_is_asked_again_and_the_third_holds_the_change_naming_it() {
    let mut d = deploy();
    for reason in ["cannot read the pull", "cannot judge the second review", "cannot judge the third review"] {
        d.next(Who::Charter("reviewer"), Act::Fail(reason));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.run_until_quiet();
    let told = d.told(Who::Charter("reviewer"));
    assert!(read(&told, "Retry at the same head. The last review failed: cannot read the pull\n"));
    assert!(read(&told, "Retry at the same head. The last review failed: cannot judge the second review\n"));
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    for said in [
        "No verdict was recorded after 3 attempts.",
        "cannot judge the third review",
        "Release to request a fresh review of this commit.",
    ] {
        assert!(words.contains(said), "the hold lacks {said:?}: {words}");
    }
    let [_producer, _first, _second, _third] = d.children(change)[..] else {
        panic!("a producer and three reviews: {:?}", d.children(change))
    };
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task == change).unwrap_or_else(|| panic!("no need: {needs:?}"));
    assert_eq!((need.kind, &need.words), (NeedKind::Escalation, &hold));
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
    assert!(d.pulls().iter().all(|pull| pull.merged.is_none()), "no pull merged");
}
