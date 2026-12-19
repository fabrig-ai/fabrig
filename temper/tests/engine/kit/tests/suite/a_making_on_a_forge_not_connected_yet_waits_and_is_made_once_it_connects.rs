//! A repository asked of an owned forge that is not set up yet waits as a row; once its set up connects the forge,
//! the repository is made and adopted.
use temper_engine_kit::{Connection, MakeAnswer, MakingState, SetUpAnswer, deploy};

#[test]
fn a_making_on_a_forge_not_connected_yet_waits_and_is_made_once_it_connects() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None, false);
    assert_eq!(d.forge(forge).connection, Connection::NotSetUp);
    assert_eq!(d.make_repository(forge, "work", "copied", None), MakeAnswer::Kept);
    let [row] = d.making(forge).try_into().expect("the row waits");
    assert_eq!((row.full.as_str(), row.state), ("work/copied", MakingState::Waiting));
    assert!(!d.forgejo_has("work/copied"));
    assert_eq!(d.set_up_first(forge, "work", "hello", false, false), SetUpAnswer::SettingUp);
    assert!(matches!(d.forge(forge).connection, Connection::Connected { .. }));
    assert!(d.forgejo_has("work/copied"), "the repository is made once the forge connects");
    assert_eq!(d.making(forge), []);
    assert!(d.is_adopted(forge, "work/copied"));
}
