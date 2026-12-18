//! An accepted installation reaches its own account's repositories only: adopting one of another account is
//! refused, and nothing is adopted.
use temper_engine_kit::{AdoptionRefusal, ApplicationOutcome, deploy};

#[test]
fn adopting_a_repository_of_another_account_than_the_accepted_installations_is_refused() {
    let mut d = deploy();
    let acme = d.github_account("acme");
    d.github_account("elsewhere");
    let app = d.github_app(acme, "acme-app");
    let kit = d.github_repository("acme", "kit");
    d.github_repository("elsewhere", "tools");
    let installation = d.install(app, acme, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    let outcome = d.adopt(forge, "elsewhere/tools");
    assert_eq!(outcome, ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotInstalled));
    assert!(!d.is_adopted(forge, "elsewhere/tools"));
}
