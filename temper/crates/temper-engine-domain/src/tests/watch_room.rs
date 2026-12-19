//! Watch admission: the room follows the admitted streams and a place returns at its delivery terminal.
use super::documents::settle_documents;
use crate::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Request, WATCHES_PER_STREAM};
use jig_domain_core::{
    WatchRefusal,
    documents::{Watched, Window},
};
use jig_domain_people as people;
use jig_domain_views::End;
use skein_lib::{Env, List, Token};

const FIRST: u64 = 1_000;
const EXTRA: Token = Token::new(2_000);
const LATER: Token = Token::new(3_000);
// The shipped clients' watches: the browser's page and the terminal's.
const PAGE: u32 = 31;
const TERMINAL: u32 = 48;
const TWO_STREAMS: u32 = WATCHES_PER_STREAM * 2;
const THREE_PAGES: u32 = PAGE * 3;
const TWO_PAGES_AND_THE_TERMINAL: u32 = PAGE * 2 + TERMINAL;
const BATCH: u32 = 16; // Watches the journal takes before it settles.

/// A deployment of `streams` admitted streams with two signed-in parties, whose sign-ins are 10 and 20.
fn deployment(streams: u32) -> (Domain, Env<Limits>) {
    let mut limits = super::resume_fixture::limits();
    limits.streams = streams;
    let mut records = List::uncapped();
    for party in [1_u64, 2] {
        for row in [
            people::Stored::Person {
                number: party,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: party.to_be_bytes().into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::SignIn { number: sign_in(party), person: party, expires: skein_lib::Wall::from_nanos(100) },
        ] {
            records.push(crate::Record::Core(jig_domain_core::Record::People(row))).unwrap();
        }
    }
    super::resume_fixture::root_with_records(super::resume_fixture::config(7), &limits, records.as_slice())
}

fn sign_in(party: u64) -> u64 {
    party.checked_mul(10).unwrap()
}

/// What a settling sent about one watch, or about every watch when `only` is none.
#[derive(PartialEq, Eq, Debug)]
struct Seen {
    documents: u32,
    busy: u32,
    unwatched: u32,
}

impl Seen {
    const NONE: Seen = Seen { documents: 0, busy: 0, unwatched: 0 };

    fn add(&mut self, other: &Seen) {
        self.documents = self.documents.checked_add(other.documents).unwrap();
        self.busy = self.busy.checked_add(other.busy).unwrap();
        self.unwatched = self.unwatched.checked_add(other.unwatched).unwrap();
    }
}

fn wants(only: Option<Token>, watcher: Token) -> bool {
    match only {
        Some(one) => one == watcher,
        None => true,
    }
}

fn seen(requests: &[Request], only: Option<Token>) -> Seen {
    let mut seen = Seen::NONE;
    for request in requests {
        if let Request::Party(PartyRequest::Deliver(Delivery::Document { watcher, .. })) = request
            && wants(only, *watcher)
        {
            seen.add(&Seen { documents: 1, ..Seen::NONE });
        } else if let Request::Party(PartyRequest::WatchRefused { watcher, why: WatchRefusal::Busy }) = request
            && wants(only, *watcher)
        {
            seen.add(&Seen { busy: 1, ..Seen::NONE });
        } else if let Request::Party(PartyRequest::Deliver(Delivery::WatchEnded { watcher, why: End::Unwatched })) =
            request
            && wants(only, *watcher)
        {
            seen.add(&Seen { unwatched: 1, ..Seen::NONE });
        }
    }
    seen
}

fn send(domain: &mut Domain, env: &Env<Limits>, input: PartyInput) {
    crate::try_step(domain, env, Event::Party(input)).unwrap();
}

fn open(domain: &mut Domain, env: &Env<Limits>, party: u64, watcher: Token) {
    let input = PartyInput::Watch {
        watcher,
        sign_in: sign_in(party),
        subject: Watched::Frame,
        window: Window { rows: 1, after: None },
    };
    send(domain, env, input);
}

/// Opens one frame watch for `party` and settles: whether it was refused busy, and whether its document came.
fn watch(domain: &mut Domain, env: &Env<Limits>, party: u64, watcher: Token) -> (bool, bool) {
    open(domain, env, party, watcher);
    let seen = seen(&settle_documents(domain, env), Some(watcher));
    (seen.busy == 1, seen.documents == 1)
}

/// `party` opens `count` watches, settling after each batch the journal takes: each is admitted whole.
fn fill(domain: &mut Domain, env: &Env<Limits>, party: u64, count: u32) {
    let mut total = Seen::NONE;
    let mut from = 0;
    while from < count {
        let to = count.min(from.checked_add(BATCH).unwrap());
        for offset in from..to {
            open(domain, env, party, Token::new(FIRST.checked_add(u64::from(offset)).unwrap()));
        }
        let batch = seen(&settle_documents(domain, env), None);
        total.add(&batch);
        from = to;
    }
    assert_eq!((total.documents, total.busy), (count, 0), "every watch in the room is admitted whole");
}

/// The room is the admitted streams' watches, shared by every party: one more is refused busy.
#[test]
fn the_watch_room_follows_the_streams_and_is_shared_by_parties() {
    // (streams, watches held by party 1, the next watcher's party, is it refused)
    for (streams, held, party, refused) in [
        (1, WATCHES_PER_STREAM, 1, true),
        (1, WATCHES_PER_STREAM, 2, true),
        (1, WATCHES_PER_STREAM - 1, 2, false),
        (2, TWO_STREAMS, 2, true),
        // The small profile's two streams hold three browser pages: two open tabs and a third, or a reload.
        (2, THREE_PAGES, 2, false),
        // The stock deployment's eight streams hold two pages and the terminal's room beside them, and a ctl call.
        (8, TWO_PAGES_AND_THE_TERMINAL, 1, false),
    ] {
        let (mut domain, env) = deployment(streams);
        fill(&mut domain, &env, 1, held);
        let found = watch(&mut domain, &env, party, EXTRA);
        assert_eq!(found, (refused, !refused), "{streams} streams, {held} held, party {party}");
    }
}

/// A place returns when its watch ends, and a closing watch holds it until its delivery is taken.
#[test]
fn a_finished_watch_gives_its_place_back_only_when_its_delivery_is_taken() {
    for taken_first in [true, false] {
        let (mut domain, env) = deployment(1);
        fill(&mut domain, &env, 1, WATCHES_PER_STREAM);
        let first = Token::new(FIRST);
        assert!(watch(&mut domain, &env, 1, EXTRA).0, "the full room refuses busy");
        if taken_first {
            send(&mut domain, &env, PartyInput::Delivered { watcher: first });
        }
        send(&mut domain, &env, PartyInput::Unwatch { watcher: first });
        let closing = seen(&settle_documents(&mut domain, &env), Some(first));
        if taken_first {
            assert_eq!(closing.unwatched, 1, "the watch ends as unwatched");
            assert!(!watch(&mut domain, &env, 1, EXTRA).0, "the unwatch of a taken delivery gave its place back");
        } else {
            assert_eq!(closing.unwatched, 0, "Unwatch waits for its delivery terminal");
            assert!(watch(&mut domain, &env, 1, EXTRA).0, "the closing watch holds its place");
            send(&mut domain, &env, PartyInput::Delivered { watcher: first });
            let taken = seen(&settle_documents(&mut domain, &env), Some(first));
            assert_eq!(taken.unwatched, 1, "the watch ends as unwatched");
            assert!(!watch(&mut domain, &env, 1, LATER).0, "the delivery terminal released the place");
        }
    }
}
