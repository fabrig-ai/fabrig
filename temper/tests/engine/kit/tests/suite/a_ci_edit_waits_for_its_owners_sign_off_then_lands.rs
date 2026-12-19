//! A change that edits `.temper/ci.toml` waits for its owner's sign-off: the owner is asked in Needs you, and the
//! change lands once they sign. A reviewer's request for changes on the waiting pull repairs the change, and the
//! ask for the repaired head replaces the unanswered one.
//! A port of `owner_ask.rs`'s `a_queued_ci_edit_lands_with_the_owner_who_approved_its_ask` and
//! `a_repaired_head_replaces_the_unanswered_ask`.
//!
//! The port drops the project's own role without a person executor, the wait rows' order, the held merge call, and
//! the repair's exact review gates: it keeps what a person sees. The ask names the file and the pull, the pull is
//! open and main without the file until the owner signs (nothing merges while the ask is open, which the file and
//! the open pull say as well as the merge count did), then the change ended done with the file in main, its pull
//! merged and its page naming the owner who signed; and the ask the owner left unanswered is cancelled once the head is repaired.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, NeedKind, deploy};

const CI: &str = ".temper/ci.toml";
const EDIT: &str = "format = 1\n# Keep the landing gates.\n";
const FORGE: u16 = 1;

#[test]
fn a_ci_edit_waits_for_its_owners_sign_off_then_lands() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Small fix").file(CI, EDIT));
    d.run_until_quiet();
    let needs = d.needs();
    let [ask] = needs.as_slice() else { panic!("one ask in Needs you: {needs:?}") };
    assert_eq!(ask.kind, NeedKind::Card);
    let words = String::from_utf8_lossy(&ask.words);
    assert!(words.starts_with("Approve this change's landing as an owner?"), "{words}");
    assert!(words.contains(CI) && words.contains("pull request #1"), "the ask names the file and the pull: {words}");
    assert!(!d.task(change).done, "the change waits for the owner");
    assert_eq!(d.file(b"main", CI.as_bytes()), None, "the file is not in main");
    assert!(d.pulls()[0].merged.is_none(), "the pull is open");
    assert!(d.signed(change).is_empty(), "no one has signed");
    let owner = d.owner();
    d.sign_off(owner, ask).expect("the owner signs off");
    assert!(d.task(change).done, "the change landed on the owner's sign-off: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", CI.as_bytes()).as_deref(), Some(EDIT.as_bytes()));
    assert!(d.pulls()[0].merged.is_some(), "the pull is merged");
    assert_eq!(
        d.signed(change),
        [format!("person {}", owner.party)],
        "the page names the owner who signed, kept once it landed"
    );
    assert!(d.needs().is_empty(), "nothing is left for the owner");
    d.close();
}

#[test]
fn a_repaired_head_replaces_the_unanswered_ask() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    let change = d.work(&CHANGE, Ask::words("Small fix").file(CI, EDIT));
    d.run_until_quiet();
    let needs = d.needs();
    let [first] = needs.as_slice() else { panic!("one ask in Needs you: {needs:?}") };
    d.request_changes(d.pulls()[0].number, ada, "Please revise.");
    let needs = d.needs();
    let [renewed] = needs.as_slice() else { panic!("one ask after the repair: {needs:?}") };
    assert_ne!(renewed.task, first.task, "the repaired head is asked anew");
    assert!(!d.task(change).done, "the change still waits");
    let old = d.task(first.task);
    assert!(!old.done && old.result.is_some(), "the first ask was cancelled: {old:?}");
    assert!(d.sign_off(owner, first).is_err(), "the first ask can no longer be answered");
    d.sign_off(owner, renewed).expect("the owner signs off the renewed ask");
    assert!(d.task(change).done, "the change landed on the new ask: {:?}", d.task(change).phase);
    d.close();
}
