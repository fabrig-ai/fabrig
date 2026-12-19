//! A first repository asked at the owned forge's set up is made in its organization with the starter workflow, and
//! the forge connects.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn a_first_repository_asked_at_set_up_is_made_with_the_starter_workflow() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None, false);
    assert_eq!(d.forge(forge).connection, Connection::NotSetUp, "without its file the forge waits for its set up");
    assert_eq!(d.set_up_first(forge, "work", "hello", false, false), SetUpAnswer::SettingUp);
    let view = d.forge(forge);
    let Connection::Connected { login, .. } = &view.connection else {
        panic!("connected: {:?} {:?}", view.connection, view.ended.as_deref().map(String::from_utf8_lossy))
    };
    assert_eq!(login.as_ref(), b"temper");
    assert!(d.forgejo_has("work/hello"), "the repository exists in its organization");
    assert_eq!(d.forgejo_added("work/hello"), ["README.md", ".forgejo/workflows/ci.yml"]);
    let starter = d.forgejo_file("work/hello", ".forgejo/workflows/ci.yml").expect("the starter on main");
    assert!(String::from_utf8_lossy(&starter).contains("runs-on: temper-host\n"), "the stock runner label");
    assert_eq!(d.forgejo_grant("work/hello", "temper"), temper_engine_kit::Permission::Write);
}
