//! A box person, who signed in with the box's identity, holds the owner role and links their forge account: a
//! change waits on the approvals page for their review, and leaves it once their review lands the change.
//!
//! A port of `approval_identity.rs`'s `a_box_persons_change_waits_under_needs_you_until_their_review_lands_it`.
//!
//! The port drops the rule's proposal by an agent (the owner sets the rule), the pull's size and another project's
//! party, who sees no row: the approvals document's own tests decide those.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, Role, deploy};

const FORGE: u16 = 1;

#[test]
fn a_box_persons_change_waits_in_needs_until_their_review_lands_it() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let person = d.sign_in_person("ada-at-the-box");
    d.give_role(person, Role::Owner);
    assert!(matches!(d.link_forge_account(person, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert!(d.require_an_owners_approval(), "the owner's rule is taken");
    assert!(d.approvals_awaited(person).is_empty(), "nothing waits for them yet");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let pull = d.pulls().last().expect("the change's pull").number;
    let waiting = d.approvals_awaited(person);
    let [row] = waiting.as_slice() else { panic!("one change waits for them: {waiting:?}") };
    assert_eq!((row.task, row.pull, row.required, row.counted, row.yours_counts), (change, pull, 1, 0, true));
    assert!(!d.task(change).done, "the change waits");
    d.approve(pull, ada);
    assert!(d.task(change).done, "their review landed the change: {:?}", d.task(change).phase);
    assert!(d.approvals_awaited(person).is_empty(), "the landed change leaves the page");
}
