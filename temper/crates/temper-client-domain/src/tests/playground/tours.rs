use super::{CSV, CUE, act, answer, event, f, with_model};
use crate::tests::{connect::reply, deployment::reads, forges::forges_document_at};
use crate::{Action, Address, Domain, Event, Place, PlaygroundAct, Request, Step, forge, pages::Act};
use jig_client::{Ask, Down, Family, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

const OTHER: u32 = f::PROJECT + 1;
const FIRST_NAME: &[u8] = b"pair";
const SECOND_NAME: &[u8] = b"milestone";
const SECOND_REQUEST: &[u8] = b"Add comments to boards";
const TITLE: &[u8] = b"Request a change";
const POINT_AT: &[u8] = b"Look at the waiting offer.";
const LENGTH: &[u8] = b"About a minute";
const CHAT: u64 = 29;
const OFFER: u32 = 4;
const NEWER_OFFER: u32 = 6;
const OTHER_CHAT: u64 = 28;
const WORK: u64 = 30;
const QUESTION_TASK: u64 = 31;
const MESSAGE: u64 = 32;
const SINCE: u64 = 33;
const CHAT_ADDRESS: Address = Address::Chat { task: CHAT };
const REFUSED: &[u8] = b"Copy not available yet";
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

fn select(root: &mut Domain, name: &[u8]) -> Queue<Request> {
    control(root, PlaygroundAct::SelectTour { name: name.into() })
}

fn take(root: &mut Domain, name: &[u8], revision: Option<u32>) -> Queue<Request> {
    control(root, PlaygroundAct::TakeTourStep { name: name.into(), revision })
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
        steps: List::from_boxed(Box::new([
            tour_step(w::TourWhen::Request, None),
            tour_step(w::TourWhen::Offer, Some(w::TourPoint::Offer)),
            tour_step(w::TourWhen::Accepted, Some(w::TourPoint::Work)),
            tour_step(w::TourWhen::Question, Some(w::TourPoint::Need)),
        ])),
        started: revision.is_some(),
        reached: reached_record(revision),
        chat: if revision.is_some() { Some(CHAT) } else { None },
        work: None,
        answered_question: None,
    }
}

fn tour_step(when: w::TourWhen, points_at: Option<w::TourPoint>) -> w::TourStep {
    w::TourStep { title: TITLE.into(), words: POINT_AT.into(), points_at, when, panel: None }
}

fn reached_record(revision: Option<u32>) -> Option<w::TourReached> {
    Some(w::TourReached {
        step: 2,
        revision: revision?,
        focus: Some(w::TourFocus::Offer(w::TourOffer { chat: CHAT, offer: OFFER })),
        since: Some(SINCE),
    })
}

fn record(first: Option<u32>, second: Option<u32>) -> Box<[u8]> {
    tour_read(tour(FIRST_NAME, CSV, first), tour(SECOND_NAME, SECOND_REQUEST, second))
}

fn tour_read(pair: w::PlaygroundTour, milestone: w::PlaygroundTour) -> Box<[u8]> {
    let mut parts = wire::decode_playground_answer(&answer(CUE), &w::CEILINGS).unwrap();
    parts.tours = List::from_boxed(Box::new([pair, milestone]));
    wire::playground_answer(&parts)
}

fn observe(
    session: &mut Session,
    forges_revision: u32,
    pair: w::PlaygroundTour,
    milestone: w::PlaygroundTour,
) -> Queue<Request> {
    let read = read_in(&forges(session, forges_revision, false));
    deliver(&mut session.root, read, Some(tour_read(pair, milestone)))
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

fn armed(root: &mut Domain, name: &[u8]) -> Token {
    let presses = take(root, name, None);
    assert_eq!(shows(&presses).as_slice(), NO_SHOW);
    let calls = sent(&presses);
    let [(attempt, c::Scope::Own, request)] = calls.as_slice() else { panic!("one keyed arm, got {calls:?}") };
    assert_eq!(*request, w::Request::StartTour(w::StartTour { project: f::PROJECT, name: name.into() }));
    *attempt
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
    let featured = root.playground_tour().unwrap();
    assert_eq!(featured.name.as_ref(), FIRST_NAME);
    assert_eq!(featured.title.as_ref(), TITLE);
    assert_eq!(featured.length.as_ref(), LENGTH);
    assert_eq!(featured.request.as_ref(), CSV);
    assert_eq!(
        featured.steps.as_ref(),
        [
            forge::TourStep {
                title: TITLE.into(),
                words: POINT_AT.into(),
                points_at: None,
                when: forge::TourWhen::Request,
                panel: None
            },
            forge::TourStep {
                title: TITLE.into(),
                words: POINT_AT.into(),
                points_at: Some(forge::TourPoint::Offer),
                when: forge::TourWhen::Offer,
                panel: None
            },
            forge::TourStep {
                title: TITLE.into(),
                words: POINT_AT.into(),
                points_at: Some(forge::TourPoint::Work),
                when: forge::TourWhen::Accepted,
                panel: None
            },
            forge::TourStep {
                title: TITLE.into(),
                words: POINT_AT.into(),
                points_at: Some(forge::TourPoint::Need),
                when: forge::TourWhen::Question,
                panel: None
            },
        ]
    );
    assert!(featured.started);
    assert_eq!(featured.chat, Some(CHAT));
    assert_eq!(featured.work, None);
    assert_eq!(
        featured.reached,
        Some(forge::TourReached {
            step: 2,
            revision: NEXT_REACHED,
            focus: Some(forge::TourFocus::Offer { chat: CHAT, offer: OFFER }),
            since: Some(SINCE),
        })
    );
    assert_eq!(root.playground_panel_tour(), Some(featured));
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
fn choosing_milestone_only_changes_the_panel_and_dismisses_the_guide() {
    let mut session = with_tours(HOME);
    let root = &mut session.root;
    assert_eq!(root.playground_panel_tour().unwrap().name.as_ref(), FIRST_NAME);
    assert!(root.playground_tour().is_none(), "native launchpad has no reached tour");
    control(root, PlaygroundAct::CloseGuide);
    assert!(!root.playground_guide_open());
    assert_eq!(root.playground_panel_tour().unwrap().name.as_ref(), FIRST_NAME);
    control(root, PlaygroundAct::OpenGuide);
    let out = select(root, SECOND_NAME);
    assert!(shows(&out).is_empty());
    assert!(sent(&out).is_empty());
    assert!(!root.playground_guide_open());
    assert_eq!(root.playground_panel_tour().unwrap().name.as_ref(), SECOND_NAME);
    assert!(root.playground_step_can_take());
    assert_eq!(root.pages().address(), &HOME);
}

#[test]
fn remote_progress_changes_the_panel_without_reopening_the_guide() {
    let mut session = with_tours(HOME);
    control(&mut session.root, PlaygroundAct::CloseGuide);
    let out = observe(
        &mut session,
        NEXT_REACHED,
        tour(FIRST_NAME, CSV, None),
        tour(SECOND_NAME, SECOND_REQUEST, Some(NEXT_REACHED)),
    );
    assert!(shows(&out).is_empty());
    assert!(sent(&out).is_empty());
    assert!(!session.root.playground_guide_open());
    assert_eq!(session.root.playground_panel_tour().unwrap().name.as_ref(), SECOND_NAME);
    assert_eq!(session.root.playground_tour().unwrap().reached.as_ref().unwrap().revision, NEXT_REACHED);
}

fn made_copy() -> w::Outcome {
    w::Outcome::Started(w::Started {
        task: CHAT,
        way: b"chat".as_slice().into(),
        source: b"stock".as_slice().into(),
        ignored: List::uncapped(),
    })
}

fn start_attempt(out: &Queue<Request>) -> Token {
    let calls = sent(out);
    let [(attempt, c::Scope::Project(project), w::Request::StartChat(chat))] = calls.as_slice() else {
        panic!("one ordinary copy start: {calls:?}")
    };
    assert_eq!((*project, chat.project, chat.words.as_ref()), (f::PROJECT, f::PROJECT, SECOND_REQUEST));
    *attempt
}

fn milestone_arming(address: Address) -> (Session, Token) {
    let mut session = with_tours(address);
    select(&mut session.root, SECOND_NAME);
    let arm = armed(&mut session.root, SECOND_NAME);
    (session, arm)
}

#[test]
fn a_milestone_arm_starts_one_copy_and_keeps_the_unrelated_draft() {
    let (mut session, arm) = milestone_arming(Address::NewChat);
    act(&mut session.root, Act::ChatWords { words: OLD_DRAFT.into() });
    let mut started = tour(SECOND_NAME, SECOND_REQUEST, None);
    started.started = true;
    let out = observe(&mut session, FIRST_REACHED, tour(FIRST_NAME, CSV, None), started);
    assert!(sent(&out).is_empty(), "the read arriving before our receipt cannot start the chat");
    let root = &mut session.root;
    let out = reply(root, arm, w::Outcome::TourStarted);
    let start = start_attempt(&out);
    assert!(shows(&out).is_empty(), "the arm cannot open a composer or chat");
    assert_eq!(root.pages().chats().unwrap().words.as_ref(), OLD_DRAFT);
    assert!(sent(&reply(root, arm, w::Outcome::TourStarted)).is_empty());
    let out = reply(root, start, made_copy());
    shows_once(&out, &CHAT_ADDRESS, false);
    assert!(sent(&out).is_empty());
    assert!(sent(&take(root, SECOND_NAME, None)).is_empty());
    go(root, CHAT_ADDRESS);
    go(root, Address::NewChat);
    assert_eq!(root.pages().chats().unwrap().words.as_ref(), OLD_DRAFT);
}

#[test]
fn a_step_press_rejects_the_wrong_name_revision_and_pending_duplicate() {
    let mut session = with_tours(HOME);
    let root = &mut session.root;
    select(root, SECOND_NAME);
    for (name, revision) in [(FIRST_NAME, None), (SECOND_NAME, Some(FIRST_REACHED))] {
        assert!(sent(&take(root, name, revision)).is_empty());
    }
    let arm = armed(root, SECOND_NAME);
    assert!(root.playground_step_pending());
    assert!(!root.playground_step_can_take());
    assert!(sent(&take(root, SECOND_NAME, None)).is_empty());
    assert!(sent(&select(root, FIRST_NAME)).is_empty());
    let start = start_attempt(&reply(root, arm, w::Outcome::TourStarted));
    assert!(sent(&take(root, SECOND_NAME, None)).is_empty());
    reply(root, start, made_copy());
    go(root, CHAT_ADDRESS);
    go(root, HOME);
    assert!(!root.playground_step_pending());
    assert!(!root.playground_step_can_take(), "the read still has the old step");
    assert!(sent(&take(root, SECOND_NAME, None)).is_empty());
    select(root, FIRST_NAME);
    select(root, SECOND_NAME);
    assert_eq!(
        root.playground_panel_tour().unwrap().name.as_ref(),
        FIRST_NAME,
        "a used tour cannot be reselected from a lagging read"
    );
}

#[test]
fn a_refused_arm_displays_the_tour_refusal_without_sending_or_opening() {
    let (mut session, arm) = milestone_arming(HOME);
    let root = &mut session.root;
    let out = reply(root, arm, w::Outcome::TourRefused);
    assert!(sent(&out).is_empty());
    assert!(shows(&out).is_empty());
    assert!(!root.playground_guide_open());
    assert!(root.playground_tour_failed());
    assert!(!root.playground_step_pending());
}

#[test]
fn a_known_copy_refusal_retries_without_arming_or_drafting_again() {
    let (mut session, arm) = milestone_arming(HOME);
    let start = start_attempt(&reply(&mut session.root, arm, w::Outcome::TourStarted));
    let mut armed = tour(SECOND_NAME, SECOND_REQUEST, None);
    armed.started = true;
    observe(&mut session, FIRST_REACHED, tour(FIRST_NAME, CSV, None), armed);
    let root = &mut session.root;
    let out = reply(root, start, w::Outcome::WorkRefused(w::WorkRefused { words: REFUSED.into() }));
    assert!(shows(&out).is_empty());
    assert_eq!(root.playground_step_refusal(), Some(REFUSED));
    assert!(root.playground_step_can_take());
    let retry = start_attempt(&take(root, SECOND_NAME, None));
    assert_ne!(retry, start);
    assert!(sent(&take(root, SECOND_NAME, None)).is_empty());
    shows_once(&reply(root, retry, made_copy()), &CHAT_ADDRESS, false);
}

#[test]
fn observing_an_arm_does_not_authorize_a_copy_start() {
    let mut session = with_tours(HOME);
    select(&mut session.root, SECOND_NAME);
    let mut armed = tour(SECOND_NAME, SECOND_REQUEST, None);
    armed.started = true;
    let out = observe(&mut session, FIRST_REACHED, tour(FIRST_NAME, CSV, None), armed);
    assert!(sent(&out).is_empty());
    assert!(!session.root.playground_step_can_take());
    assert!(sent(&take(&mut session.root, SECOND_NAME, None)).is_empty());
}

#[test]
fn an_arm_receipt_superseded_by_reached_progress_cannot_start_a_chat() {
    let (mut session, arm) = milestone_arming(HOME);
    observe(
        &mut session,
        NEXT_REACHED,
        tour(FIRST_NAME, CSV, None),
        tour(SECOND_NAME, SECOND_REQUEST, Some(NEXT_REACHED)),
    );
    let out = reply(&mut session.root, arm, w::Outcome::TourStarted);
    assert!(shows(&out).is_empty());
    assert!(sent(&out).is_empty());
    assert!(session.root.playground_step_can_take(), "the new offer is a different step");
    assert!(session.root.playground_step_failure().is_none());
}

#[test]
fn a_late_copy_receipt_cannot_override_a_pending_project_switch() {
    let (mut session, arm) = milestone_arming(HOME);
    let root = &mut session.root;
    let start = start_attempt(&reply(root, arm, w::Outcome::TourStarted));
    let away = act(root, Act::Go { address: OTHER_HOME });
    shows_once(&away, &OTHER_HOME, false);
    let out = reply(root, start, made_copy());
    assert!(shows(&out).is_empty());
    assert!(sent(&out).is_empty());
    go(root, OTHER_HOME);
    assert!(root.playground_panel_tour().is_none());
}

#[test]
fn a_late_copy_receipt_cannot_override_the_readers_bound_chat() {
    let (mut session, arm) = milestone_arming(HOME);
    let start = start_attempt(&reply(&mut session.root, arm, w::Outcome::TourStarted));
    let mut milestone = tour(SECOND_NAME, SECOND_REQUEST, Some(NEXT_REACHED));
    milestone.chat = Some(OTHER_CHAT);
    milestone.reached.as_mut().unwrap().focus =
        Some(w::TourFocus::Offer(w::TourOffer { chat: OTHER_CHAT, offer: OFFER }));
    observe(&mut session, NEXT_REACHED, tour(FIRST_NAME, CSV, None), milestone);
    let out = reply(&mut session.root, start, made_copy());
    assert!(shows(&out).is_empty());
    assert!(!session.root.playground_step_pending());
    assert_eq!(session.root.playground_panel_tour().unwrap().chat, Some(OTHER_CHAT));
}

#[test]
fn an_arm_receipt_loses_its_authority_on_membership_loss() {
    let (mut session, arm) = milestone_arming(HOME);
    let both = session.root.pages().me(session.root.client()).unwrap().clone();
    let mut frame = both.clone();
    frame.projects = List::from_boxed(Box::new([both.projects.get(1).unwrap().clone()]));
    membership(&mut session, frame);
    let out = reply(&mut session.root, arm, w::Outcome::TourStarted);
    assert!(sent(&out).is_empty());
    assert!(shows(&out).is_empty());
    assert!(session.root.playground_panel_tour().is_none());
    assert!(!session.root.playground_step_pending());
    membership(&mut session, both);
    go(&mut session.root, HOME);
    assert_eq!(session.root.playground_panel_tour().unwrap().name.as_ref(), FIRST_NAME);
}

#[test]
fn guided_stories_do_not_send_from_old_suggestion_bindings() {
    let mut session = with_tours(Address::NewChat);
    let out = act(&mut session.root, Act::Suggest { cue: 0 });
    assert!(sent(&out).is_empty());
    assert!(shows(&out).is_empty());
}

#[test]
fn leaving_the_playground_discards_a_pending_arm() {
    let (mut session, arm) = milestone_arming(HOME);
    let root = &mut session.root;
    let leaving = event(root, Event::Act { action: Action::Forge(forge::Act::EndPlayground) });
    let end = one_send(&leaving, w::Request::EndPlayground);
    let out = reply(root, arm, w::Outcome::TourStarted);
    assert!(sent(&out).is_empty());
    assert!(shows(&out).is_empty());
    let reset = reply(root, end, w::Outcome::Reset);
    shows_once(&reset, &Address::Welcome { step: Step::Forge { forge: None } }, false);
    assert!(!root.playground_guide_open());
}

fn watch_in(out: &Queue<Request>, wanted: &Watchable) -> Token {
    for request in out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } } } =
            request
            && subject == wanted
        {
            return *watch;
        }
    }
    panic!("no ordinary watch for {wanted:?}");
}

fn shown_chat(root: &mut Domain, task: u64) -> Token {
    let watches = go(root, Address::Chat { task });
    let task_watch = watch_in(&watches, &Watchable::Jig(c::Subject::Task { task }));
    let mut document = f::chat::task();
    document.chip.task = task;
    up(root, Up::Watched { watch: task_watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(document))) });
    watch_in(
        &watches,
        &Watchable::Family {
            scope: c::Scope::Deployment,
            window: c::Window { rows: 1, after: None },
            record: Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::watching(&w::Watching { watch: w::Watch::Copy(w::CopySubject { task }) }),
            },
        },
    )
}

fn copy(root: &mut Domain, watch: Token, offer: u32) -> Queue<Request> {
    let record = w::CopyAnswer {
        branch: b"copy".as_slice().into(),
        head: [0; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::uncapped(),
        offer: None,
        change: None,
        asks: List::uncapped(),
        state: w::CopyState::Pairing,
        exits: List::uncapped(),
        started: List::uncapped(),
        attended: false,
        repair_holding: None,
        sent_files: List::uncapped(),
        handed_files: List::uncapped(),
        offers: List::from_boxed(Box::new([w::StandingOffer {
            number: offer,
            commit: [1; 32],
            title: TITLE.into(),
            saves_after: 0,
            prompt: None,
            way: Some(SECOND_NAME.into()),
            documents: None,
            goals: List::uncapped(),
        }])),
    }
    .encode(&w::CEILINGS)
    .unwrap();
    let digest = skein_lib::state_digest(&record);
    up(
        root,
        Up::FamilyDelivered {
            watch,
            digest,
            record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: record },
        },
    )
}

fn with_offer() -> Session {
    let mut session = with_tours(HOME);
    observe(
        &mut session,
        FIRST_REACHED,
        tour(FIRST_NAME, CSV, None),
        tour(SECOND_NAME, SECOND_REQUEST, Some(FIRST_REACHED)),
    );
    control(&mut session.root, PlaygroundAct::CloseGuide);
    session
}

fn accept_attempt(out: &Queue<Request>) -> Token {
    let calls = sent(out);
    let [(key, c::Scope::Project(project), act)] = calls.as_slice() else {
        panic!("one ordinary offer accept: {calls:?}")
    };
    assert_eq!(*project, f::PROJECT);
    assert_eq!(
        *act,
        w::Request::AcceptOffer(w::AcceptOffer {
            project: f::PROJECT,
            task: CHAT,
            offer: OFFER,
            budget: w::OpenBudget::AsAllowed
        })
    );
    *key
}

#[test]
fn taking_the_offer_from_home_opens_and_accepts_only_the_bound_chat() {
    let mut session = with_offer();
    let root = &mut session.root;
    let out = take(root, SECOND_NAME, Some(FIRST_REACHED));
    shows_once(&out, &CHAT_ADDRESS, false);
    assert!(sent(&out).is_empty(), "Home cannot accept before the ordinary copy read");
    let duplicate = take(root, SECOND_NAME, Some(FIRST_REACHED));
    assert!(shows(&duplicate).is_empty());
    let watch = shown_chat(root, CHAT);
    let key = accept_attempt(&copy(root, watch, OFFER));
    let out = reply(
        root,
        key,
        w::Outcome::OfferStarted(w::OfferStarted { task: WORK, after: None, goals: List::uncapped() }),
    );
    assert!(shows(&out).is_empty());
    assert_eq!(root.pages().address(), &CHAT_ADDRESS);
    assert!(sent(&take(root, SECOND_NAME, Some(FIRST_REACHED))).is_empty());
}

#[test]
fn taking_an_offer_on_its_chat_stays_there() {
    let mut session = with_offer();
    let root = &mut session.root;
    let watch = shown_chat(root, CHAT);
    assert!(sent(&copy(root, watch, OFFER)).is_empty(), "ordinary reads do not accept");
    let out = take(root, SECOND_NAME, Some(FIRST_REACHED));
    accept_attempt(&out);
    assert!(shows(&out).is_empty());
}

#[test]
fn the_same_offer_number_on_another_chat_does_not_match() {
    let mut session = with_offer();
    let root = &mut session.root;
    let watch = shown_chat(root, OTHER_CHAT);
    copy(root, watch, OFFER);
    let out = take(root, SECOND_NAME, Some(FIRST_REACHED));
    shows_once(&out, &CHAT_ADDRESS, false);
    assert!(sent(&out).is_empty());
}

#[test]
fn an_offer_refusal_keeps_its_typed_answer_and_does_not_retry_itself() {
    let mut session = with_offer();
    let root = &mut session.root;
    let watch = shown_chat(root, CHAT);
    copy(root, watch, OFFER);
    let key = accept_attempt(&take(root, SECOND_NAME, Some(FIRST_REACHED)));
    let reason = w::LandRefusal::Superseded(w::SupersededOffer { newest: NEWER_OFFER });
    let out = reply(root, key, w::Outcome::LandRefused(w::LandRefused { task: CHAT, offer: OFFER, reason }));
    assert!(shows(&out).is_empty());
    assert!(sent(&out).is_empty());
    let Some(crate::PlaygroundStepFailure::Accept(answer)) = root.playground_step_failure() else {
        panic!("the panel retains the typed offer refusal");
    };
    assert_eq!(
        *answer,
        crate::pages::chat::Accepted::Refused(w::LandRefusal::Superseded(w::SupersededOffer { newest: NEWER_OFFER },))
    );
    assert!(!root.playground_step_pending());
    assert!(!root.playground_step_can_take());
    assert!(sent(&take(root, SECOND_NAME, Some(FIRST_REACHED))).is_empty());
}

#[test]
fn a_superseding_ordinary_offer_is_never_accepted_for_the_tour() {
    let mut session = with_offer();
    let root = &mut session.root;
    take(root, SECOND_NAME, Some(FIRST_REACHED));
    let watch = shown_chat(root, CHAT);
    let out = copy(root, watch, NEWER_OFFER);
    assert!(sent(&out).is_empty());
    assert!(!root.playground_step_pending());
    assert!(root.playground_tour_failed());
}

#[test]
fn a_new_tour_revision_retires_an_offer_waiting_for_its_read() {
    let mut session = with_offer();
    take(&mut session.root, SECOND_NAME, Some(FIRST_REACHED));
    let watch = shown_chat(&mut session.root, CHAT);
    let mut advanced = tour(SECOND_NAME, SECOND_REQUEST, Some(NEXT_REACHED));
    advanced.reached.as_mut().unwrap().step = 3;
    advanced.work = Some(WORK);
    observe(&mut session, NEXT_REACHED, tour(FIRST_NAME, CSV, None), advanced);
    let out = copy(&mut session.root, watch, OFFER);
    assert!(sent(&out).is_empty());
    assert!(!session.root.playground_step_pending());
    assert!(session.root.playground_step_failure().is_none());
}

#[test]
fn a_visible_question_opens_only_its_needs_detail() {
    use crate::address::{Filter, InboxDetail, NeedKey, TaskNeed};
    let mut session = with_tours(HOME);
    let mut question = tour(SECOND_NAME, SECOND_REQUEST, Some(NEXT_REACHED));
    question.reached = Some(w::TourReached {
        step: 4,
        revision: NEXT_REACHED,
        focus: Some(w::TourFocus::Need(w::TourNeed { task: QUESTION_TASK, message: MESSAGE })),
        since: Some(SINCE),
    });
    question.work = Some(WORK);
    let mut redacted = question.clone();
    redacted.reached.as_mut().unwrap().focus = None;
    observe(&mut session, FIRST_REACHED, tour(FIRST_NAME, CSV, None), redacted);
    let out = take(&mut session.root, SECOND_NAME, Some(NEXT_REACHED));
    assert!(out.is_empty());
    observe(&mut session, NEXT_REACHED, tour(FIRST_NAME, CSV, None), question);
    let out = take(&mut session.root, SECOND_NAME, Some(NEXT_REACHED));
    let filter = Filter { project: Some(f::PROJECT), ..Filter::ALL };
    let list = Address::Inbox { filter };
    shows_once(&out, &list, false);
    assert!(sent(&out).is_empty(), "the initial press only opens its project's Needs list");
    let out = go(&mut session.root, list);
    let mut watch = None;
    for request in &out {
        if let Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down: Down::Open { watch: token, subject: Watchable::Jig(c::Subject::Inbox { .. }), .. },
                },
        } = request
        {
            watch = Some(*token);
        }
    }
    let watch = watch.expect("ordinary Needs watch");
    let row = f::inbox_entry(
        c::ObjectKey::Question { task: QUESTION_TASK, message: MESSAGE },
        c::InboxGroup::Questions,
        f::PROJECT,
        1,
    );
    let out = f::inbox_entries(&mut session.root, watch, List::from_boxed(Box::new([row])));
    shows_once(
        &out,
        &Address::InboxDetail {
            filter,
            detail: InboxDetail::Need(NeedKey::Task { task: QUESTION_TASK, at: Some(TaskNeed::Question(MESSAGE)) }),
        },
        true,
    );
    assert!(sent(&out).is_empty(), "navigation never chooses an answer");
    assert!(take(&mut session.root, SECOND_NAME, Some(NEXT_REACHED)).is_empty());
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
fn an_interrupted_resetting_read_retries_once_then_offers_to_retry_the_end() {
    let Session { mut root, .. } = with_tours(HOME);
    let end = one_send(&control(&mut root, PlaygroundAct::StartOver), w::Request::EndPlayground);
    let read = read_in(&reply(&mut root, end, w::Outcome::Unknown));
    let resetting = super::page_with_state(w::PlaygroundState::Resetting);
    let poll = read_in(&up(&mut root, Up::ReadDone { read, result: resetting }));

    let lost = Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable));
    let recovering = up(&mut root, Up::ReadDone { read: poll, result: lost });
    let retry = read_in(&recovering);
    assert!(sent(&recovering).is_empty());
    assert!(shows(&recovering).is_empty());
    held(&root, false);
    assert!(sent(&deliver(&mut root, poll, None)).is_empty(), "the replaced read cannot confirm reset");

    let malformed = Readout::Jig(c::ReadResult::None(c::ReadNone::Malformed));
    let stopped = up(&mut root, Up::ReadDone { read: retry, result: malformed });
    assert!(reads(&stopped, &w::Read::Playground).is_empty(), "the failed read cannot spin");
    assert!(sent(&stopped).is_empty(), "read failures do not confirm reset");
    assert!(shows(&stopped).is_empty());
    assert!(root.forge().leaving());
    held(&root, true);

    let choosing = control(&mut root, PlaygroundAct::StartOver);
    let new_end = one_send(&choosing, w::Request::EndPlayground);
    assert_ne!(new_end, end);
    assert!(shows(&choosing).is_empty());
    let reset = reply(&mut root, new_end, w::Outcome::Reset);
    one_send(&reset, w::Request::StartPlayground);
    assert!(shows(&reset).is_empty());
    held(&root, false);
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
