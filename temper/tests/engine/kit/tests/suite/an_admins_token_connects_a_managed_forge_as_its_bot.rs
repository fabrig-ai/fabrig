//! An admin's token connects a managed Forgejo as its bot, with no first repository.
use temper_engine_kit::{Connection, deploy};

#[test]
fn an_admins_token_connects_a_managed_forge_as_its_bot() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    let view = d.forge(forge);
    let Connection::Connected { id, login } = &view.connection else { panic!("connected: {:?}", view.connection) };
    assert_eq!(login.as_ref(), b"temper");
    assert_ne!(*id, root, "the bot is a user of its own");
    assert_eq!(view.ended, None);
    assert_eq!(view.stop, None);
}
