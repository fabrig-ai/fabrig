//! The gallery's docs-fast-lane defaults skip CI for a change that touches only documentation, and wait for it on
//! any other change.
//!
//! A port of `gallery/rules.rs`'s `docs_fast_lane_checks_only_the_source_change`. The port drops the rule's own
//! reading, the floor review counts, the change rows' CI status and the drawn-path comparison (the world's
//! `gallery` tests keep it). It keeps what a person sees: with CI queued for a runner, the docs change lands, and
//! the source change waits until CI passes at its head.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_docs_fast_lane_lands_docs_without_ci_and_a_source_change_when_ci_passes() {
    let mut d = deploy();
    d.add_gallery(&["docs-fast-lane"]);
    let docs = d.work(&CHANGE, Ask::words("Improve the guide").file("docs/guide.md", "A better guide.\n"));
    d.ci_queued(docs);
    d.run_until_quiet();
    assert!(d.task(docs).done, "the docs change lands without CI: {:?}", d.task(docs).phase);
    assert_eq!(d.file(b"main", b"docs/guide.md").as_deref(), Some(b"A better guide.\n".as_slice()));

    let source = d.work(&CHANGE, Ask::words("Improve the example").file("src/lib.rs", "A better example.\n"));
    d.ci_queued(source);
    d.run_until_quiet();
    assert!(!d.task(source).done, "the source change waits for CI: {:?}", d.task(source).phase);
    assert_eq!(d.file(b"main", b"src/lib.rs"), None);
    d.ci_green(source);
    d.run_until_quiet();
    assert!(d.task(source).done, "CI passed and the source change landed: {:?}", d.task(source).phase);
    assert_eq!(d.file(b"main", b"src/lib.rs").as_deref(), Some(b"A better example.\n".as_slice()));
    d.close();
}
