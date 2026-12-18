//! Under a landing rule that asks neither CI nor an update, a conflict with main goes to a resolution run at once,
//! and a conflict past the resolution allowance holds the change in words that say so.
//! A port of `light_rules.rs`'s `a_conflict_under_rules_asking_neither_delegates_resolution` and
//! `a_conflict_under_rules_asking_neither_says_why_it_holds`.
//!
//! The port drops the resolution's base, the counts of updates, repairs and resolutions, and the forge's
//! mergeability reads. It keeps what a person sees: a run resolves the conflict and the change lands with its
//! file; with no allowance the change is held, its words name the spent allowance and the release that goes on,
//! and nothing lands.
use temper_engine_kit::{Ask, D, deploy_with};

/// A project's ways that ask neither CI nor an update by their own, beside the landing file's rule.
const WAYS: &[u8] = b"offer = ['coordinate']\ndefault = 'coordinate'\n[defaults]\n\
    landing = { base = { ci = false, up_to_date = false, approvals = [] }, \
    held = { ci = false, up_to_date = false, approvals = [] } }\n";
const NEITHER: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = false\nup_to_date = false\npull_request = true\n";

/// A change whose file conflicts with the owner's push to main, under the rule, once its pull is open.
fn conflicted(resolutions: Option<u32>) -> (D, u64) {
    let mut d = deploy_with(|limits| {
        limits.merge_kind = false;
        limits.resolutions = resolutions;
    });
    d.add_way(&[(b".temper/landing.toml", NEITHER)]);
    let way = d.add_rules(WAYS);
    let change = d.work(&way, Ask::words("Add a file").file("file", "the change"));
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.push(b"main", "file", "the owner");
    d.run_until_quiet();
    (d, change)
}

#[test]
fn a_conflict_under_them_is_resolved() {
    let (mut d, change) = conflicted(None);
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the change".as_slice()), "the resolution kept its file");
    let kids = d.children(change);
    let builds: Vec<_> =
        kids.iter().copied().filter(|kid| d.task(*kid).agent.as_deref() == Some(b"implementer".as_slice())).collect();
    let runs: Vec<_> = builds.into_iter().map(|kid| d.runs(kid)).collect();
    assert_eq!(runs, [1, 1], "the producer's run and one run that resolved the conflict: {kids:?}");
    d.close();
}

#[test]
fn a_conflict_past_the_allowance_says_why_it_held() {
    let (mut d, change) = conflicted(Some(0));
    assert!(!d.task(change).done);
    let hold = d.task(change).hold.expect("the change is held");
    let shown = String::from_utf8_lossy(&hold);
    assert!(shown.contains("its conflict resolution allowance is spent"), "the hold says why: {shown}");
    assert!(shown.contains("0 of 0 taken"), "and how much was taken: {shown}");
    assert!(shown.contains(&format!("task release {change} --hold")), "and how to go on: {shown}");
    assert!(!shown.contains("landing rule"), "no landing-rule exception: {shown}");
    assert_eq!(d.file(b"main", b"file").as_deref(), Some(b"the owner".as_slice()), "nothing landed");
    d.close();
}
