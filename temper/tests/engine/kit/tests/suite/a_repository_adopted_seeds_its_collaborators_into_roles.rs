//! An adopted repository's collaborators become people with the roles their permissions map to; the bot is no one.
use temper_engine_kit::{ApplicationOutcome, Permission, Role, deploy};

#[test]
fn a_repository_adopted_seeds_its_collaborators_into_roles() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let ann = d.forgejo_user("ann", false);
    let bob = d.forgejo_user("bob", false);
    d.forgejo_repository(ann, "app");
    d.forgejo_collaborate("ann/app", bob, Permission::Write);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    let (project, outcome) = d.adopt_forgejo_project(forge, "ann", "app");
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "adopted: {outcome:?}");
    let roles = d.forge_user_roles(project);
    assert!(roles.contains(&(ann, Role::Maintainer)), "admin maps to maintainer: {roles:?}");
    assert!(roles.contains(&(bob, Role::Member)), "write maps to member: {roles:?}");
    assert_eq!(roles.len(), 3, "the project's maker and the two, the bot no one: {roles:?}");
}
