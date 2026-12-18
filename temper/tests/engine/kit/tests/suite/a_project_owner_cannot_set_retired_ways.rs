//! A project's ways are its `.temper/ways` files: setting them as a settings value is refused, saying so.
//! A port of `settings/kinds.rs`'s `a_project_owner_cannot_set_retired_ways`.
//!
//! The other retired kinds, and each clearing that is still allowed, are step tests of the forge's judge.
use temper_engine_kit::{deploy, raw_application_item};

#[test]
fn a_project_owner_cannot_set_retired_ways() {
    let mut d = deploy();
    let before = d.settings_revision();
    d.try_change_settings(before, vec![raw_application_item(7, 1, 1, &[1, 1, 1, 0, 0, 0, 4])])
        .expect_err("a project's ways are retired");
    let why = d.settings_refusal();
    assert!(why.contains("a project's ways are its .temper/ways files"), "the refusal says where they are: {why}");
    assert_eq!(d.settings_revision(), before);
}
