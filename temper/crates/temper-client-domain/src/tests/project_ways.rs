//! The project's watched ways and open stop card (client/forge/records.md and client/pages/settings.md, 2).
use super::fixtures as f;
use crate::{
    Address, Domain, Event, Place, Request, pages,
    pages::project_ways::{self, State},
};
use jig_client::{Down, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

mod edit;

const OTHER: u32 = 17;
// client/forge/records.md bounds a path at 24 stops.
const STOPS: u32 = 24;
struct Fixture {
    root: Domain,
    watch: Token,
    dismissed: Token,
}

fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}
fn opened(out: &Queue<Request>, wanted: &Watchable) -> Option<Token> {
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && subject == wanted
        {
            return Some(*watch);
        }
    }
    None
}
fn fixture() -> Fixture {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me = f::start(&mut root, List::with_capacity(0));
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let mut frame = f::chats::me();
    frame.projects = List::from_boxed(Box::new([frame.projects.get(0).unwrap().clone(), f::project(OTHER, b"other")]));
    let session =
        up(&mut root, Up::Watched { watch: me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(frame))) });
    let want_facts = crate::forge::dismissed::watch(&f::limits().forge).unwrap();
    let dismissed = opened(&session, &want_facts).expect("signed-in party's dismissal watch");
    let out = go(&mut root, Address::Ask { project: f::PROJECT });
    let watch = opened(&out, &project_ways::watch(f::PROJECT, &f::limits().forge).unwrap()).expect("Ask ways watch");
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    Fixture { root, watch, dismissed }
}
fn path(branch: &[u8]) -> w::BranchPath {
    w::BranchPath {
        gathered: None,
        repository: Some(b"owner/repo".as_slice().into()),
        branch: branch.into(),
        stops: stops(),
    }
}
fn stops() -> List<w::Stop> {
    let mut stops = List::with_capacity(STOPS);
    for (actor, step, words) in [
        (w::Actor::Agent, w::PathStep::Produce, b"produce".as_slice()),
        (w::Actor::Person, w::PathStep::Review, b"review".as_slice()),
        (w::Actor::Bar, w::PathStep::Branch, b"main".as_slice()),
    ] {
        stops
            .push(w::Stop {
                needed: false,
                over: Box::default(),
                actor,
                step,
                words: words.into(),
                opens: w::Opens::Nothing,
                card: w::Card {
                    line: None,
                    who: b"The actor".as_slice().into(),
                    name: Box::default(),
                    facts: List::with_capacity(0),
                },
            })
            .unwrap();
    }
    stops
}
fn panel(project: u32) -> w::WaysPanel {
    w::WaysPanel {
        project,
        own: path(b"main"),
        rules: w::PathRules { rows: List::with_capacity(0), note: Box::default() },
        may_change: true,
        files: List::with_capacity(0),
        offered: List::with_capacity(0),
        gallery: List::with_capacity(0),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: None,
    }
}
fn show(f: &mut Fixture, panel: &w::WaysPanel) -> Queue<Request> {
    family(f, wire::FORGE, wire::CLIENT_VERSION, wire::ways_panel(panel))
}
fn family(f: &mut Fixture, family: u16, version: u32, bytes: Box<[u8]>) -> Queue<Request> {
    up(
        &mut f.root,
        Up::FamilyDelivered { watch: f.watch, record: jig_client::Family { family, version, bytes }, digest: [0; 32] },
    )
}
fn page_event(f: &mut Fixture, event: pages::Event) -> Queue<pages::Request> {
    let mut out = Queue::uncapped();
    pages::step(&mut f.root.pages, &f::env(&f::limits()), &f.root.client, event, &mut out);
    out
}
fn act(f: &mut Fixture, act: pages::Act) -> Queue<pages::Request> {
    page_event(f, pages::Event::Act { act })
}
fn closed(out: &Queue<Request>, wanted: Token) -> bool {
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
            && *watch == wanted
        {
            return true;
        }
    }
    false
}

#[test]
fn ways_watch_has_project_scope_and_the_pages_lifetime() {
    let Watchable::Family { scope, window, record } = project_ways::watch(f::PROJECT, &f::limits().forge).unwrap()
    else {
        panic!("family watch");
    };
    assert_eq!(scope, c::Scope::Project(f::PROJECT));
    assert_eq!(window, c::Window { rows: 0, after: None });
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(
        &wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch,
        &w::Watch::Ways(w::WaysSubject { project: f::PROJECT })
    );
    for address in [Address::Ask { project: f::PROJECT }, Address::Settings { project: f::PROJECT }] {
        for (input, closing) in [
            (Event::Went { place: Place::Address(Address::Home { project: f::PROJECT }) }, false),
            (Event::Went { place: Place::Address(Address::Ask { project: OTHER }) }, true),
            (Event::Went { place: Place::Address(Address::Settings { project: OTHER }) }, true),
            (Event::Went { place: Place::Missing }, true),
        ] {
            let mut f = fixture();
            go(&mut f.root, address.clone());
            assert_eq!(f.root.pages().project_ways().unwrap().state(), &State::Loading);
            assert_eq!(f.root.pages().project_ways().unwrap().path(), None);
            let out = event(&mut f.root, input);
            assert_eq!(closed(&out, f.watch), closing);
        }
    }
    let mut f = fixture();
    show(&mut f, &panel(f::PROJECT));
    act(&mut f, pages::Act::WayStop { project: f::PROJECT, stop: 0 });
    for address in [
        Address::Settings { project: f::PROJECT },
        Address::Ask { project: f::PROJECT },
        Address::Settings { project: f::PROJECT },
    ] {
        let page = f.root.pages().project_ways().unwrap();
        let before = (page.path().cloned(), page.open());
        let out = go(&mut f.root, address);
        assert!(!closed(&out, f.watch));
        let page = f.root.pages().project_ways().unwrap();
        assert_eq!((page.path().cloned(), page.open()), before);
        assert_eq!(f.root.pages().project_ways().unwrap().open(), Some(0));
        act(&mut f, pages::Act::WayStop { project: OTHER, stop: 1 });
        assert_eq!(f.root.pages().project_ways().unwrap().open(), Some(0));
    }
    let home = go(&mut f.root, Address::Home { project: f::PROJECT });
    let subject = project_ways::watch(f::PROJECT, &f::limits().forge).unwrap();
    assert!(!closed(&home, f.watch) && opened(&home, &subject).is_none());
    let left = go(&mut f.root, Address::Accounts);
    assert!(closed(&left, f.watch));
    up(&mut f.root, Up::WatchEnded { watch: f.watch, end: c::WatchEnd::Closed });
    let out = go(&mut f.root, Address::Settings { project: f::PROJECT });
    let watch =
        opened(&out, &project_ways::watch(f::PROJECT, &f::limits().forge).unwrap()).expect("Settings ways watch");
    assert_ne!(watch, f.watch);
    up(&mut f.root, Up::Watched { watch, event: c::WatchEvent::Opened });
    let out = go(&mut f.root, Address::Home { project: f::PROJECT });
    assert!(!closed(&out, watch) && opened(&out, &subject).is_none());
    let out = go(&mut f.root, Address::Accounts);
    assert!(closed(&out, watch));
}

#[test]
fn wrong_project_invalid_or_ended_documents_end_the_watch() {
    for (family_id, version, bytes) in [
        (wire::FORGE, wire::CLIENT_VERSION, wire::ways_panel(&panel(OTHER))),
        (wire::FORGE, wire::CLIENT_VERSION, Box::from(b"undecodable".as_slice())),
        (wire::FORGE, wire::CLIENT_VERSION.checked_add(1).unwrap(), wire::ways_panel(&panel(f::PROJECT))),
    ] {
        let mut f = fixture();
        show(&mut f, &panel(f::PROJECT));
        family(&mut f, family_id, version, bytes);
        let page = f.root.pages().project_ways().unwrap();
        assert_eq!(page.state(), &State::Ended);
        assert!(page.path().is_none());
        assert_eq!(page.open(), None);
    }
    let mut f = fixture();
    up(&mut f.root, Up::WatchEnded { watch: f.watch, end: c::WatchEnd::SubjectEnded });
    assert_eq!(f.root.pages().project_ways().unwrap().state(), &State::Ended);
}

#[test]
fn stop_cards_switch_in_place() {
    use pages::Act::WayStop;
    for (name, actions, open) in [
        ("close stop", [WayStop { project: f::PROJECT, stop: 0 }].as_slice(), None),
        ("move stop", [WayStop { project: f::PROJECT, stop: 1 }].as_slice(), Some(1)),
        ("bar", [WayStop { project: f::PROJECT, stop: 2 }].as_slice(), Some(0)),
        ("past path", [WayStop { project: f::PROJECT, stop: 3 }].as_slice(), Some(0)),
        ("other project's stop", [WayStop { project: OTHER, stop: 1 }].as_slice(), Some(0)),
    ] {
        let mut f = fixture();
        assert!(act(&mut f, WayStop { project: f::PROJECT, stop: 0 }).is_empty());
        show(&mut f, &panel(f::PROJECT));
        assert!(act(&mut f, WayStop { project: f::PROJECT, stop: 0 }).is_empty());
        assert_eq!(f.root.pages().project_ways().unwrap().open(), Some(0), "opens: {name}");
        for action in actions {
            assert!(act(&mut f, action.clone()).is_empty(), "{name}");
        }
        let page = f.root.pages().project_ways().unwrap();
        assert_eq!(page.open(), open, "{name}");
        assert_eq!(f.root.pages().address(), &Address::Ask { project: f::PROJECT });
    }
}

#[derive(Clone, Copy, Debug)]
enum Refresh {
    Same,
    Words,
    Actor,
    Card,
    Branch,
    FewerStops,
}
#[test]
fn later_documents_keep_only_the_same_stops_card() {
    for (change, open) in [
        (Refresh::Same, Some(0)),
        (Refresh::Words, None),
        (Refresh::Actor, None),
        (Refresh::Card, Some(0)),
        (Refresh::Branch, Some(0)),
        (Refresh::FewerStops, None),
    ] {
        let mut f = fixture();
        let first = panel(f::PROJECT);
        show(&mut f, &first);
        act(&mut f, pages::Act::WayStop { project: f::PROJECT, stop: 0 });
        let mut next = first;
        let mut path = next.own;
        match change {
            Refresh::Same => {}
            Refresh::Words | Refresh::Actor | Refresh::Card => {
                let mut stop = path.stops.get(1).unwrap().clone();
                match change {
                    Refresh::Words => stop.words = b"changed words".as_slice().into(),
                    Refresh::Actor => stop.actor = w::Actor::Code,
                    Refresh::Card => {
                        let mut card = stop.card;
                        card.who = b"New details".as_slice().into();
                        stop.card = card;
                    }
                    Refresh::Same | Refresh::Branch | Refresh::FewerStops => unreachable!(),
                }
                *path.stops.get_mut(1).unwrap() = stop;
            }
            Refresh::Branch => path.branch = b"new branch".as_slice().into(),
            Refresh::FewerStops => path.stops = List::from_boxed(Box::new([path.stops.get(0).unwrap().clone()])),
        }
        next.own = path;
        show(&mut f, &next);
        let page = f.root.pages().project_ways().unwrap();
        assert_eq!(page.open(), open, "{change:?}");
    }
}
