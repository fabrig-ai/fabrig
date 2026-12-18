//! A repository made under a name the organization already holds ends its row as a failure typed `Taken`, with the
//! words the person is shown, and nothing is adopted.
use temper_engine_kit::{MakeAnswer, MakeFailure, MakingState, deploy};

#[test]
fn a_name_already_taken_ends_the_row_typed_taken_in_the_persons_words() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let source = d.forgejo_public_repository("upstream", "starter", &[]);
    assert_eq!(d.make_repository(forge, "work", "hello", Some(&source)), MakeAnswer::Kept);
    let [row] = d.making(forge).try_into().expect("the failed row stays");
    assert_eq!(row.full, "work/hello");
    assert!(matches!(row.state, MakingState::Failed(_)), "{:?}", row.state);
    assert_eq!(row.failure(), Some(&MakeFailure::Taken));
    assert_eq!(row.words().as_deref(), Some("setup Repository work/hello: Taken"));
    assert!(!d.is_adopted(forge, "work/hello"));
}
