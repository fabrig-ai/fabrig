//! An owner links their Forgejo account through the pages' requests, and a change then lands on their approval.
//!
//! A port of `person_links.rs`'s `an_owner_links_through_the_requests_and_their_approval_counts`, and of the routing's
//! `the_wire_link_through_forgejo_makes_the_owner_eligible_to_approve`: once linked, the owner can fulfill a rule that
//! asks for one, and the change waits for the linked user's approval of its pull.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, deploy};

const FORGE: u16 = 1;

#[test]
fn an_owner_links_their_forgejo_account_and_their_approval_of_a_change_then_counts() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(d.require_an_owners_approval(), "the owner's rule is taken");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    d.approve(pull.number, ada);
    assert!(d.pulls()[0].merged.is_none(), "before the link the approval does not count: {:?}", d.task(change).phase);
    assert_eq!(
        d.link_forge_account(owner, FORGE, ada),
        LinkAccountAnswer::Linked {
            forge: FORGE,
            user: ada,
            login: b"ada".as_slice().into(),
            host: b"forgejo.test".as_slice().into(),
            was: None,
            from: None,
        }
    );
    assert_eq!(d.linked(FORGE), [(owner.party, ada)]);
    d.approve(pull.number, ada);
    assert!(d.pulls()[0].merged.is_some(), "the linked owner's approval counted");
    assert!(d.task(change).done, "the change ended done");
}
