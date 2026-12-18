//! A connected forge whose API token was revoked reconnects when both tokens are replaced by fresh ones of the same
//! user.
use temper_engine_kit::{Connection, deploy};

#[test]
fn after_the_api_token_is_revoked_replacing_both_tokens_of_the_same_user_reconnects() {
    let mut d = deploy();
    let ann = d.forgejo_user("ann", false);
    let api = d.forgejo_token(ann, "api");
    let git = d.forgejo_token(ann, "git");
    let forge = d.connect_forgejo(&api, &git);
    d.revoke(&api);
    let (fresh_api, fresh_git) = (d.forgejo_token(ann, "api-again"), d.forgejo_token(ann, "git-again"));
    d.replace_tokens(forge, Some(&fresh_api), Some(&fresh_git));
    let view = d.forge(forge);
    let Connection::Connected { id, login } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(*id, ann);
    assert_eq!(login.as_ref(), b"ann");
    assert_eq!(view.ended, None);
}
