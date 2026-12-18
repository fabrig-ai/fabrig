//! A change whose producer's question is still up lands nothing; its answer lets it land.
//!
//! A port of `questions.rs`'s `the_change_merges_nothing_while_its_question_is_up`. The port drops the producer's
//! pushed branch and finished run, which the kit's producer does only once answered, and the merge count: it
//! reads main and the pulls.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn the_change_lands_nothing_while_its_question_is_up() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Ask("May I add the file?"));
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"added.md"), None, "main lacks the file while the question is up");
    assert_eq!(d.pulls(), [], "no pull is open");
    assert!(!d.task(change).done, "the change waits");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    d.answer(need, "Yes");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the answer lets it land");
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
}
