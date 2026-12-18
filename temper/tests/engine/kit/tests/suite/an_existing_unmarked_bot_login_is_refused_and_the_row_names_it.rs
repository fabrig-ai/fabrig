//! A user already named as the bot, that no setup marked, is refused and left as it is.
use temper_engine_kit::{AdminStop, Connection, deploy};

#[test]
fn an_existing_unmarked_bot_login_is_refused_and_the_row_names_it() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    d.forgejo_user("temper", false);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    let view = d.forge(forge);
    assert_eq!(view.stop, Some(AdminStop::Unmarked));
    if let Connection::Connected { .. } = &view.connection {
        panic!("the forge connected: {:?}", view.connection);
    }
}
