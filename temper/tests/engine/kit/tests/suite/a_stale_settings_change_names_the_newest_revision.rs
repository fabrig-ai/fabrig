//! A change made against a revision that is no longer the newest is refused, naming the newest.
//!
//! A port of `settings.rs`'s `a_stale_owner_change_names_the_newest_revision`.
use jig_domain_core::settings::{Edit, Item, Setting, Value};
use temper_engine_kit::deploy;

#[test]
fn a_stale_settings_change_names_the_newest_revision() {
    let mut d = deploy();
    let first = d.settings_revision();
    let Some(Value::Rules(mut rules)) = d.read_setting(Setting::Rules).value else { panic!("the rules have a value") };
    rules.minimum_run_spend += 1;
    let item = Item { setting: Setting::Rules, edit: Edit::Set(Value::Rules(rules)) };
    let newest = d.change_settings(vec![item.clone()]);
    let why = d.try_change_settings(first, vec![item]).expect_err("the revision is no longer the newest");
    assert!(why.contains("Stale") && why.contains(&format!("newest: {newest}")), "the refusal names it: {why}");
    assert_eq!(d.settings_revision(), newest, "a refused change makes no revision");
}
