//! The links under scripted time and busy forges.
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_lib::{Duration, Queue, Time, Token};
use temper_engine_domain_forge_setup::links::{
    BUSY_WHY, Counts, Due, EXPIRED_WHY, Ended, HeldInstall, Limits, Links, REQUEST_WHY, ReturnTo, Visit,
};

fn secs(n: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(n))
}

fn links(states: u32, forges: u32) -> Links {
    Links::new(&Limits { forges, states, life: Duration::from_secs(3) })
}

fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
}

fn expired(links: &mut Links, now: Time) -> Box<[Ended]> {
    let mut out = Queue::with_capacity(8);
    links.expire(now, 8, &mut out);
    out.into_boxed()
}

fn visit(forge: u16, call: u64, state: &str, until: Time) -> Visit {
    Visit {
        forge,
        call: Token::new(call),
        installation: NonZeroU64::new(7).expect("nonzero"),
        state: bytes(state),
        back: None,
        held: Some(bytes(state)),
        until,
    }
}

fn visits(links: &mut Links, now: Time, busy: &[u16], room: u32) -> Box<[Due]> {
    let mut out = Queue::with_capacity(8);
    links.due_visits(now, busy, room, &mut out);
    out.into_boxed()
}

fn installs(links: &mut Links, now: Time, busy: &[u16], internal: &[u16], room: u32) -> Box<[Due]> {
    let mut out = Queue::with_capacity(8);
    links.due_installs(now, busy, internal, room, &mut out);
    out.into_boxed()
}

fn counts(pages: u32, returns: u32, visits: u32, installs: u32) -> Counts {
    Counts { pages, returns, visits, installs }
}

#[test]
fn the_words_the_routing_ends_a_link_with() {
    assert_eq!(EXPIRED_WHY, b"the link to GitHub expired before it was finished");
    assert_eq!(REQUEST_WHY, b"GitHub sent an organization member's request, not an installation");
    assert_eq!(BUSY_WHY, b"temper was busy, and the link to GitHub ended");
    assert_eq!(links(2, 2).life(), Duration::from_secs(3));
}

#[test]
fn only_the_later_ways_expiry_reaches_the_row() {
    let mut links = links(8, 2);
    links.hold(secs(0), 1, bytes("earlier"), None);
    links.hold(secs(1), 1, bytes("later"), None);
    assert_eq!(*expired(&mut links, secs(3)), []);
    assert_eq!(links.counts().returns, 1, "the earlier way is gone");
    assert_eq!(*expired(&mut links, secs(3)), []);
    assert_eq!(*expired(&mut links, secs(4)), [Ended { forge: 1, why: EXPIRED_WHY }]);
    assert_eq!(links.counts().returns, 0);
}

#[test]
fn an_earlier_way_expires_silently_after_the_later_install_succeeded() {
    for later_at in [0, 1] {
        let mut links = links(8, 2);
        links.hold(secs(0), 1, bytes("earlier"), None);
        links.hold(secs(later_at), 1, bytes("later"), Some(bytes("/forges")));
        let taken = links.take(secs(later_at), 1, b"later").expect("the later link is live");
        assert_eq!(
            taken,
            ReturnTo { forge: 1, state: bytes("later"), back: Some(bytes("/forges")), until: secs(later_at + 3) }
        );
        assert_eq!(links.take(secs(later_at), 1, b"later"), None, "a state is used once");
        assert!(links.latest(1, Some(b"later")), "a consumed later state still supersedes");
        assert!(!links.latest(1, Some(b"earlier")));
        assert_eq!(links.ended(1, Some(b"earlier"), BUSY_WHY), None);
        assert_eq!(links.ended(1, Some(b"later"), BUSY_WHY), Some(Ended { forge: 1, why: BUSY_WHY }));
        assert_eq!(*expired(&mut links, secs(3)), []);
        assert_eq!(links.counts().returns, 0);
    }
}

#[test]
fn a_way_ends_only_for_a_held_state_of_its_own_forge() {
    let mut links = links(8, 2);
    links.hold(secs(0), 1, bytes("one"), None);
    assert_eq!(links.ended(1, None, BUSY_WHY), None, "a visit with no held state ends nothing");
    assert_eq!(links.ended(2, Some(b"one"), BUSY_WHY), None, "another forge has no latest");
    assert_eq!(links.ended(1, Some(b"unknown"), BUSY_WHY), None);
    assert!(links.latest(1, Some(b"one")));
}

#[test]
fn a_return_state_is_live_until_its_life_and_a_full_queue_evicts_its_oldest() {
    let mut links = links(2, 2);
    links.hold(secs(0), 1, bytes("a"), None);
    links.hold(secs(0), 1, bytes("b"), None);
    links.hold(secs(0), 1, bytes("c"), None);
    assert_eq!(links.counts().returns, 2);
    assert_eq!(links.take(secs(0), 1, b"a"), None, "the oldest was evicted");
    assert_eq!(links.take(secs(0), 2, b"b"), None, "another forge's");
    assert_eq!(links.take(secs(3), 1, b"b"), None, "at its life it is gone");
    assert!(links.take(secs(2), 1, b"c").is_some());
}

#[test]
fn expiry_pushes_at_most_the_room_it_is_given() {
    let mut links = links(8, 4);
    for forge in 1..=3 {
        links.hold(secs(0), forge, bytes("x"), None);
    }
    let mut out = Queue::with_capacity(8);
    links.expire(secs(3), 2, &mut out);
    assert_eq!(out.len(), 2);
    assert_eq!(links.counts().returns, 1, "the third waits for room");
    links.expire(secs(3), 0, &mut out);
    assert_eq!(links.counts().returns, 1);
    links.expire(secs(3), 8, &mut out);
    assert_eq!(out.len(), 3);
    assert_eq!(links.counts().returns, 0);
}

#[test]
fn a_manifest_page_is_served_until_its_life_and_used_once() {
    let mut links = links(2, 2);
    links.hold_page(secs(0), 1, bytes("state"), bytes("<form>"));
    assert_eq!(links.page(secs(2), 1, b"state"), Some(b"<form>".as_slice()));
    assert_eq!(links.page(secs(2), 1, b"state"), Some(b"<form>".as_slice()), "a reload serves it again");
    assert_eq!(links.page(secs(2), 2, b"state"), None);
    assert_eq!(links.page(secs(2), 1, b"other"), None);
    assert_eq!(links.page(secs(3), 1, b"state"), None, "at its life it is gone");
    assert!(!links.take_page(secs(2), 2, b"state"));
    assert!(links.take_page(secs(2), 1, b"state"));
    assert!(!links.take_page(secs(2), 1, b"state"));
    assert_eq!(links.counts().pages, 0);
}

#[test]
fn taking_a_page_drops_the_expired_ones_without_finding_them() {
    let mut links = links(4, 2);
    links.hold_page(secs(0), 1, bytes("old"), bytes("a"));
    links.hold_page(secs(2), 1, bytes("new"), bytes("b"));
    assert!(!links.take_page(secs(3), 1, b"old"));
    assert_eq!(links.counts().pages, 1);
    assert!(links.take_page(secs(3), 1, b"new"));
}

#[test]
fn a_full_page_queue_evicts_its_oldest_page() {
    let mut links = links(2, 2);
    links.hold_page(secs(0), 1, bytes("a"), bytes("1"));
    links.hold_page(secs(0), 1, bytes("b"), bytes("2"));
    links.hold_page(secs(0), 1, bytes("c"), bytes("3"));
    assert_eq!(links.counts().pages, 2);
    assert_eq!(links.page(secs(0), 1, b"a"), None);
    assert_eq!(links.page(secs(0), 1, b"b"), Some(b"2".as_slice()));
    assert_eq!(links.page(secs(0), 1, b"c"), Some(b"3".as_slice()));
}

#[test]
fn an_unused_page_expires_without_an_end_and_an_unused_state_expires_with_one() {
    let mut links = links(4, 2);
    links.hold_page(secs(0), 1, bytes("state"), bytes("<form>"));
    links.hold(secs(0), 1, bytes("state"), None);
    assert_eq!(links.next_deadline(), Some(secs(3)));
    assert_eq!(*expired(&mut links, secs(2)), []);
    assert_eq!(links.counts(), counts(1, 1, 0, 0));
    assert_eq!(*expired(&mut links, secs(3)), [Ended { forge: 1, why: EXPIRED_WHY }]);
    assert_eq!(links.counts(), counts(0, 0, 0, 0));
    assert_eq!(links.next_deadline(), None);
}

#[test]
fn a_waiting_visit_is_accepted_once_its_forge_is_free() {
    let mut links = links(4, 2);
    assert_eq!(links.wait(visit(1, 5, "s", secs(3))), Ok(()));
    assert!(!links.ready(&[1]));
    assert!(links.ready(&[2]));
    assert_eq!(*visits(&mut links, secs(1), &[1], 8), []);
    assert_eq!(links.counts().visits, 1, "a busy forge keeps the visit");
    assert_eq!(*visits(&mut links, secs(1), &[2], 8), [Due::Accept(visit(1, 5, "s", secs(3)))]);
    assert_eq!(links.counts().visits, 0);
}

#[test]
fn a_setup_visit_held_past_the_states_life_is_ended() {
    let mut links = links(4, 2);
    links.hold(secs(0), 1, bytes("s"), None);
    // The visit starts later than its state; its life still ends at the state's deadline.
    let taken = links.take(secs(1), 1, b"s").expect("live");
    assert_eq!(links.wait(Visit { until: taken.until, ..visit(1, 5, "s", secs(3)) }), Ok(()));
    assert_eq!(links.next_deadline(), Some(secs(3)));
    assert_eq!(*visits(&mut links, secs(2), &[1], 8), []);
    let dues = visits(&mut links, secs(3), &[1], 8);
    let [Due::Expired(late)] = &*dues else { panic!("expired") };
    assert_eq!(late.call, Token::new(5));
    assert_eq!(links.ended(late.forge, late.held.as_deref(), BUSY_WHY), Some(Ended { forge: 1, why: BUSY_WHY }));
    assert_eq!(links.counts().visits, 0);
}

#[test]
fn a_visit_at_its_deadline_is_expired_even_when_its_forge_is_free() {
    let mut links = links(4, 2);
    assert_eq!(links.wait(visit(1, 5, "s", secs(3))), Ok(()));
    assert_eq!(*visits(&mut links, secs(3), &[], 8), [Due::Expired(visit(1, 5, "s", secs(3)))]);
}

#[test]
fn a_forge_accepted_for_one_visit_keeps_the_next_waiting() {
    let mut links = links(4, 2);
    assert_eq!(links.wait(visit(1, 5, "a", secs(3))), Ok(()));
    assert_eq!(links.wait(visit(1, 6, "b", secs(3))), Ok(()));
    assert_eq!(links.wait(visit(2, 7, "c", secs(3))), Ok(()));
    assert_eq!(
        *visits(&mut links, secs(0), &[], 8),
        [Due::Accept(visit(1, 5, "a", secs(3))), Due::Accept(visit(2, 7, "c", secs(3)))]
    );
    assert_eq!(links.counts().visits, 1);
    assert_eq!(*visits(&mut links, secs(0), &[], 8), [Due::Accept(visit(1, 6, "b", secs(3)))]);
}

#[test]
fn visits_settle_at_most_the_room_they_are_given() {
    let mut links = links(4, 4);
    for forge in 1..=3 {
        assert_eq!(links.wait(visit(forge, 10 + u64::from(forge), "s", secs(3))), Ok(()));
    }
    assert_eq!(*visits(&mut links, secs(0), &[], 0), []);
    assert_eq!(visits(&mut links, secs(0), &[], 2).len(), 2);
    assert_eq!(links.counts().visits, 1);
}

#[test]
fn a_full_visit_queue_hands_the_visit_back() {
    let mut links = links(1, 2);
    assert_eq!(links.wait(visit(1, 5, "a", secs(3))), Ok(()));
    assert_eq!(links.wait(visit(1, 6, "b", secs(3))), Err(visit(1, 6, "b", secs(3))));
    assert_eq!(links.counts().visits, 1);
}

#[test]
fn an_install_during_the_engines_own_run_answers_its_link_once_the_run_ends() {
    let mut links = links(4, 2);
    assert_eq!(links.hold_install(secs(0), Token::new(93), 1), Ok(()));
    assert_eq!(*installs(&mut links, secs(0), &[1], &[1], 8), [], "the Install waits for the engine's run");
    assert_eq!(links.counts().installs, 1);
    assert!(!links.ready(&[1]));
    assert!(links.ready(&[]));
    assert_eq!(
        *installs(&mut links, secs(1), &[], &[], 8),
        [Due::Install(HeldInstall { run: Token::new(93), forge: 1, until: secs(3) })]
    );
    assert_eq!(links.counts().installs, 0);
}

#[test]
fn an_install_during_a_persons_run_answers_busy() {
    let mut links = links(4, 2);
    assert_eq!(links.hold_install(secs(0), Token::new(93), 1), Ok(()));
    assert_eq!(
        *installs(&mut links, secs(1), &[1], &[], 8),
        [Due::Busy(HeldInstall { run: Token::new(93), forge: 1, until: secs(3) })]
    );
}

#[test]
fn an_install_held_past_the_states_life_answers_busy() {
    let mut links = links(4, 2);
    assert_eq!(links.hold_install(secs(0), Token::new(93), 1), Ok(()));
    assert_eq!(links.next_deadline(), Some(secs(3)));
    assert_eq!(*installs(&mut links, secs(2), &[1], &[1], 8), []);
    assert_eq!(
        *installs(&mut links, secs(3), &[1], &[1], 8),
        [Due::Busy(HeldInstall { run: Token::new(93), forge: 1, until: secs(3) })]
    );
    assert_eq!(links.counts().installs, 0);
}

#[test]
fn installs_settle_at_most_the_room_they_are_given_and_one_per_forge_fits() {
    let mut links = links(4, 2);
    assert_eq!(links.hold_install(secs(0), Token::new(1), 1), Ok(()));
    assert_eq!(links.hold_install(secs(0), Token::new(2), 2), Ok(()));
    assert_eq!(links.hold_install(secs(0), Token::new(3), 3), Err(Token::new(3)), "the held queue is full");
    assert_eq!(*installs(&mut links, secs(0), &[], &[], 0), []);
    assert_eq!(installs(&mut links, secs(0), &[], &[], 1).len(), 1);
    assert_eq!(links.counts().installs, 1);
}

#[test]
fn forget_drops_every_link_of_the_forge_and_hands_back_its_held_runs() {
    let mut links = links(8, 4);
    for forge in [1, 2] {
        links.hold_page(secs(0), forge, bytes("p"), bytes("<form>"));
        links.hold(secs(0), forge, bytes("s"), None);
        assert_eq!(links.wait(visit(forge, 20 + u64::from(forge), "s", secs(3))), Ok(()));
        assert_eq!(links.hold_install(secs(0), Token::new(90 + u64::from(forge)), forge), Ok(()));
    }
    assert_eq!(links.counts(), counts(2, 2, 2, 2));
    assert_eq!(links.forget(1).as_ref(), [Token::new(91)]);
    assert_eq!(links.counts(), counts(1, 1, 1, 1));
    assert_eq!(links.page(secs(0), 1, b"p"), None);
    assert_eq!(links.page(secs(0), 2, b"p"), Some(b"<form>".as_slice()));
    assert!(!links.latest(1, Some(b"s")), "the forgotten forge has no latest way");
    assert!(links.latest(2, Some(b"s")));
    assert_eq!(links.take(secs(0), 1, b"s"), None);
    assert!(links.take(secs(0), 2, b"s").is_some());
    assert_eq!(links.forget(1).as_ref(), []);
    assert_eq!(*visits(&mut links, secs(0), &[], 8), [Due::Accept(visit(2, 22, "s", secs(3)))]);
}

#[test]
fn close_drops_everything_and_leaves_the_links_usable_within_their_bounds() {
    let mut links = links(1, 1);
    links.hold_page(secs(0), 1, bytes("p"), bytes("<form>"));
    links.hold(secs(0), 1, bytes("s"), None);
    assert_eq!(links.wait(visit(1, 5, "s", secs(3))), Ok(()));
    assert_eq!(links.hold_install(secs(0), Token::new(93), 1), Ok(()));
    links.close();
    assert_eq!(links.counts(), counts(0, 0, 0, 0));
    assert!(!links.latest(1, Some(b"s")));
    assert!(!links.ready(&[]));
    assert_eq!(links.next_deadline(), None);
    assert_eq!(links.life(), Duration::from_secs(3));
    assert_eq!(links.wait(visit(1, 6, "s", secs(3))), Ok(()), "the bound is the same room again");
    assert_eq!(links.wait(visit(1, 7, "s", secs(3))), Err(visit(1, 7, "s", secs(3))));
}

#[test]
fn the_next_deadline_is_the_earliest_of_every_kind() {
    let mut links = links(4, 4);
    assert_eq!(links.next_deadline(), None);
    assert_eq!(links.hold_install(secs(2), Token::new(1), 1), Ok(()));
    assert_eq!(links.next_deadline(), Some(secs(5)));
    assert_eq!(links.wait(visit(1, 5, "s", secs(4))), Ok(()));
    assert_eq!(links.next_deadline(), Some(secs(4)));
    links.hold(secs(0), 1, bytes("s"), None);
    assert_eq!(links.next_deadline(), Some(secs(3)));
    links.hold_page(secs(0), 1, bytes("p"), bytes("<form>"));
    assert_eq!(links.next_deadline(), Some(secs(3)));
    assert!(links.ready(&[]));
}
