//! A change that lands an edit of a charter's document reaches the next run's brief: the document is read at
//! main's head each time.
//!
//! A port of `documents.rs`'s `a_landed_change_to_the_document_reaches_the_next_run`. The port drops the parked
//! run woken by words: the next run is the producer of a second change (the runs of the charter, told from the first on), and the section's commit text and kind are
//! not read.
use temper_engine_kit::{Ask, CHANGE, Who, deploy};

const GUIDE: &str = "# Guide\nKeep the rules whole.\n";
const CHANGED: &str = "# Guide\nRun the document stories before pushing.\n";

#[test]
fn a_landed_change_to_the_document_reaches_the_next_run() {
    let mut d = deploy();
    d.push(b"main", "AGENTS.md", GUIDE);
    d.charter_documents("implementer", &[("org/repo", "AGENTS.md", None)]);
    let edit = d.work(&CHANGE, Ask::words("Change the guide").file("AGENTS.md", CHANGED));
    d.run_until_quiet();
    assert!(d.task(edit).done, "the edit landed: {:?}", d.task(edit).result);
    assert_eq!(d.file(b"main", b"AGENTS.md").as_deref(), Some(CHANGED.as_bytes()));
    let first = d.told(Who::Charter("implementer"));
    assert!(first.iter().any(|words| words.ends_with(GUIDE.as_bytes())), "the first run is told the guide: {first:?}");
    let next = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_quiet();
    assert!(d.task(next).done, "the next change ended done: {:?}", d.task(next).result);
    let told = d.told(Who::Charter("implementer"));
    let later = &told[first.len()..];
    assert!(later.iter().any(|words| words.ends_with(CHANGED.as_bytes())), "the next run is told the edit: {later:?}");
    assert!(!later.iter().any(|words| words.ends_with(GUIDE.as_bytes())), "and not the old guide: {later:?}");
}
