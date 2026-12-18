//! A chat's accepted change whose CI never reports is held once it has waited past the stall, its hold names the
//! check it waits for, and the hold reaches the person's Needs you; nothing lands.
//!
//! A port of the client world's `silent_ci_notifies_the_chat_and_shows_a_stall_with_a_release_action`: its engine
//! half. The page's drawing of the stall and its release action is a step test of the task page.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, NeedKind, Offer, Who, deploy};

#[test]
fn a_change_whose_ci_never_reports_holds_and_reaches_its_persons_needs() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Follow the silent check").file("silent.md", "waits"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Wait for CI" });
    d.next(Who::Charter("chat"), Act::Rest); // the change wakes the chat once it has news
    d.run_until_quiet();
    let expected = Offer { number: 1, way: b"change".as_slice().into(), title: b"Wait for CI".as_slice().into() };
    assert_eq!(d.offers(chat), [expected]);
    let change = d.accept_offer(chat, 1);
    d.run_until_ci_silent(change);
    d.run_until_quiet();
    assert_eq!(d.task(change).hold, None, "CI has not been silent past the stall yet");
    let limits = &d.world().env.limits.forge.change_policy;
    let past = limits.stall.saturating_add(limits.unknown_grace).saturating_add(Duration::from_secs(60));
    d.pass(past);
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Held { .. }), "the change is held: {:?}", view.phase);
    let hold = view.hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(
        words.contains("no progress") && words.contains("build: pending"),
        "the hold names the silent check: {words}"
    );
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task == change).unwrap_or_else(|| panic!("Needs you lacks it: {needs:?}"));
    assert_eq!(need.kind, NeedKind::Escalation);
    assert_eq!(need.words, hold, "the need carries the hold's words");
    assert!(!view.done, "a silent check never lands the change");
    assert_eq!(d.file(b"main", b"silent.md"), None, "nothing was merged");
}
