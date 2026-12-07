//! Unreleased addresses at the root's four navigation entrances (temper/docs/design/client/root.md, 1.3).
use super::fixtures as f;
use crate::{Action, Address, Domain, Event, Place, Request, Unreleased, address, pages};
use jig_client::{Down, Readable, UnlinkedRequest, contract as c};
use skein_lib::{List, Queue};

const HOME: Address = Address::Home { project: f::PROJECT };
const REMEMBERED: Unreleased = Unreleased { remembered: true, ..Unreleased::NONE };
const TOLD: Unreleased = Unreleased { told: true, ..Unreleased::NONE };

#[derive(Clone, Copy, Debug)]
enum Entry {
    Start,
    Went,
    Returned,
    Go,
}
const ENTRIES: [Entry; 4] = [Entry::Start, Entry::Went, Entry::Returned, Entry::Go];

fn enter(entry: Entry, path: &[u8], flags: Unreleased) -> (Domain, Queue<Request>) {
    let place = address::parse(path);
    let Place::Address(address) = place.clone() else { panic!("a reserved page address: {place:?}") };
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    if flags != Unreleased::NONE {
        root.release_for_tests(flags);
    }
    let mut out = Queue::uncapped();
    let first = if let Entry::Start = entry { address.clone() } else { Address::Accounts };
    let me = f::start_at_into(&mut root, List::uncapped(), first, &mut out);
    f::confirm_project(&mut root, me, f::PARTY, &mut out);
    let event = match entry {
        Entry::Start => return (root, out),
        Entry::Went => Event::Went { place },
        Entry::Returned => Event::Returned { place },
        Entry::Go => Event::Act { action: Action::Pages(pages::Act::Go { address }) },
    };
    step(&mut root, event, &mut out);
    (root, out)
}

fn step(root: &mut Domain, event: Event, out: &mut Queue<Request>) {
    crate::step(root, &f::env(&f::limits()), event, out);
}

fn shown(out: &Queue<Request>) -> Option<(&Address, bool)> {
    for request in out {
        if let Request::Show { address, replace } = request {
            return Some((address, *replace));
        }
    }
    None
}

fn page_requests(out: &Queue<Request>) -> (bool, bool) {
    let mut notes = false;
    let mut devices = false;
    let devices_subject = crate::forge::devices::watch(f::limits().forge).unwrap();
    for request in out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request {
            if let Down::Read { what: Readable::Jig(c::Read::Notes { .. }), .. } = down {
                notes = true;
            }
            if let Down::Open { subject, .. } = down {
                devices |= subject == &devices_subject;
            }
        }
    }
    (notes, devices)
}

#[test]
fn hidden_addresses_replace_with_home_without_page_requests() {
    for entry in ENTRIES {
        for (path, flags) in [
            ("/remembered", Unreleased::NONE),
            ("/told", Unreleased::NONE),
            ("/remembered", TOLD),
            ("/told", REMEMBERED),
        ] {
            let (mut root, mut out) = enter(entry, path.as_bytes(), flags);
            let case = (entry, path, flags);
            assert_eq!(shown(&out), Some((&HOME, true)), "{case:?}");
            assert_eq!(root.pages().address(), &Address::AllHome, "{case:?}");
            step(&mut root, Event::Went { place: Place::Address(HOME) }, &mut out);
            assert_eq!(root.pages().address(), &HOME, "{case:?}");
            assert_eq!(page_requests(&out), (false, false), "{case:?}: notes read, devices watch");
        }
    }
}

#[test]
fn released_addresses_open_the_page_and_send_its_requests() {
    for entry in ENTRIES {
        for (path, flags, expected, requests) in [
            (b"/remembered".as_slice(), REMEMBERED, Address::Remembered, (true, false)),
            (b"/told", TOLD, Address::Told, (false, true)),
        ] {
            let (mut root, mut out) = enter(entry, path, flags);
            if let Entry::Go = entry {
                // The shell follows the Show from a typed Go with a Went.
                assert_eq!(root.pages().address(), &Address::Accounts);
                assert_eq!(shown(&out), Some((&expected, false)));
                assert_eq!(page_requests(&out), (false, false));
                step(&mut root, Event::Went { place: Place::Address(expected.clone()) }, &mut out);
            } else {
                assert_eq!(shown(&out), None);
            }
            assert_eq!(root.pages().address(), &expected, "{entry:?}");
            assert_eq!(page_requests(&out), requests, "{entry:?} {expected:?}: notes read, devices watch");
        }
    }
}
