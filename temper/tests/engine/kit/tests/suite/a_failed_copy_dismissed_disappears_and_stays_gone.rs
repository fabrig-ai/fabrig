//! A failed copy a person dismisses leaves the forge's rows, and a restart does not bring it back.
use temper_engine_kit::{MakeAnswer, deploy};

#[test]
fn a_failed_copy_dismissed_disappears_and_stays_gone() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let from = "https://source.invalid/nobody/nothing";
    assert_eq!(d.make_repository(forge, "work", "copied", Some(from)), MakeAnswer::Kept);
    assert!(d.making(forge)[0].words().is_some(), "the copy failed and its row stays");
    assert_eq!(d.dismiss_making(forge, "work", "copied"), MakeAnswer::Kept);
    assert_eq!(d.making(forge), []);
    d.restart();
    assert_eq!(d.making(forge), [], "a restart cannot revive the dismissed copy");
    assert_eq!(d.dismiss_making(forge, "work", "copied"), MakeAnswer::Kept, "dismissing it again is kept too");
}
