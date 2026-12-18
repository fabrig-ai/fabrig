//! A copy from a source the forge cannot reach ends its row as a failure in the words the forge gave, and nothing is
//! adopted.
use temper_engine_kit::{MakeAnswer, MakeFailure, deploy};

#[test]
fn a_copy_from_an_unknown_source_ends_the_row_in_the_words_the_forge_gave() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let from = "https://source.invalid/nobody/nothing";
    assert_eq!(d.make_repository(forge, "work", "copied", Some(from)), MakeAnswer::Kept);
    let [row] = d.making(forge).try_into().expect("the failed row stays");
    assert_eq!(row.full, "work/copied");
    assert_eq!(row.failure(), Some(&MakeFailure::Refused { status: 422 }), "{row:?}");
    assert_eq!(row.words().as_deref(), Some("setup Repository work/copied: Refused(422)"));
    assert!(!d.is_adopted(forge, "work/copied"));
}
