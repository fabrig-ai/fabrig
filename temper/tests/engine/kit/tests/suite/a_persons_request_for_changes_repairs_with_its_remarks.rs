//! A linked owner's request for changes on a waiting change's pull makes the change repair, and the repaired head
//! waits for their approval again.
//!
//! A port of `approval_identity.rs`'s `a_persons_request_for_changes_repairs_with_its_remarks`.
//!
//! The port drops the inline remark (the fake forge cannot write one) and the quoted review in the repair's brief,
//! which `temper-engine-domain-forge`'s `a_requests_section_quotes_only_the_reviewed_heads_body_and_line_remark`,
//! `a_request_without_remarks_ends_with_an_explicit_marker` and `a_requests_section_refuses_a_moved_change_head`
//! decide, and the request at the repair bound, which `temper-engine-domain-forge-change`'s
//! `a_persons_request_in_first_repairs_with_its_reviewed_head` decides.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, deploy};

const FORGE: u16 = 1;

#[test]
fn a_persons_request_for_changes_repairs_with_its_remarks() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert!(d.require_an_owners_approval(), "the owner's rule is taken");
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let pull = d.pulls().last().expect("the change's pull").number;
    let head = d.pulls()[0].commit;
    assert_eq!(d.repair_words(change), None, "nothing is repaired before the request");
    d.request_changes(pull, ada, "Please repair the edge.");
    let words = d.repair_words(change).expect("the request asked a repair");
    let words = String::from_utf8_lossy(&words);
    assert!(words.starts_with("Repair a person's request for changes"), "{words}");
    assert_eq!(d.file(b"main", format!("kit/{change}.fix").as_bytes()), None, "the repair is not in main yet");
    assert_ne!(d.pulls()[0].commit, head, "the repair pushed a new head");
    assert!(!d.task(change).done, "the repaired head waits for the owner's approval again");
    d.approve(pull, ada);
    assert!(d.task(change).done, "the approval of the repaired head landed it: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", format!("kit/{change}.fix").as_bytes()).as_deref(), Some(b"fixed".as_slice()));
}
