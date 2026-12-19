//! A change of two kibibytes is briefed to its producer whole and opens its pull with the same words, and the
//! pull lands in main.
//!
//! A port of `change_tool.rs`'s `a_coordinators_two_kib_change_lands_with_its_words_whole_in_the_producers_brief`.
//! The port drops the coordinator that made the change by its tool, the spec bound the world gave it and the
//! change's registered row (its hot row and body): the stock `change` way is started with the words, and the
//! story reads what the producer was told, the pull the forge shows and the file in main. That the brief keeps
//! words whole within its bound is a step test
//! (`a_producer_is_told_the_change_task_lands_what_it_delivers_when_its_bound_has_room`).
use temper_engine_kit::{Ask, CHANGE, Who, deploy_with};

#[test]
fn a_long_change_reaches_its_producer_and_its_pull_whole() {
    let mut words = "Export CSV\n".to_owned();
    words.push_str(&"x".repeat(2048 - words.len()));
    let mut d = deploy_with(|limits| limits.forge_body_bytes = Some(4096));
    let change = d.work(&CHANGE, Ask::words(&words).file("export.csv", "rows"));
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done, "the change ended done: {view:?}");
    let told = d.told(Who::Charter("implementer"));
    assert!(
        told.iter().any(|brief| brief.windows(words.len()).any(|part| part == words.as_bytes())),
        "the producer's brief"
    );
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert_eq!(d.pull_body(pull.number).as_ref(), words.as_bytes(), "the pull carries the words whole");
    assert!(pull.merged.is_some(), "the pull merged");
    assert_eq!(d.file(b"main", b"export.csv").as_deref(), Some(b"rows".as_slice()));
}
