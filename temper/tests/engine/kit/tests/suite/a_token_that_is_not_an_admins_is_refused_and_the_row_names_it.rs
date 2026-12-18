//! A token that is not a site admin's is refused, the row names it, and nothing is connected.
use temper_engine_kit::{AdminStop, Connection, deploy};

#[test]
fn a_token_that_is_not_an_admins_is_refused_and_the_row_names_it() {
    let mut d = deploy();
    let ann = d.forgejo_user("ann", false);
    let token = d.forgejo_token(ann, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let view = d.forge(forge);
    assert_eq!(view.stop, Some(AdminStop::NotAdmin));
    if let Connection::Connected { .. } = &view.connection {
        panic!("the forge connected: {:?}", view.connection);
    }
    assert!(!d.forgejo_has("work/hello"), "no first repository is made");
    assert_eq!(d.forgejo_hooks("work/hello"), Vec::<String>::new());
}
