//! A repository the accepted installation reaches is adopted, and shows as adopted.
use temper_engine_kit::{ApplicationOutcome, deploy};

#[test]
fn a_github_repository_on_an_accepted_installation_is_adopted() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    assert!(!d.is_adopted(forge, "acme/kit"));
    let outcome = d.adopt(forge, "acme/kit");
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "adopted: {outcome:?}");
    assert!(d.is_adopted(forge, "acme/kit"), "it shows as adopted");
    assert_eq!(d.adoption_mark(forge, "acme/kit"), None, "no mark");
}
