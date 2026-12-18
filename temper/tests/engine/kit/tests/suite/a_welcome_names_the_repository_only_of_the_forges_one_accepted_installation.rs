//! The welcome page names the one repository the forge's only accepted installation reaches; a suspended,
//! unknown or second installation names none, and a forge that is not there is refused.
use temper_engine_kit::{ForgeRefusal, ReachableAnswer, deploy};

#[test]
fn a_welcome_names_the_repository_only_of_the_forges_one_accepted_installation() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let other = d.github_account("other");
    let app = d.github_app(account, "acme-app");
    let widget = d.github_repository("acme", "widget");
    let installation = d.install(app, account, &[widget]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    let ReachableAnswer::WelcomeRepository { row: Some(row), .. } = d.welcome(forge, installation) else {
        panic!("the one repository is named")
    };
    assert_eq!(row.name.as_ref(), b"widget");
    assert_eq!(row.owner.as_ref(), b"acme");
    let refused = ReachableAnswer::Refused(ForgeRefusal::NotTaken);
    assert_eq!(d.welcome(forge, installation + 100), refused, "an installation the forge does not know");
    assert_eq!(d.welcome(99, installation), ReachableAnswer::Refused(ForgeRefusal::NoSuchForge));
    d.suspend(installation);
    assert_eq!(d.welcome(forge, installation), refused, "a suspended installation");
    d.unsuspend(installation);
    assert!(matches!(d.welcome(forge, installation), ReachableAnswer::WelcomeRepository { row: Some(_), .. }));
    d.install(app, other, &[]);
    assert_eq!(d.welcome(forge, installation), refused, "a second installation makes the welcome ambiguous");
}
