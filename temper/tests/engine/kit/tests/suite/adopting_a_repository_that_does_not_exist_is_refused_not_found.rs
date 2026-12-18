//! A person adopts a repository the managed Forgejo does not have, and is told it was not found.
use temper_engine_kit::{AdoptionRefusal, ApplicationOutcome, deploy};

#[test]
fn adopting_a_repository_that_does_not_exist_is_refused_not_found() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    let outcome = d.adopt_forgejo(forge, "ann", "app");
    assert_eq!(outcome, ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotFound));
    assert!(!d.forgejo_has("ann/app"));
}
