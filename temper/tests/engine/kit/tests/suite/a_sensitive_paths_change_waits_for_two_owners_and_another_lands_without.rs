//! The gallery's sensitive-paths defaults ask two owners' approvals for a change that touches the named paths, and
//! none for a change that does not.
//!
//! A port of `gallery/rules.rs`'s `sensitive_paths_only_asks_owners_for_the_named_paths`. The port drops the roster
//! reads, the merge counter, the landing's signed rows and the drawn-path comparison (the world's `gallery` tests
//! keep it). It keeps what a person sees: the `auth/` change's pull waits after one owner's approval and lands on
//! the second's, and the `src/` change lands on its own.
use temper_engine_kit::{Ask, CHANGE, LinkAccountAnswer, Role, deploy_with};

const FORGE: u16 = 1;

#[test]
fn a_sensitive_paths_change_waits_for_two_owners_and_another_lands_without() {
    let mut d = deploy_with(|limits| limits.forge_users = Some(8));
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    let bob = d.forgejo_user("bob", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    let second = d.sign_in_person("bob");
    d.give_role(second, Role::Owner);
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert!(matches!(d.link_forge_account(second, FORGE, bob), LinkAccountAnswer::Linked { .. }));
    d.add_gallery(&["sensitive-paths"]);

    let auth = d.work(&CHANGE, Ask::words("Change the login").file("auth/login.rs", "A safer login.\n"));
    d.run_until_quiet();
    assert!(!d.task(auth).done, "reviews and CI are not owners' approvals: {:?}", d.task(auth).phase);
    let pull = d.pulls().last().expect("the auth change's pull").number;
    d.approve(pull, ada);
    assert!(!d.task(auth).done, "one owner's approval is not enough");
    assert_eq!(d.file(b"main", b"auth/login.rs"), None);
    d.approve(pull, bob);
    assert!(d.task(auth).done, "the second owner's approval lands it: {:?}", d.task(auth).phase);
    assert_eq!(d.file(b"main", b"auth/login.rs").as_deref(), Some(b"A safer login.\n".as_slice()));

    let source = d.work(&CHANGE, Ask::words("Improve the example").file("src/lib.rs", "A better example.\n"));
    d.run_until_quiet();
    assert!(d.task(source).done, "a change outside the named paths asks no owner: {:?}", d.task(source).phase);
    assert_eq!(d.file(b"main", b"src/lib.rs").as_deref(), Some(b"A better example.\n".as_slice()));
    d.close();
}
