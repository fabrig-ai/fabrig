//! A chat's accepted change holds when its producer fails; the hold's words reach the chat that asked for the
//! change, and the change's page.
//!
//! A port of `held_change.rs`'s `a_chat_tells_its_person_why_its_change_holds_before_waiting`. The port drops the
//! chat's reply and its turn (the scripted wording proves nothing of the product) and the inbox bounds the original
//! tightened: it reads the hold on the change's page and what the chat was told.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const REASON: &str = "the repository has no search UI; no files changed";

#[test]
fn a_chat_tells_its_person_why_its_change_holds() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix widget's empty search state"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the empty search state" });
    d.next(Who::Charter("chat"), Act::Rest); // the change wakes the chat once it has news
    d.run_until_quiet();
    d.next(Who::Charter("implementer"), Act::Fail(REASON));
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    assert!(String::from_utf8_lossy(&hold).contains(REASON), "the hold names the failure: {hold:?}");
    let told = d.told(Who::Task(chat));
    assert!(told.iter().any(|words| words.as_ref() == REASON.as_bytes()), "the chat was told why: {told:?}");
}
