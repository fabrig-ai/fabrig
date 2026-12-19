//! A change waits for an owner's approval; a forge user no person linked approves its pull and it still waits; the
//! owner then takes the approval out of their rule and the change lands.
//!
//! A port of `approval_identity.rs`'s `an_unknown_head_approval_waits_until_the_approval_requirement_is_removed`.
//!
//! The port drops the home file's rules, the unknown author's write grant and the change's panel: it reads the
//! pull, the change's page and the file in main.
use temper_engine_kit::{Ask, CHANGE, deploy_with};

#[test]
fn removing_the_owners_approval_requirement_lands_the_change_waiting_for_it() {
    let mut d = deploy_with(|limits| limits.forge_users = Some(8));
    let _bot = d.forgejo_user("bot", false);
    let stranger = d.forgejo_user("stranger", false);
    assert!(d.require_an_owners_approval(), "the owner's rule is taken");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let pull = d.pulls().last().expect("the change's pull").number;
    assert!(!d.task(change).done, "the change waits for the owner");
    d.approve(pull, stranger);
    assert!(d.pulls()[0].merged.is_none(), "an approval no person owns does not land it");
    assert_eq!(d.file(b"main", b"change.md"), None, "nothing landed");
    assert!(d.stop_requiring_an_owners_approval(), "the owner's rule without its approval is taken");
    d.run_until_quiet();
    assert!(d.pulls()[0].merged.is_some(), "with no approval asked the waiting change merged");
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", b"change.md").as_deref(), Some(b"words".as_slice()));
    d.close();
}
