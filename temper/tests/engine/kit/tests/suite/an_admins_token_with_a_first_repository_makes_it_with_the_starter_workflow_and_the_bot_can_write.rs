//! With a first repository asked, the managed forge connects, and the repository is made in its organization with
//! the starter workflow on main, which the bot may write to.
use temper_engine_kit::{Connection, deploy};

#[test]
fn an_admins_token_with_a_first_repository_makes_it_with_the_starter_workflow_and_the_bot_can_write() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else {
        panic!(
            "connected: {:?} {:?} {:?}",
            view.connection,
            view.stop,
            view.ended.as_deref().map(String::from_utf8_lossy)
        )
    };
    assert_eq!(login.as_ref(), b"temper");
    assert_eq!(d.forgejo_org_owner("work"), Some(root), "its organization is made for the admin");
    assert!(d.forgejo_has("work/hello"), "the repository exists in its organization");
    let starter = d.forgejo_file("work/hello", ".forgejo/workflows/ci.yml").expect("the starter on main");
    assert!(String::from_utf8_lossy(&starter).contains("runs-on: docker\n"), "the runner label is the one asked");
    assert!(d.forgejo_added("work/hello").contains(&".forgejo/workflows/ci.yml".to_string()));
    assert_eq!(d.forgejo_grant("work/hello", "temper"), temper_engine_kit::Permission::Write);
}
