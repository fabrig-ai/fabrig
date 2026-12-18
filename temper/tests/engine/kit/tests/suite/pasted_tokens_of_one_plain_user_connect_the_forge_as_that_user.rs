//! A connected Forgejo's API and git tokens of one plain user connect the forge as that user.
use temper_engine_kit::{Connection, deploy};

#[test]
fn pasted_tokens_of_one_plain_user_connect_the_forge_as_that_user() {
    let mut d = deploy();
    let ann = d.forgejo_user("ann", false);
    let api = d.forgejo_token(ann, "api");
    let git = d.forgejo_token(ann, "git");
    let forge = d.connect_forgejo(&api, &git);
    let view = d.forge(forge);
    let Connection::Connected { id, login } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(*id, ann);
    assert_eq!(login.as_ref(), b"ann");
    assert_eq!(view.ended, None);
}
