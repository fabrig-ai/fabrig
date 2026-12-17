//! How a picker read ends.
use skein_forge_setup::reachable::Reached as Row;
use skein_forge_setup::reconcile::{Outcome, Why};
use temper_engine_domain_forge_setup::reading::{Read, done, stopped};
use temper_engine_domain_forge_vocabulary::{AdoptionRefusal, ForgeRefusal, Page, ReachableAnswer, Reached};

const FORGE: u16 = 3;
const BOUND: u32 = 4;
const TOO_LARGE: ReachableAnswer = ReachableAnswer::ForgeRefused(AdoptionRefusal::TooLarge);

fn row(id: u64, owner: &str, name: &str) -> Row {
    Row { id, owner_id: 10, owner: owner.as_bytes().into(), name: name.as_bytes().into(), private: id % 2 == 1 }
}

fn copied(id: u64, owner: &str, name: &str) -> Reached {
    Reached { id, owner_id: 10, owner: owner.as_bytes().into(), name: name.as_bytes().into(), private: id % 2 == 1 }
}

fn page(rows: Box<[Row]>, more: bool) -> ReachableAnswer {
    done(FORGE, Read::Page, Outcome::Reachable { rows, more }, BOUND)
}

const WELCOME: Read = Read::Welcome { installation: 11 };

fn welcome(row: Option<Row>) -> ReachableAnswer {
    done(FORGE, WELCOME, Outcome::WelcomeRepository(row), BOUND)
}

#[test]
fn a_page_copies_its_rows_in_order_and_keeps_more() {
    assert_eq!(
        page(Box::new([row(1, "acme", "app"), row(2, "me", "lib")]), true),
        ReachableAnswer::Page(Page { rows: Box::new([copied(1, "acme", "app"), copied(2, "me", "lib")]), more: true })
    );
}

#[test]
fn an_empty_page_answers_no_rows() {
    assert_eq!(page(Box::new([]), false), ReachableAnswer::Page(Page { rows: Box::new([]), more: false }));
}

#[test]
fn a_row_exactly_at_the_bound_is_copied_and_one_byte_past_refuses_the_whole_page() {
    assert_eq!(
        page(Box::new([row(1, "acme", "abcd")]), false),
        ReachableAnswer::Page(Page { rows: Box::new([copied(1, "acme", "abcd")]), more: false })
    );
    assert_eq!(page(Box::new([row(1, "acme", "abcd"), row(2, "acme", "abcde")]), false), TOO_LARGE);
    assert_eq!(page(Box::new([row(1, "acme", "abcd"), row(2, "abcde", "app")]), true), TOO_LARGE);
}

#[test]
fn welcome_answers_its_row_or_none() {
    assert_eq!(
        welcome(Some(row(5, "acme", "abcd"))),
        ReachableAnswer::WelcomeRepository { forge: FORGE, installation: 11, row: Some(copied(5, "acme", "abcd")) }
    );
    assert_eq!(welcome(None), ReachableAnswer::WelcomeRepository { forge: FORGE, installation: 11, row: None });
}

#[test]
fn a_welcome_row_past_the_bound_in_either_part_is_too_large() {
    assert_eq!(welcome(Some(row(5, "acme", "abcde"))), TOO_LARGE);
    assert_eq!(welcome(Some(row(5, "abcde", "app"))), TOO_LARGE);
}

#[test]
#[should_panic(expected = "Reachable returns a page")]
fn a_page_read_ended_by_a_welcome_outcome_is_a_bug() {
    drop(done(FORGE, Read::Page, Outcome::WelcomeRepository(None), BOUND));
}

#[test]
#[should_panic(expected = "Reachable returns a page")]
fn a_welcome_read_ended_by_a_page_is_a_bug() {
    drop(done(FORGE, WELCOME, Outcome::Reachable { rows: Box::new([]), more: false }, BOUND));
}

#[test]
fn every_why_of_a_stopped_read_answers_one_reason() {
    let refused = |reason| ReachableAnswer::ForgeRefused(reason);
    let invalid = refused(AdoptionRefusal::InvalidAnswer);
    assert_eq!(stopped(Why::Busy), ReachableAnswer::Refused(ForgeRefusal::Busy));
    assert_eq!(stopped(Why::Missing), refused(AdoptionRefusal::NotFound));
    assert_eq!(stopped(Why::Refused(404)), refused(AdoptionRefusal::NotFound));
    assert_eq!(stopped(Why::Refused(401)), refused(AdoptionRefusal::NoAccess));
    assert_eq!(stopped(Why::Refused(403)), refused(AdoptionRefusal::NoAccess));
    assert_eq!(stopped(Why::NotAdmin), refused(AdoptionRefusal::NoAccess));
    assert_eq!(stopped(Why::Refused(500)), refused(AdoptionRefusal::Refused));
    assert_eq!(stopped(Why::Refused(422)), refused(AdoptionRefusal::Refused));
    assert_eq!(stopped(Why::Down), refused(AdoptionRefusal::Unreachable));
    for why in [
        Why::BotIsAdmin,
        Why::Unmarked,
        Why::OtherUser,
        Why::OtherApp,
        Why::KeyForm,
        Why::Unknown,
        Why::Crowded,
        Why::Unexpected,
        Why::Taken,
        Why::Empty,
        Why::TimedOut,
    ] {
        assert_eq!(stopped(why), invalid, "{why:?}");
    }
}
