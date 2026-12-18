//! A code the forge never gave, one already used, and one given to another person link no one.
//!
//! A port of the unknown-code part of `person_links.rs`'s `finish_replaces_links_but_refuses_the_writer_and_unknown_codes`.
use temper_engine_kit::{LinkAccountAnswer, LinkRefusal, deploy};

const FORGE: u16 = 1;
const UNKNOWN: LinkAccountAnswer = LinkAccountAnswer::Refused(LinkRefusal::UnknownCode);

#[test]
fn an_unknown_or_spent_code_is_refused() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    let other = d.sign_in_person("second");
    assert_eq!(d.finish_link(owner, FORGE, "never-given"), UNKNOWN);
    let code = d.authorize(owner, FORGE, ada);
    assert_eq!(d.finish_link(other, FORGE, &code), UNKNOWN, "a code is for the person it was given to");
    assert_eq!(d.linked(FORGE), Vec::<(u64, u64)>::new(), "a code for another person links no one");
    assert!(matches!(d.finish_link(owner, FORGE, &code), LinkAccountAnswer::Linked { .. }));
    assert_eq!(d.finish_link(owner, FORGE, &code), UNKNOWN, "a code is spent once");
    assert_eq!(d.linked(FORGE), [(owner.party, ada)]);
}
