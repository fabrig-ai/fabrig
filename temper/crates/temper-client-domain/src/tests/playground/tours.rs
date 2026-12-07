use super::{CSV, CUE, act, answer, event, f, with_model};
use crate::tests::{connect::reply, deployment::reads, forges::forges_document_at};
use crate::{Action, Address, Domain, Event, Place, PlaygroundAct, Request, Step, forge, pages::Act};
use jig_client::{Ask, Down, Readout, UnlinkedRequest, Up, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

const OTHER: u32 = f::PROJECT + 1;
const FIRST_NAME: &[u8] = b"widget-csv";
const SECOND_NAME: &[u8] = b"dark-theme";
const SECOND_REQUEST: &[u8] = b"Add a dark theme to widget";
const TITLE: &[u8] = b"Request a change";
const POINT_AT: &[u8] = b"Look at the waiting offer.";
const LENGTH: &[u8] = b"About a minute";
const CHAT: u64 = 29;
const OFFER: u32 = 4;
const FIRST_REACHED: u32 = 3;
const NEXT_REACHED: u32 = 5;
const ONE: usize = 1; // One command or replacement read per act or invalidation.
const NO_SHOW: &[&Address] = &[];
const HOME: Address = Address::Home { project: f::PROJECT };
const OTHER_HOME: Address = Address::Home { project: OTHER };

struct Session {
    root: Domain,
    watch: Token,
}

fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}

fn control(root: &mut Domain, act: PlaygroundAct) -> Queue<Request> {
    event(root, Event::Act { action: Action::Playground(act) })
}

fn start_tour(root: &mut Domain) -> Queue<Request> {
    control(root, PlaygroundAct::StartTour { name: FIRST_NAME.into() })
}

fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}

fn opened(address: Address) -> Session {
    let (mut root, me, _, out) = with_model(address);
    let mut frame = root.pages().me(root.client()).unwrap().clone();
    let mut other = frame.projects.get(0).unwrap().clone();
    other.project = OTHER;
    frame.projects = List::from_boxed(Box::new([frame.projects.get(0).unwrap().clone(), other]));
    up(&mut root, Up::Watched { watch: me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(frame))) });
    let forges = forge::forges::watch(&f::limits().forge).unwrap();
    for request in &out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } } } =
            request
            && *subject == forges
        {
            return Session { root, watch: *watch };
        }
    }
    panic!("the Forges watch opens with me");
}

fn forges(session: &mut Session, revision: u32, linked: bool) -> Queue<Request> {
    let record = forges_document_at(&[w::Mode::Fake], linked, revision);
    let digest = skein_lib::state_digest(&record.bytes);
    up(&mut session.root, Up::FamilyDelivered { watch: session.watch, record, digest })
}

fn read_in(out: &Queue<Request>) -> Token {
    let reads = reads(out, &w::Read::Playground);
    let [read] = reads.as_slice() else { panic!("exactly one playground read, got {reads:?}") };
    *read
}

fn deliver(root: &mut Domain, read: Token, record: Option<Box<[u8]>>) -> Queue<Request> {
    up(root, Up::ReadDone { read, result: Readout::Family { family: wire::FORGE, record } })
}

fn tour(name: &[u8], request: &[u8], revision: Option<u32>) -> w::PlaygroundTour {
    w::PlaygroundTour {
        name: name.into(),
        title: TITLE.into(),
        length: LENGTH.into(),
        request: request.into(),
        steps: List::from_boxed(Box::new([w::TourStep {
            title: TITLE.into(),
            words: POINT_AT.into(),
            points_at: Some(w::TourPoint::Offer),
            when: w::TourWhen::Offer,
            panel: None,
        }])),
        started: revision.is_some(),
        reached: reached_record(revision),
        chat: None,
        work: None,
    }
}

fn reached_record(revision: Option<u32>) -> Option<w::TourReached> {
    Some(w::TourReached {
        step: 1,
        revision: revision?,
        focus: Some(w::TourFocus::Offer(w::TourOffer { chat: CHAT, offer: OFFER })),
        since: None,
    })
}

fn record(first: Option<u32>, second: Option<u32>) -> Box<[u8]> {
    let mut parts = wire::decode_playground_answer(&answer(CUE), &w::CEILINGS).unwrap();
    parts.tours = List::from_boxed(Box::new([tour(FIRST_NAME, CSV, first), tour(SECOND_NAME, SECOND_REQUEST, second)]));
    wire::playground_answer(&parts)
}

fn with_tours(address: Address) -> Session {
    let mut session = opened(address);
    let read = read_in(&forges(&mut session, 0, false));
    deliver(&mut session.root, read, Some(record(None, None)));
    session
}

fn shows(out: &Queue<Request>) -> List<&Address> {
    let mut shown = List::uncapped();
    for r in out {
        if let Request::Show { address, .. } = r {
            shown.push(address).unwrap();
        }
    }
    shown
}

fn shows_once(out: &Queue<Request>, expected: &Address, replace: bool) {
    let mut shown = None;
    for request in out {
        if let Request::Show { address, replace } = request {
            assert!(shown.is_none(), "one address change");
            shown = Some((address, *replace));
        }
    }
    assert_eq!(shown, Some((expected, replace)));
}

fn sent(out: &Queue<Request>) -> List<(Token, c::Scope, w::Request)> {
    let mut calls = List::uncapped();
    for r in out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { attempt, request, .. } } } = r {
            let Ask::Family { scope, record } = request else { panic!("expected a typed forge command") };
            assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
            calls
                .push((*attempt, *scope, wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request))
                .unwrap();
        }
    }
    calls
}

fn armed(root: &mut Domain) -> Token {
    sent(&start_tour(root)).get(0).expect("tour arm").0
}

fn start_chat_words(out: &Queue<Request>) -> (u32, Box<[u8]>) {
    let requests = sent(out);
    let [(_, c::Scope::Project(project), w::Request::StartChat(chat))] = requests.as_slice() else {
        panic!("one copy chat, got {requests:?}");
    };
    assert_eq!(*project, chat.project);
    (chat.project, chat.words.clone())
}

#[test]
fn a_tour_read_features_mapped_progress_without_redirecting() {
    let mut session = opened(HOME);
    act(&mut session.root, Act::OpenDashboard { project: f::PROJECT });
    let read = read_in(&forges(&mut session, NEXT_REACHED, false));
    let out = deliver(&mut session.root, read, Some(record(Some(NEXT_REACHED), Some(FIRST_REACHED))));
    let root = &session.root;
    assert_eq!(shows(&out).as_slice(), NO_SHOW);
    assert_eq!(root.pages().address(), &HOME);
    assert_eq!(root.pages().home().unwrap().mode(), crate::pages::home::Mode::Dashboard);
    assert!(root.playground_guide_open());
    assert_eq!(
        root.playground_tour(),
        Some(&forge::PlaygroundTour {
            name: FIRST_NAME.into(),
            title: TITLE.into(),
            length: LENGTH.into(),
            request: CSV.into(),
            steps: Box::new([forge::TourStep {
                title: TITLE.into(),
                words: POINT_AT.into(),
                points_at: Some(forge::TourPoint::Offer),
                when: forge::TourWhen::Offer,
                panel: None,
            }]),
            started: true,
            reached: Some(forge::TourReached {
                step: 1,
                revision: NEXT_REACHED,
                focus: Some(forge::TourFocus::Offer { chat: CHAT, offer: OFFER }),
                since: None,
            }),
            chat: None,
            work: None,
        }),
    );
}

#[test]
fn the_same_fake_row_rereads_only_on_revision_change() {
    let mut session = with_tours(HOME);
    let changed = forges(&mut session, FIRST_REACHED, false);
    assert_eq!(reads(&changed, &w::Read::Playground).as_slice().len(), ONE);
    let unchanged = forges(&mut session, FIRST_REACHED, true);
    assert!(reads(&unchanged, &w::Read::Playground).is_empty());
}

#[test]
fn closing_a_guide_keeps_progress_until_new_revision() {
    let mut session = with_tours(HOME);
    let first = read_in(&forges(&mut session, FIRST_REACHED, false));
    deliver(&mut session.root, first, Some(record(Some(FIRST_REACHED), None)));
    control(&mut session.root, PlaygroundAct::CloseGuide);
    // An arm invalidates the read as well, but it does not reach a step.
    let same_revision = FIRST_REACHED + 1;
    let same = read_in(&forges(&mut session, same_revision, false));
    deliver(&mut session.root, same, Some(record(Some(FIRST_REACHED), None)));
    assert!(!session.root.playground_guide_open());
    let reopened = control(&mut session.root, PlaygroundAct::OpenGuide);
    assert_eq!(sent(&reopened).as_slice(), []);
    assert!(session.root.playground_guide_open());
    assert_eq!(session.root.playground_tour().unwrap().reached.as_ref().unwrap().revision, FIRST_REACHED);
    control(&mut session.root, PlaygroundAct::CloseGuide);
    let reached = read_in(&forges(&mut session, NEXT_REACHED, false));
    deliver(&mut session.root, reached, Some(record(Some(NEXT_REACHED), None)));
    assert!(session.root.playground_guide_open());
}

#[test]
fn tour_arm_acknowledgement_drafts_but_only_send_starts_chat() {
    let mut session = with_tours(HOME);
    let root = &mut session.root;
    let arming = start_tour(root);
    assert_eq!(shows(&arming).as_slice(), NO_SHOW);
    let calls = sent(&arming);
    let [(attempt, scope, request)] = calls.as_slice() else { panic!("one tour arm, got {calls:?}") };
    assert_eq!(*scope, c::Scope::Own);
    assert_eq!(*request, w::Request::StartTour(w::StartTour { project: f::PROJECT, name: FIRST_NAME.into() }));
    let opened = reply(root, *attempt, w::Outcome::TourStarted);
    assert_eq!(shows(&opened).as_slice(), [&Address::NewChat]);
    assert_eq!(sent(&opened).as_slice(), []);
    let went = go(root, Address::NewChat);
    assert_eq!(sent(&went).as_slice(), []);
    assert!(!root.playground_guide_open());
    assert_eq!(root.pages().chats().unwrap().words.as_ref(), CSV);
    let (project, words) = start_chat_words(&act(root, Act::StartChat));
    assert_eq!((project, words.as_ref()), (f::PROJECT, CSV));
}

#[test]
fn a_refused_arm_returns_to_the_guide_without_chat() {
    let mut session = with_tours(HOME);
    let root = &mut session.root;
    let attempt = armed(root);
    control(root, PlaygroundAct::CloseGuide);
    let out = reply(root, attempt, w::Outcome::TourRefused);
    assert_eq!(shows(&out).as_slice(), NO_SHOW);
    assert_eq!(sent(&out).as_slice(), []);
    assert!(root.playground_tour_failed());
    assert!(root.playground_guide_open());
    assert!(root.playground_tour().is_none());
    assert!(!root.forge().playground().unwrap().tours[0].started);
}

#[test]
fn suggestions_select_tour_request_indices_not_widget_cues() {
    for (cue, words) in [(0, CSV), (1, SECOND_REQUEST)] {
        let mut session = with_tours(Address::NewChat);
        let (project, sent) = start_chat_words(&act(&mut session.root, Act::Suggest { cue }));
        assert_eq!((project, sent.as_ref()), (f::PROJECT, words));
    }
}

#[test]
fn a_project_navigation_supersedes_pending_tour_prefill() {
    for ack_first in [false, true] {
        let mut session = with_tours(HOME);
        let root = &mut session.root;
        let attempt = armed(root);
        if ack_first {
            reply(root, attempt, w::Outcome::TourStarted);
            go(root, OTHER_HOME);
        } else {
            act(root, Act::Go { address: OTHER_HOME });
            // A late arm receipt must not compete with the other project's navigation.
            assert_eq!(shows(&reply(root, attempt, w::Outcome::TourStarted)).as_slice(), NO_SHOW);
            go(root, OTHER_HOME);
        }
        go(root, Address::NewChat);
        assert_eq!(root.pages().project(), Some(OTHER));
        assert!(root.pages().chats().unwrap().words.is_empty());
        assert!(!root.playground_guide_open());
    }
}

#[test]
fn changing_project_discards_the_tour_draft_in_the_shared_composer() {
    let mut session = with_tours(Address::NewChat);
    let root = &mut session.root;
    let attempt = armed(root);
    reply(root, attempt, w::Outcome::TourStarted);
    act(root, Act::Project { project: OTHER });
    go(root, Address::NewChat);
    assert_eq!(root.pages().project(), Some(OTHER));
    assert!(root.pages().chats().unwrap().words.is_empty());
    assert!(!root.playground_guide_open());
}

#[test]
fn reset_discards_the_pending_prefill_and_opens_forge_only() {
    let mut session = with_tours(HOME);
    let root = &mut session.root;
    let attempt = armed(root);
    reply(root, attempt, w::Outcome::TourStarted);
    let leaving = event(root, Event::Act { action: Action::Forge(forge::Act::EndPlayground) });
    let commands = sent(&leaving);
    let [(end, _, w::Request::EndPlayground)] = commands.as_slice() else { panic!("one end, got {commands:?}") };
    let reset = reply(root, *end, w::Outcome::Reset);
    assert_eq!(sent(&reset).as_slice(), []);
    assert_eq!(shows(&reset).as_slice(), [&Address::Welcome { step: Step::Forge { forge: None } }]);
    go(root, Address::NewChat);
    assert!(root.pages().chats().unwrap().words.is_empty());
    assert!(!root.playground_guide_open());
}

#[test]
fn start_over_sends_one_fresh_start_only_after_reset() {
    for via_read in [false, true] {
        let mut session = with_tours(HOME);
        let leaving = control(&mut session.root, PlaygroundAct::StartOver);
        let requests = sent(&leaving);
        let [(attempt, c::Scope::Deployment, w::Request::EndPlayground)] = requests.as_slice() else {
            panic!("one end before reset, got {requests:?}");
        };
        assert_eq!(sent(&control(&mut session.root, PlaygroundAct::StartOver)).as_slice(), []);
        let reset = if via_read {
            let read = read_in(&forges(&mut session, NEXT_REACHED, false));
            deliver(&mut session.root, read, None)
        } else {
            reply(&mut session.root, *attempt, w::Outcome::Reset)
        };
        let requests = sent(&reset);
        let [(start, c::Scope::Deployment, w::Request::StartPlayground)] = requests.as_slice() else {
            panic!("one new start after reset, got {requests:?}");
        };
        assert_ne!(start, attempt);
        let welcome = Address::Welcome { step: Step::WelcomeAsked };
        shows_once(&reset, &welcome, false);
        go(&mut session.root, welcome);
        assert_eq!(sent(&reply(&mut session.root, *attempt, w::Outcome::Reset)).as_slice(), []);
        assert!(!session.root.playground_guide_open());

        let read = read_in(&reply(&mut session.root, *start, w::Outcome::Running));
        let arrived = deliver(&mut session.root, read, Some(record(None, None)));
        shows_once(&arrived, &HOME, true);
    }
}
