//! A person adopts a repository the managed Forgejo has: the bot holds write on it, with one hook at the listener.
use temper_engine_kit::{ApplicationOutcome, Permission, deploy};

#[test]
fn adopting_an_existing_repository_passes_access_and_the_bot_holds_write_with_one_hook() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let ann = d.forgejo_user("ann", false);
    d.forgejo_repository(ann, "app");
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    assert_eq!(d.forgejo_grant("ann/app", "temper"), Permission::None, "the bot holds nothing before");
    let project = d.project_named("ann-app");
    let outcome = d.adopt_forgejo_into(forge, project, "ann", "app", true);
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "adopted: {outcome:?}");
    assert_eq!(d.forgejo_grant("ann/app", "temper"), Permission::Write);
    assert_eq!(d.forgejo_hooks("ann/app"), vec![d.forgejo_listener(forge)]);
}
