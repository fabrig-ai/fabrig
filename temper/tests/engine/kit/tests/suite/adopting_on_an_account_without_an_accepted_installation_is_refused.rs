//! Adopting on an account whose installation was never accepted is refused, and the person is told why.
use temper_engine_kit::{AdoptionRefusal, ApplicationOutcome, deploy};

#[test]
fn adopting_on_an_account_without_an_accepted_installation_is_refused() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    let outcome = d.adopt(forge, "acme/kit");
    assert_eq!(outcome, ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotInstalled));
    assert!(!d.is_adopted(forge, "acme/kit"));
}
