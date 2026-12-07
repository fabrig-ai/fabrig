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
    me: Token,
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
            return Session { root, watch: *watch, me };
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

const FRESH: Address = Address::Home { project: OTHER };
const OLD_DRAFT: &[u8] = b"A draft in the replaced world";

fn held(root: &Domain, failed: bool) {
    assert!(root.playground_restart_held(), "the previous frame is held");
    assert_eq!(root.playground_restart_failed(), failed);
    assert!(!root.playground_guide_open(), "the old guide is closed");
    assert!(root.playground_tour().is_none(), "no surviving foreground tour");
    assert!(root.pages().chats().is_none(), "no surviving composer");
}

fn membership(session: &mut Session, frame: c::Me) -> Queue<Request> {
    up(
        &mut session.root,
        Up::Watched { watch: session.me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(frame))) },
    )
}

fn one_send(out: &Queue<Request>, expected: w::Request) -> Token {
    let requests = sent(out);
    let [(key, c::Scope::Deployment, act)] = requests.as_slice() else { panic!("one deployment act: {requests:?}") };
    assert_eq!(*act, expected);
    *key
}

#[test]
fn start_over_sends_one_fresh_start_only_after_reset() {
    for via_read in [false, true] {
        let mut session = with_tours(Address::NewChat);
        let old_read = read_in(&forges(&mut session, FIRST_REACHED, false));
        deliver(&mut session.root, old_read, Some(record(Some(FIRST_REACHED), None)));
        act(&mut session.root, Act::ChatWords { words: OLD_DRAFT.into() });
        assert_eq!(session.root.pages().chats().unwrap().words.as_ref(), OLD_DRAFT);
        let mut me = session.root.pages().me(session.root.client()).unwrap().clone();
        let fresh = me.projects.get(1).unwrap().clone();
        let leaving = control(&mut session.root, PlaygroundAct::StartOver);
        let end = one_send(&leaving, w::Request::EndPlayground);
        held(&session.root, false);
        assert_eq!(shows(&leaving).as_slice(), NO_SHOW);
        let blocked = act(&mut session.root, Act::Go { address: OTHER_HOME });
        assert!(blocked.is_empty(), "no ordinary action reads or selects from the old frame");
        assert!(go(&mut session.root, HOME).is_empty(), "history is held too");
        assert!(sent(&control(&mut session.root, PlaygroundAct::StartOver)).is_empty());

        me.projects.clear();
        let gap = membership(&mut session, me.clone());
        assert_eq!(shows(&gap).as_slice(), NO_SHOW);
        assert!(sent(&gap).is_empty(), "losing membership does not prove a reset");
        held(&session.root, false);

        let before_reset = read_in(&forges(&mut session, NEXT_REACHED, false));
        let reset = if via_read {
            deliver(&mut session.root, before_reset, None)
        } else {
            reply(&mut session.root, end, w::Outcome::Reset)
        };
        let start = one_send(&reset, w::Request::StartPlayground);
        assert_ne!(start, end);
        assert_eq!(shows(&reset).as_slice(), NO_SHOW);
        held(&session.root, false);
        assert!(sent(&reply(&mut session.root, end, w::Outcome::Reset)).is_empty());
        assert!(deliver(&mut session.root, before_reset, Some(record(Some(NEXT_REACHED), None))).is_empty());

        let read = read_in(&reply(&mut session.root, start, w::Outcome::Running));
        let mut answer = wire::decode_playground_answer(&record(None, None), &w::CEILINGS).unwrap();
        answer.project = Some(OTHER);
        let running = deliver(&mut session.root, read, Some(wire::playground_answer(&answer)));
        assert_eq!(shows(&running).as_slice(), NO_SHOW);
        assert!(sent(&running).is_empty());
        held(&session.root, false);

        me.projects.push(fresh).unwrap();
        let arrived = membership(&mut session, me);
        shows_once(&arrived, &FRESH, true);
        assert!(!session.root.playground_restart_held());
        assert_eq!(session.root.pages().address(), &FRESH);
        assert!(session.root.pages().home().is_some());
        assert!(session.root.playground_guide_open(), "fresh arrival guide on Home, not on Welcome");
        assert!(session.root.playground_tour().is_none(), "new world has no reached tour");
        go(&mut session.root, Address::NewChat);
        assert!(session.root.pages().chats().unwrap().words.is_empty());
    }
}

#[test]
fn a_refused_restart_retries_only_the_start() {
    let Session { mut root, .. } = with_tours(HOME);
    let end = one_send(&control(&mut root, PlaygroundAct::StartOver), w::Request::EndPlayground);
    let start = one_send(&reply(&mut root, end, w::Outcome::Reset), w::Request::StartPlayground);
    let refusal = w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::Account });
    let failed = reply(&mut root, start, refusal.clone());
    let read = read_in(&failed);
    assert_eq!(shows(&failed).as_slice(), NO_SHOW);
    held(&root, true);
    assert_eq!(root.playground_restart_failure(), Some(&forge::playground::StartFailure::Account));
    deliver(&mut root, read, None);
    held(&root, true);
    let retry = control(&mut root, PlaygroundAct::StartOver);
    assert_ne!(one_send(&retry, w::Request::StartPlayground), start);
    assert_eq!(shows(&retry).as_slice(), NO_SHOW);
    held(&root, false);
    assert!(sent(&control(&mut root, PlaygroundAct::StartOver)).is_empty());
    reply(&mut root, start, refusal);
    held(&root, false);
}

#[test]
fn an_unconfirmed_end_retries_only_the_end() {
    let Session { mut root, .. } = with_tours(HOME);
    let end = one_send(&control(&mut root, PlaygroundAct::StartOver), w::Request::EndPlayground);
    let read = read_in(&reply(&mut root, end, w::Outcome::Unknown));
    let before = up(&mut root, Up::ReadDone { read, result: Readout::Limit });
    assert!(sent(&before).is_empty(), "an unavailable read is not a reset");
    assert_eq!(shows(&before).as_slice(), NO_SHOW);
    held(&root, true);
    let again = one_send(&control(&mut root, PlaygroundAct::StartOver), w::Request::EndPlayground);
    assert_ne!(end, again);
    held(&root, false);
    assert!(sent(&control(&mut root, PlaygroundAct::StartOver)).is_empty());
}

#[test]
fn a_link_gap_defers_the_restart_to_the_same_reader() {
    let mut session = with_tours(HOME);
    let me = session.root.pages().me(session.root.client()).unwrap().clone();
    let end = one_send(&control(&mut session.root, PlaygroundAct::StartOver), w::Request::EndPlayground);
    let watch = session.me;
    up(&mut session.root, Up::WatchEnded { watch, end: c::WatchEnd::Dropped });
    assert_eq!(session.root.client().link().state, jig_client::Link::Offline);
    let reset = reply(&mut session.root, end, w::Outcome::Reset);
    assert!(sent(&reset).is_empty());
    assert!(shows(&reset).is_empty());
    held(&session.root, false);
    assert!(sent(&control(&mut session.root, PlaygroundAct::StartOver)).is_empty());
    let resumed = membership(&mut session, me);
    assert_eq!(session.root.client().link().state, jig_client::Link::Live);
    let retried = one_send(&resumed, w::Request::EndPlayground);
    assert_ne!(end, retried, "the reliable table resumes the same end at a new attempt");
    assert!(shows(&resumed).is_empty());
    held(&session.root, false);
    let reset = reply(&mut session.root, retried, w::Outcome::Reset);
    one_send(&reset, w::Request::StartPlayground);
    assert!(shows(&reset).is_empty());
    held(&session.root, false);
}

#[test]
fn a_credential_boundary_discards_a_held_restart_and_ignores_its_last_answers() {
    for signing_again in [false, true] {
        let mut session = with_tours(HOME);
        let mut me = session.root.pages().me(session.root.client()).unwrap().clone();
        let end = one_send(&control(&mut session.root, PlaygroundAct::StartOver), w::Request::EndPlayground);
        let read = read_in(&forges(&mut session, NEXT_REACHED, false));
        up(&mut session.root, if signing_again { Up::SignedIn } else { Up::SignedOut });
        assert!(!session.root.playground_restart_held());
        assert!(session.root.forge().playground().is_none());
        assert!(session.root.pages().home().is_none());
        if signing_again {
            me.party.number += 1;
            assert!(sent(&membership(&mut session, me)).is_empty());
        }
        assert!(sent(&reply(&mut session.root, end, w::Outcome::Reset)).is_empty());
        assert!(sent(&deliver(&mut session.root, read, None)).is_empty());
    }
}

#[test]
fn retry_after_an_accepted_start_only_rereads() {
    let Session { mut root, .. } = with_tours(HOME);
    let end = one_send(&control(&mut root, PlaygroundAct::StartOver), w::Request::EndPlayground);
    let start = one_send(&reply(&mut root, end, w::Outcome::Reset), w::Request::StartPlayground);
    let read = read_in(&reply(&mut root, start, w::Outcome::Running));
    up(&mut root, Up::ReadDone { read, result: Readout::Limit });
    held(&root, true);
    let again = control(&mut root, PlaygroundAct::StartOver);
    assert_ne!(read_in(&again), read);
    assert!(sent(&again).is_empty());
    held(&root, false);
}

#[test]
fn a_replacement_keeps_its_hold_until_its_own_home_opens() {
    let (mut root, _, _, _) = with_model(Address::Welcome { step: Step::Welcome });
    root.hold_playground_replacement(0);
    super::deliver_playground_read(&mut root, Readout::Family { family: wire::FORGE, record: None });
    held(&root, false);
    let mut launch = Queue::uncapped();
    root.start_playground_replacement(&f::env(&f::limits()), &mut launch);
    let start = one_send(&launch, w::Request::StartPlayground);
    assert!(shows(&launch).is_empty());
    let answered = reply(&mut root, start, w::Outcome::Running);
    assert!(shows(&answered).is_empty());
    held(&root, false);
    let read = read_in(&answered);
    shows_once(&deliver(&mut root, read, Some(record(None, None))), &HOME, true);
    assert!(!root.playground_restart_held());
    assert!(root.playground_guide_open());
}
