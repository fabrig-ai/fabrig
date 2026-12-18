//! The playground variant of a first repository adds its main beside the starter workflow.
use temper_engine_kit::{Connection, SetUpAnswer, deploy};

#[test]
fn a_playground_first_repository_adds_its_main_beside_the_starter_workflow() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None);
    assert_eq!(d.set_up_first(forge, "playground", "widget", true, false), SetUpAnswer::SettingUp);
    assert!(matches!(d.forge(forge).connection, Connection::Connected { .. }), "{:?}", d.forge(forge).ended);
    assert_eq!(d.forgejo_added("playground/widget"), ["README.md", ".forgejo/workflows/ci.yml", "src/main.rs"]);
}
