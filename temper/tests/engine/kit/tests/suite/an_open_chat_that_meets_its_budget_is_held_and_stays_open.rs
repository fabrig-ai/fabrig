//! An open chat whose budget cannot fund its run is held, saying so, and stays open as time passes: it is not
//! ended, and no run is wasted on it.
//!
//! The original (`open_chat.rs`) meets the reasoning bound by a run's report; the kit has no word for a run's
//! bound, so the story meets the budget, which holds a chat the same way.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, Budgets, CHAT, Duration, deploy};

#[test]
fn an_open_chat_that_meets_its_budget_is_held_and_stays_open() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let chat = d.work(&CHAT, Ask::words("Hello").budget(1));
    d.run_until_quiet();
    d.pass(Duration::from_secs(24 * 60 * 60));
    let view = d.task(chat);
    assert!(matches!(view.phase, PhaseLine::Held { .. }), "the chat is held: {:?}", view.phase);
    assert!(view.hold.is_some(), "the hold says why");
    assert_eq!(view.result, None, "the chat is not ended");
    assert_eq!(d.runs(chat), 0, "no run was made for it");
}
