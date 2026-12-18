//! The owner changes the deployment's settings; the settings page serves the new revision at its next read.
//!
//! A port of `settings.rs`'s `an_owner_change_commits_and_the_next_read_serves_it`. The port drops the check of
//! the revision's decider: who decided is the settings store's, which keeps it in its own steps. The page shows
//! an application setting's revision, not its value, so the read checks the revision.
use temper_engine_kit::{charter_item, deploy, landing_rule_item};

#[test]
fn an_owners_settings_change_is_served_at_the_next_read() {
    let mut d = deploy();
    let before = d.settings_revision();
    let items = vec![charter_item(1, 2), landing_rule_item(2, &[2])];
    let settings: Vec<_> = items.iter().map(|item| item.setting).collect();
    let revision = d.try_change_settings(before, items).expect("the owner's change commits");
    assert_eq!(revision, before + 1);
    for setting in settings {
        assert_eq!(d.read_setting(setting).revision, revision, "{setting:?}");
    }
}
