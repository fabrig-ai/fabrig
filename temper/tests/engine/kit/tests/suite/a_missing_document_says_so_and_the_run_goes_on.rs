//! A charter's document that is not there is told in the run's brief, and the run goes on: a missing file, a
//! repository that is not adopted, and, once the file exists, a heading it lacks.
//!
//! A port of `documents.rs`'s `a_missing_document_says_so_and_the_run_goes_on`. The port drops the section titles
//! and main's head commit text, and the check that the run's phase is running: the change lands. How each
//! missing part is worded is the forge step's (`brief_document.rs`).
use temper_engine_kit::{Ask, CHANGE, Who, deploy};

#[test]
fn a_missing_document_says_so_and_the_run_goes_on() {
    let mut d = deploy();
    d.charter_documents("implementer", &[("org/repo", "MISSING.md", Some("Rules")), ("org/other", "AGENTS.md", None)]);
    let first = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_quiet();
    assert!(d.task(first).done, "the run went on and the change landed: {:?}", d.task(first).result);
    let told = d.told(Who::Charter("implementer"));
    let has =
        |told: &[Box<[u8]>], words: &[u8]| told.iter().any(|text| text.windows(words.len()).any(|at| at == words));
    assert!(has(&told, b"No file MISSING.md in org/repo"), "the missing file is told: {told:?}");
    assert!(has(&told, b"Repository org/other on forge.example is not adopted."), "and the repository: {told:?}");
    d.push(b"main", "MISSING.md", "# Guide\nNo rules heading here.\n");
    let next = d.work(&CHANGE, Ask::words("Add another file").file("second.md", "two"));
    d.run_until_quiet();
    assert!(d.task(next).done, "the next run went on too: {:?}", d.task(next).result);
    let told = d.told(Who::Charter("implementer"));
    assert!(has(&told, b"No heading \"Rules\" in MISSING.md"), "the missing heading is told: {told:?}");
}
