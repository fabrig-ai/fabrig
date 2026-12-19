//! Uninstalling the App from an account marks the repositories adopted on it.
use temper_engine_kit::{ApplicationOutcome, ForgeError, InstallationChange, deploy};

#[test]
fn an_uninstalled_installation_marks_its_adopted_repository() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    assert!(matches!(d.adopt(forge, "acme/kit"), ApplicationOutcome::Adopted(_)));
    assert_eq!(d.adoption_mark(forge, "acme/kit"), None);
    d.installation_changed(installation, InstallationChange::Uninstalled);
    assert!(d.is_adopted(forge, "acme/kit"), "the adoption stays");
    assert_eq!(d.adoption_mark(forge, "acme/kit"), Some(ForgeError::NotInstalled));
}
