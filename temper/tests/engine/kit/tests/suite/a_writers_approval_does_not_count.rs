//! A change that waits for an owner's approval is not landed by the approval of a forge user who can write to the
//! repository, once or repeated, but whom no person linked.
//!
//! A port of `approval_identity.rs`'s `stock_approval_lands` helper (users that cannot count, then the known
//! member's approval that does).
//!
//! The port drops the restart between the approvals (the kit does not restart) and the other roles of the stock
//! seeding. The bot itself cannot approve the pull it opened, as the forge has it, so a writer here is a user
//! with the write grant. `writer_identity_is_ineligible` stays: the settings step decides that refusal.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, deploy_with};

const FORGE: u16 = 1;

#[test]
fn a_writers_approval_does_not_count() {
    let mut d = deploy_with(|limits| limits.forge_users = Some(8));
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    let writer = d.forgejo_user("writer", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert!(d.require_an_owners_approval(), "the owner's rule is taken");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let pull = d.pulls().last().expect("the change's pull").number;
    for user in [writer, writer] {
        d.approve(pull, user);
        assert!(d.pulls()[0].merged.is_none(), "user {user} does not count: {:?}", d.task(change).phase);
    }
    d.approve(pull, ada);
    assert!(d.pulls()[0].merged.is_some(), "the linked owner's approval counted");
    assert!(d.task(change).done, "the change ended done");
}
