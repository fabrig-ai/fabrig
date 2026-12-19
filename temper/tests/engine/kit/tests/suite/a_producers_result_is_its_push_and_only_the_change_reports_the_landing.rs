//! A producer's result says what it pushed; only the change, once its pull merges, reports a landing, and a
//! second read of it is the same.
//!
//! A port of `reviews.rs`'s `a_producers_result_is_a_push_while_gating_and_only_the_change_reports_a_landing` and
//! `a_landed_change_returns_the_same_result_on_two_party_reads`.
//!
//! The port drops the result's kind code and its typed parts: it reads the words of the producer's and the
//! change's results, as their pages show them.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_producers_result_is_its_push_and_only_the_change_reports_the_landing() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done");
    let producer = *d.children(change).first().expect("the change's producer");
    let push = d.task(producer).result.expect("the producer's result");
    let said = String::from_utf8_lossy(&push).to_ascii_lowercase();
    assert!(!said.contains("landed"), "a push is not a landing: {said}");
    assert!(said.contains("pushed"), "the producer reports its push: {said}");
    let result = d.task(change).result.expect("the change's result");
    let words = String::from_utf8_lossy(&result);
    let first = words.lines().next().expect("the change's first line");
    assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()), "the merge commit comes first: {words}");
    assert!(words.contains("Landed: pull request #1 merged into main as "), "the change reports it: {words}");
    assert_eq!(d.task(change).result.as_deref(), Some(&*result), "a second read is the same result");
    assert_eq!(d.task(producer).result.as_deref(), Some(&*push), "the producer's result is kept as it was");
    d.close();
}
