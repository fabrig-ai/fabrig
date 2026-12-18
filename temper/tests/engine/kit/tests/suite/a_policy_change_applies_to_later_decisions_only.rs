//! A change of the owner's role applies to the chats started after it: the earlier chat keeps what it was given.
//! A port of `root_routes.rs`'s `a_policy_change_applies_to_later_decisions_only`. The port drops the replay across
//! a restart and the role's tools: it changes what the owner may spend on a task.
use temper_engine_kit::{Ask, Budgets, CHAT, deploy};

#[test]
fn a_policy_change_applies_to_later_decisions_only() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let first = d.work(&CHAT, Ask::words("First"));
    let given = d.task(first).budget;
    let spend = d.limit_owner_spend(given / 2);
    assert!(spend >= given, "the owner could spend what the first chat was given");
    let later = d.work(&CHAT, Ask::words("Later"));
    assert_eq!(d.task(first).budget, given, "the earlier chat keeps its grant");
    assert_eq!(d.task(later).budget, given / 2, "the later chat is given what the changed role allows");
}
