//! The forge user that writes for the deployment is not an owner's to link.
//!
//! A port of the writer part of `person_links.rs`'s `finish_replaces_links_but_refuses_the_writer_and_unknown_codes`.
use temper_engine_kit::{LinkAccountAnswer, LinkRefusal, deploy};

const FORGE: u16 = 1;

#[test]
fn a_writers_link_is_refused() {
    let mut d = deploy();
    // The first user of the fake forge is the forge's bot, which holds the writer's grant on the home repository.
    let bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    assert_eq!(d.link_forge_account(owner, FORGE, bot), LinkAccountAnswer::Refused(LinkRefusal::Writer));
    assert_eq!(d.linked(FORGE), [(owner.party, ada)], "the refused link left the owner's link as it was");
}
