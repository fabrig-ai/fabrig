//! Replacing the git token alone, by another of the same user, reconnects the forge as that user.
use temper_engine_kit::{Connection, deploy};

#[test]
fn replacing_the_git_token_alone_reconnects_the_forge_as_the_same_user() {
    let mut d = deploy();
    let ann = d.forgejo_user("ann", false);
    let api = d.forgejo_token(ann, "api");
    let git = d.forgejo_token(ann, "git");
    let forge = d.connect_forgejo(&api, &git);
    let fresh = d.forgejo_token(ann, "git-again");
    d.replace_tokens(forge, None, Some(&fresh));
    let view = d.forge(forge);
    let Connection::Connected { id, login } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(*id, ann);
    assert_eq!(login.as_ref(), b"ann");
    assert_eq!(view.ended, None);
}
