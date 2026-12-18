//! A change made against a revision that is no longer the newest is refused, naming the newest.
//!
//! A port of `settings.rs`'s `a_stale_owner_change_names_the_newest_revision`.
use temper_engine_kit::{charter_item, deploy, landing_rule_item};

#[test]
fn a_stale_settings_change_names_the_newest_revision() {
    let mut d = deploy();
    let first = d.settings_revision();
    let newest = d.try_change_settings(first, vec![charter_item(1, 2)]).expect("the first change commits");
    let why = d.try_change_settings(first, vec![landing_rule_item(2, &[2])]).expect_err("the revision is stale");
    assert!(why.contains("Stale") && why.contains(&format!("newest: {newest}")), "the refusal names it: {why}");
    assert_eq!(d.settings_revision(), newest, "a refused change makes no revision");
}
