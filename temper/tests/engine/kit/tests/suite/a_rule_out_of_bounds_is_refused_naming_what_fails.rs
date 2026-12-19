//! A landing rule out of bounds is refused, naming the setting and what fails, and nothing of the change is kept.
//! A port of `settings/kinds.rs`'s `a_rule_out_of_bounds_is_refused_naming_what_fails`.
//!
//! The port drops the forge's rows. Each bound the forge judges is a step test of the forge's judge.
use temper_engine_kit::{charter_item, deploy, landing_rule_item};

#[test]
fn a_rule_out_of_bounds_is_refused_naming_what_fails() {
    let mut d = deploy();
    let before = d.settings_revision();
    let items = vec![charter_item(1, 2), landing_rule_item(2, &[2, 2])];
    d.try_change_settings(before, items).expect_err("a gate twice is out of bounds");
    let why = d.settings_refusal();
    assert!(why.contains("number: 2") && why.contains("a gate twice"), "the refusal names the rule: {why}");
    assert_eq!(d.settings_revision(), before, "the charter beside it is not kept");
    d.try_change_settings(before, vec![charter_item(1, 2), landing_rule_item(2, &[2])])
        .expect("a gate once is in bounds");
}
