//! An owner who links another user of the forge has that one, and the one before is told as replaced.
//!
//! A port of the replacing part of `person_links.rs`'s `finish_replaces_links_but_refuses_the_writer_and_unknown_codes`.
use temper_engine_kit::{LinkAccountAnswer, deploy};

const FORGE: u16 = 1;

#[test]
fn linking_again_replaces_the_link() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    let sam = d.forgejo_user("sam", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { was: None, .. }));
    assert_eq!(
        d.link_forge_account(owner, FORGE, sam),
        LinkAccountAnswer::Linked {
            forge: FORGE,
            user: sam,
            login: b"sam".as_slice().into(),
            host: b"forgejo.test".as_slice().into(),
            was: Some(ada),
            from: None,
        }
    );
    assert_eq!(d.linked(FORGE), [(owner.party, sam)]);
}
