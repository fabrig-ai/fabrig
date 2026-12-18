//! A run whose charter holds no settings family is denied the settings tools; nothing is proposed.
//!
//! A port of `settings.rs`'s `a_run_without_the_settings_family_is_denied`, with a change's producer in the
//! place of the world's settings charter: the stock coding charter holds no settings family.
use jig_domain_core::SettingsRead;
use jig_domain_core::settings::{Edit, Item, Setting};
use temper_engine_kit::{Act, Ask, CHANGE, CallAnswer, Tool, Who, deploy};

#[test]
fn a_run_without_the_settings_family_is_denied() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Fix a typo").file("fix.txt", "fixed"));
    let read = Tool::Settings { read: SettingsRead::Inventory, from: 0 };
    let propose = Tool::ProposeSettings {
        against: d.settings_revision(),
        items: Box::new([Item { setting: Setting::Charter(1), edit: Edit::Reset }]),
        reason: b"restore".as_slice().into(),
        kinds: Box::new([]),
        more: false,
    };
    d.next(Who::Task(change), Act::Call(vec![read, propose]));
    d.run_until_quiet();
    let denied: Vec<_> =
        d.called().iter().map(|called| matches!(called.answer, CallAnswer::ToolDenied { .. })).collect();
    assert_eq!(denied, [true, true], "both calls were denied: {:?}", d.called());
}
