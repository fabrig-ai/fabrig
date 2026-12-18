//! Replacing the tokens by another user's is refused naming the forge's bot; the forge stays connected as before.
use temper_engine_kit::{Connection, deploy};

#[test]
fn replacing_with_another_users_tokens_is_refused_naming_the_forges_bot() {
    let mut d = deploy();
    let ann = d.forgejo_user("ann", false);
    let bob = d.forgejo_user("bob", false);
    let api = d.forgejo_token(ann, "api");
    let git = d.forgejo_token(ann, "git");
    let forge = d.connect_forgejo(&api, &git);
    let before = d.forge(forge).connection;
    let (other_api, other_git) = (d.forgejo_token(bob, "api"), d.forgejo_token(bob, "git"));
    d.replace_tokens(forge, Some(&other_api), Some(&other_git));
    let view = d.forge(forge);
    assert_eq!(view.connection, before);
    let Connection::Connected { login, .. } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"ann");
    let reason = String::from_utf8_lossy(view.ended.as_deref().expect("the row tells why")).into_owned();
    assert_eq!(reason, "the tokens answer as another user than ann, this forge's: connect that user as a new forge");
}
