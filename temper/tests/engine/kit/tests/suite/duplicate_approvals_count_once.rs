//! A rule that asks two owners' approvals is not fulfilled by one owner approving twice; a second owner's does.
//!
//! A port of `approval_identity.rs`'s `duplicate_approvals_count_once`.
//!
//! The port drops the stock seeding of a member role and the two-member rule: the second person is a box person
//! the owner gives the owner role, and the rule asks two owners.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, Role, deploy_with};

const FORGE: u16 = 1;

#[test]
fn duplicate_approvals_count_once() {
    let mut d = deploy_with(|limits| limits.forge_users = Some(8));
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    let bob = d.forgejo_user("bob", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    let second = d.sign_in_person("bob");
    d.give_role(second, Role::Owner);
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert!(matches!(d.link_forge_account(second, FORGE, bob), LinkAccountAnswer::Linked { .. }));
    assert!(d.require_approvals(0, 2), "two owners' approvals can be fulfilled");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let pull = d.pulls().last().expect("the change's pull").number;
    for _ in 0..2 {
        d.approve(pull, ada);
        assert!(d.pulls()[0].merged.is_none(), "one owner approving twice is one approval");
    }
    d.approve(pull, bob);
    assert!(d.pulls()[0].merged.is_some(), "a second distinct owner fulfills the rule");
    assert!(d.task(change).done, "the change ended done");
}
