//! A project whose home the forge will not show offers no ways, though its person may change them.
//! A port of `ways.rs`'s `an_unread_home_has_no_offered_ways`.
//!
//! The port drops the restart oracle's close and the document's repository names beyond the repository itself:
//! it keeps what the ways page shows.
use temper_engine_kit::deploy_unread;

#[test]
fn an_unread_home_offers_no_ways() {
    let mut d = deploy_unread();
    let page = d.ways();
    assert!(page.offered.is_empty(), "no way is offered: {:?}", page.offered);
    assert_eq!(page.repository.as_deref(), Some(b"org/repo".as_slice()));
    assert!(page.may_change, "its person may still change the ways");
}
