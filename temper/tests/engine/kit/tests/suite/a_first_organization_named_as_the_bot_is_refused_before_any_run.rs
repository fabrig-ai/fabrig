//! A first repository in an organization named as the bot is refused at once: no forge is made and nothing runs.
use temper_engine_kit::{ForgeRefusal, deploy};

#[test]
fn a_first_organization_named_as_the_bot_is_refused_before_any_run() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let why = d.connect_managed_refused(&token, Some(("TeMpEr", "hello", "docker")));
    assert_eq!(why, ForgeRefusal::FirstIsBot);
    assert!(!d.forgejo_has("TeMpEr/hello"));
    assert_eq!(d.forgejo_grant("TeMpEr/hello", "temper"), temper_engine_kit::Permission::None);
}
