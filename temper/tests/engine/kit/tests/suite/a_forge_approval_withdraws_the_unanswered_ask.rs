//! An owner whose forge account is linked approves the pull on the forge while their sign-off ask is unanswered:
//! the change lands, and the ask is withdrawn.
//! A port of `owner_ask.rs`'s `a_forge_approval_withdraws_the_unanswered_owner_ask`.
//!
//! The port drops the signer rows of the change (what a page shows is its ending) and the ask's exact reason:
//! the ask is cancelled, no longer in Needs you, and answering it later is refused.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, deploy};

const FORGE: u16 = 1;
const CI: &str = ".temper/ci.toml";

#[test]
fn a_forge_approval_withdraws_the_unanswered_ask() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    let change = d.work(&CHANGE, Ask::words("Small fix").file(CI, "format = 1\n"));
    d.run_until_quiet();
    let needs = d.needs();
    let [ask] = needs.as_slice() else { panic!("one ask in Needs you: {needs:?}") };
    assert!(!d.task(change).done, "the change waits for the owner");
    d.approve(d.pulls()[0].number, ada);
    assert!(d.task(change).done, "the owner's approval on the forge landed the change: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", CI.as_bytes()).as_deref(), Some(b"format = 1\n".as_slice()));
    let withdrawn = d.task(ask.task);
    assert!(!withdrawn.done && withdrawn.result.is_some(), "the ask was cancelled: {withdrawn:?}");
    assert!(d.needs().is_empty(), "the withdrawn ask has left Needs you");
    assert!(d.sign_off(owner, ask).is_err(), "a late answer is refused");
    d.close();
}
