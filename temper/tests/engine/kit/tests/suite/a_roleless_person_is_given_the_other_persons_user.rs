//! A person with no role who brings back a code for a user another person was linked to is given that user, and
//! the other person is told it was taken.
//!
//! A port of `person_links.rs`'s `finish_gives_a_roleless_person_the_other_persons_user`.
use temper_engine_kit::{LinkAccountAnswer, deploy};

const FORGE: u16 = 1;

#[test]
fn a_roleless_person_is_given_the_other_persons_user() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    let other = d.sign_in_person("second");
    assert_ne!(other.party, owner.party);
    assert_eq!(
        d.link_forge_account(other, FORGE, ada),
        LinkAccountAnswer::Linked {
            forge: FORGE,
            user: ada,
            login: b"ada".as_slice().into(),
            host: b"forgejo.test".as_slice().into(),
            was: None,
            from: Some(owner.party),
        }
    );
    assert_eq!(d.linked(FORGE), [(other.party, ada)]);
}
