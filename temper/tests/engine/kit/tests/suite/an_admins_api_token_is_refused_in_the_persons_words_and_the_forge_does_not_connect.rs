//! A site admin's API token is refused in the person's words, and the forge does not connect.
use temper_engine_kit::{Connection, deploy};

#[test]
fn an_admins_api_token_is_refused_in_the_persons_words_and_the_forge_does_not_connect() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let api = d.forgejo_token(root, "api");
    let git = d.forgejo_token(root, "git");
    let forge = d.connect_forgejo(&api, &git);
    let view = d.forge(forge);
    if let Connection::Connected { .. } = &view.connection {
        panic!("the forge connected: {:?}", view.connection);
    }
    let reason = String::from_utf8_lossy(view.ended.as_deref().expect("the row tells why")).into_owned();
    assert_eq!(reason, "the API token is a site admin's: give the tokens of a user that is not one");
}
