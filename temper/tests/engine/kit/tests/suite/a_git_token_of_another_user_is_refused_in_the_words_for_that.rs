//! A git token that answers as another user than the API token is refused in the words for that, and the forge does
//! not connect.
use temper_engine_kit::{Connection, deploy};

#[test]
fn a_git_token_of_another_user_is_refused_in_the_words_for_that() {
    let mut d = deploy();
    let ann = d.forgejo_user("ann", false);
    let bob = d.forgejo_user("bob", false);
    let api = d.forgejo_token(ann, "api");
    let git = d.forgejo_token(bob, "git");
    let forge = d.connect_forgejo(&api, &git);
    let view = d.forge(forge);
    if let Connection::Connected { .. } = &view.connection {
        panic!("the forge connected: {:?}", view.connection);
    }
    let reason = String::from_utf8_lossy(view.ended.as_deref().expect("the row tells why")).into_owned();
    assert_eq!(reason, "the git token answers as another user than the API token");
}
