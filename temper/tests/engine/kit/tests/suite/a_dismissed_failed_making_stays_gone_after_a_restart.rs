//! A person dismisses the row of a repository whose making failed: the row ends, and after the deployment restarts
//! it is not back, and dismissing it again is answered as the first time.
use temper_engine_kit::{MakeAnswer, MakingState, deploy};

#[test]
fn a_dismissed_failed_making_stays_gone_after_a_restart() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let project = d.project_named("again");
    let from = "https://source.invalid/nobody/nothing";
    let ask = d.ask_repository(forge, "acme", "again", Some(from), Some((project, false)));
    d.run_until_quiet();
    assert_eq!(d.answered(ask), MakeAnswer::Kept);
    let [row] = d.making(forge).try_into().expect("the failed row stays");
    assert!(matches!(row.state, MakingState::Failed(_)), "{:?}", row.state);
    assert_eq!(d.dismiss_making(forge, project, "acme", "again"), MakeAnswer::Kept);
    assert_eq!(d.making(forge), [], "the dismissed row ends");
    d.restart();
    assert_eq!(d.making(forge), [], "a restart does not bring it back");
    assert_eq!(d.dismiss_making(forge, project, "acme", "again"), MakeAnswer::Kept, "dismissing it again is kept");
}
