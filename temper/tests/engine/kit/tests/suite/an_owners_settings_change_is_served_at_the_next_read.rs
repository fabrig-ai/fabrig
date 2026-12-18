//! The owner changes the deployment's settings; the settings page serves the new value at the new revision.
//!
//! A port of `settings.rs`'s `an_owner_change_commits_and_the_next_read_serves_it`. The port drops the check of
//! the revision's decider: who decided is the settings store's, which keeps it in its own steps.
use jig_domain_core::settings::{Edit, Item, Setting, Value};
use temper_engine_kit::deploy;

#[test]
fn an_owners_settings_change_is_served_at_the_next_read() {
    let mut d = deploy();
    let Some(Value::Rules(mut rules)) = d.read_setting(Setting::Rules).value else { panic!("the rules have a value") };
    let before = d.settings_revision();
    rules.minimum_run_spend += 1;
    let spend = rules.minimum_run_spend;
    let revision = d.change_settings(vec![Item { setting: Setting::Rules, edit: Edit::Set(Value::Rules(rules)) }]);
    assert_eq!(revision, before + 1);
    let shown = d.read_setting(Setting::Rules);
    let Some(Value::Rules(rules)) = shown.value else { panic!("the rules have a value") };
    assert_eq!((shown.revision, rules.minimum_run_spend), (revision, spend));
}
