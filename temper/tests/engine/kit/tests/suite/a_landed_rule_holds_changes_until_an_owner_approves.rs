//! A home landing rule that asks one owner's approval holds each change until the linked owner approves its pull,
//! and a rule landed after it that asks none frees the next.
//! A port of `landing_file.rs`'s `a_landed_rule_holds_live_and_new_changes_until_approved`.
//!
//! The port drops the landing of the rule's file through a change with the owner's sign-off (the kit commits the
//! files to main), the change started before the rule and the panel's approval wait. It keeps what a person sees:
//! two changes wait on their pulls until the owner's approval and then land, and with the rule gone a third lands
//! on its own.
use temper_engine_kit::{Ask, CHANGE, D, LinkAccountAnswer, deploy};

const FORGE: u16 = 1;
const RULE: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = true\nup_to_date = true\n\
    gates = [{ number = 1, blocking = true, freshness = 'clean' }]\n\
    approvals = [{ role = 0, people = 1, freshness = 'clean' }]\n";
const STOCK: &[u8] = b"[landing]\nby = 'queue'\n";

/// A change that waits for the owner's approval of its pull, which it then lands on.
fn lands_on_approval(d: &mut D, words: &str, path: &str, user: u64) {
    let change = d.work(&CHANGE, Ask::words(words).file(path, "edit"));
    d.run_until_quiet();
    assert!(!d.task(change).done, "{words} waits for the owner");
    assert_eq!(d.file(b"main", path.as_bytes()), None, "{words} is not in main");
    let pull = d.pulls().last().expect("the change's pull").number;
    d.approve(pull, user);
    assert!(d.task(change).done, "{words} landed on the approval: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", path.as_bytes()).as_deref(), Some(b"edit".as_slice()));
}

#[test]
fn a_landed_rule_holds_changes_until_an_owner_approves() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    d.add_way(&[(b".temper/landing.toml", RULE)]);
    lands_on_approval(&mut d, "First change", "first", ada);
    lands_on_approval(&mut d, "Second change", "second", ada);
    d.add_way(&[(b".temper/landing.toml", STOCK)]);
    let third = d.work(&CHANGE, Ask::words("Back to stock").file("third", "edit"));
    d.run_until_quiet();
    assert!(d.task(third).done, "with the rule gone the change lands on its own");
    d.close();
}
