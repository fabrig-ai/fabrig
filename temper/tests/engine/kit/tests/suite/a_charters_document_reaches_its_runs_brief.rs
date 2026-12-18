//! A charter that names documents briefs each of its runs with them: a whole file, and a heading's part alone.
//!
//! A port of `documents.rs`'s `a_charters_document_reaches_its_runs_brief_at_the_branch_head`,
//! `a_documents_heading_gives_its_part_alone`, `a_proposed_charter_document_reaches_a_later_runs_brief` and
//! `applied_charter_documents_keep_null_and_named_headings`. The port drops the section's kind and title and the
//! commit text of main's head, the proposal and its acceptance, and the settings file's wire forms: the owner sets
//! the charter's documents and the producer is told them. A heading's bounds are the forge step's
//! (`brief_document.rs`'s `a_heading_takes_its_part_to_the_next_heading_of_its_level`), a heading's file form the
//! client tools' (`settings.rs`'s `a_settings_file_charter_names_documents`).
use temper_engine_kit::{Ask, CHANGE, Who, deploy};

const GUIDE: &str =
    "# Guide\nKeep the rules whole.\n## Rules\nRun the focused tests.\n## Other\nAsk about boundaries.\n";

#[test]
fn a_charters_document_reaches_its_runs_brief() {
    let mut d = deploy();
    d.push(b"main", "AGENTS.md", GUIDE);
    d.charter_documents("implementer", &[("org/repo", "AGENTS.md", None), ("org/repo", "AGENTS.md", Some("Rules"))]);
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    let told = d.told(Who::Charter("implementer"));
    assert!(
        told.iter().any(|words| words.ends_with(GUIDE.as_bytes())),
        "the producer is told the whole file: {told:?}"
    );
    let part = b"## Rules\nRun the focused tests.\n";
    assert!(told.iter().any(|words| words.ends_with(part)), "and the Rules part alone: {told:?}");
}
