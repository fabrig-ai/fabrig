//! A landing rule that asks neither CI nor an update lands a change at the head it was pushed, though its CI
//! has not answered and main has moved on.
//! A port of `light_rules.rs`'s `a_change_under_rules_asking_neither_merges_at_its_head`.
//!
//! The port drops the writes the forge was sent and the delegates' rows. It keeps what a person sees: the pull
//! keeps the producer's head and is merged, no run but the producer's and the reviewer's ran, and main has the
//! change's file beside the owner's.
use temper_engine_kit::{Ask, deploy};

/// A project's ways that ask neither CI nor an update by their own, beside the landing file's rule.
const WAYS: &[u8] = b"offer = ['coordinate']\ndefault = 'coordinate'\n[defaults]\n\
    landing = { base = { ci = false, up_to_date = false, approvals = [] }, \
    held = { ci = false, up_to_date = false, approvals = [] } }\n";
const NEITHER: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = false\nup_to_date = false\npull_request = true\n";

#[test]
fn a_change_under_rules_asking_neither_merges_at_its_head() {
    let mut d = deploy();
    d.add_way(&[(b".temper/landing.toml", NEITHER)]);
    let way = d.add_rules(WAYS);
    let change = d.work(&way, Ask::words("Add a file").file("file", "the change"));
    d.ci_queued(change);
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    let opened = d.pulls()[0].commit;
    d.push(b"main", "owner.md", "beside");
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done, "the change ended done with its CI unanswered: {:?}", view.phase);
    let pull = &d.pulls()[0];
    assert_eq!(pull.commit, opened, "the pull kept the producer's head: main was not merged into it");
    assert!(pull.merged.is_some(), "the pull is merged");
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "its file landed");
    assert_eq!(d.file(b"main", b"owner.md").as_deref(), Some(b"beside".as_slice()), "beside the owner's");
    let ran: usize = d.children(change).into_iter().map(|kid| d.runs(kid)).sum();
    assert_eq!(ran, 2, "only its producer and reviewer ran");
    d.close();
}
