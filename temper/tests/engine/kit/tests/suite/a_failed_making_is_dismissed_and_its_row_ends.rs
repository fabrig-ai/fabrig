//! A person dismisses the row of a repository whose making failed: the row ends.
use temper_engine_kit::{MakeAnswer, MakingState, deploy};

#[test]
fn a_failed_making_is_dismissed_and_its_row_ends() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let project = d.project_named("again");
    let from = "https://source.invalid/nobody/nothing";
    let ask = d.ask_repository_into(forge, project, "acme", "again", Some(from), false);
    d.run_until_quiet();
    assert_eq!(d.answered_into(ask), MakeAnswer::Kept);
    let [row] = d.making_for(forge).try_into().expect("the failed row stays");
    assert!(matches!(row.state, MakingState::Failed(_)), "{:?}", row.state);
    assert_eq!(d.dismiss_making(forge, project, "acme", "again"), MakeAnswer::Kept);
    assert_eq!(d.making_for(forge), [], "the dismissed row ends");
}
