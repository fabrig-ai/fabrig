//! A forge makes one repository at a time: the second row waits while the first is made, then both are made and
//! adopted.
use temper_engine_kit::{MakeAnswer, MakingState, deploy};

#[test]
fn a_second_making_waits_for_the_first_and_both_are_made() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let source = d.forgejo_public_repository("upstream", "starter", &[("src/lib.rs", "pub fn lib() {}\n")]);
    let first = d.ask_repository(forge, "work", "first", Some(&source), None);
    let second = d.ask_repository(forge, "work", "second", None, None);
    d.run_until("the first row is begun", |d| {
        d.making(forge).iter().any(|row| row.full == "work/first" && row.state != MakingState::Waiting)
    });
    let rows = d.making(forge);
    let second_row = rows.iter().find(|row| row.full == "work/second").expect("the second row is kept");
    assert_eq!(second_row.state, MakingState::Waiting, "the second waits while the first is made");
    assert!(!d.forgejo_has("work/second"));
    d.run_until_quiet();
    assert_eq!((d.answered(first), d.answered(second)), (MakeAnswer::Kept, MakeAnswer::Kept));
    assert_eq!(d.making(forge), []);
    assert!(d.forgejo_has("work/first") && d.forgejo_has("work/second"));
    assert!(d.is_adopted(forge, "work/first") && d.is_adopted(forge, "work/second"));
}
