//! Two changes wait for an owner's approval: the one approved lands while the other waits, and lands once approved.
//!
//! A port of `approval_identity.rs`'s `a_later_approved_change_lands_while_the_earlier_waits_outside_the_queue`.
//!
//! The port drops the restart, the change's queue row (its turn and first ready time) and the approvals watch:
//! what a person sees is which change is in main.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, deploy};

const FORGE: u16 = 1;

#[test]
fn a_later_approved_change_lands_while_the_earlier_waits() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert!(d.require_an_owners_approval(), "the owner's rule is taken");
    let earlier = d.work(&CHANGE, Ask::words("Earlier change").file("earlier", "edit"));
    d.run_until_quiet();
    let later = d.work(&CHANGE, Ask::words("Later change").file("later", "edit"));
    d.run_until_quiet();
    let pulls = d.pulls();
    let [first, second] = pulls.as_slice() else { panic!("two pulls: {pulls:?}") };
    d.approve(second.number, ada);
    assert!(d.task(later).done, "the approved change landed: {:?}", d.task(later).phase);
    assert_eq!(d.file(b"main", b"later").as_deref(), Some(b"edit".as_slice()));
    assert!(!d.task(earlier).done, "the earlier change still waits");
    assert_eq!(d.file(b"main", b"earlier"), None, "its file is not in main");
    d.approve(first.number, ada);
    assert!(d.task(earlier).done, "the earlier change landed once approved: {:?}", d.task(earlier).phase);
    assert_eq!(d.file(b"main", b"earlier").as_deref(), Some(b"edit".as_slice()));
}
