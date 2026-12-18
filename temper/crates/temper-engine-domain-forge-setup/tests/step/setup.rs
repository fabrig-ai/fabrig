//! The coordinator's one step entry, driven with events and hand-built facts.
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_setup::host::Plan;
use skein_forge_setup::item::accepted_item;
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::{Duration, Map, Queue, Time, Token};
use temper_engine_domain_boundary::{SetupEnd, SetupOutcome};
use temper_engine_domain_forge_setup::installations::Change;
use temper_engine_domain_forge_setup::links::EXPIRED_WHY;
use temper_engine_domain_forge_setup::runs::Kind;
use temper_engine_domain_forge_setup::setup::{Event, Facts, Forge, Limits, Note, Request, Setup};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_engine_domain_forge_vocabulary::{
    AcceptAnswer, AdoptionRefusal, ConnectAnswer, ForgeFull, ForgeRefusal, ForgeTable, InstallAnswer, PersonAnswer,
    ReachableAnswer,
};
use temper_protocol_records::Item;

const FORGE: u16 = 1;
const OTHER: u16 = 2;
const NOW: Time = Time::ZERO;

fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
}

fn nonzero(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).expect("nonzero")
}

fn setup() -> Setup {
    Setup::new(&Limits {
        runs: 4,
        states: 4,
        forges: 4,
        installations: 8,
        life: Duration::from_secs(60),
        name_bytes: 64,
        tag: 1 << 62,
        listener: bytes("http://listener/"),
    })
}

/// A served, reachable forge with nothing kept.
fn forge() -> Forge {
    Forge {
        github: true,
        bot: None,
        ended: false,
        served: true,
        unreachable: false,
        waiting: false,
        connected: false,
        accepted: Box::new([]),
        holds_app: false,
        mark: false,
        local: None,
    }
}

fn facts(forges: &[(u16, Forge)]) -> Facts {
    let mut table = Map::with_capacity(4);
    for (number, forge) in forges {
        table.insert(*number, forge.clone()).expect("room for the forge");
    }
    Facts { open: true, advancing: true, figure: 4, forges: table }
}

fn step_of(setup: &mut Setup, facts: &Facts, event: Event) -> Box<[Request]> {
    step(setup, NOW, facts, event)
}

fn step(setup: &mut Setup, now: Time, facts: &Facts, event: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    setup.step(now, facts, event, &mut out);
    out.into_boxed()
}

/// What each request is, in short: the tests assert its order, then read what they care about.
fn names(out: &[Request]) -> Box<[&'static str]> {
    let mut names = Queue::with_capacity(8);
    for request in out {
        names.push(name(request));
    }
    names.into_boxed()
}

#[expect(clippy::wildcard_enum_match_arm, reason = "the coordinator answers with a few of the root's many events")]
fn name(request: &Request) -> &'static str {
    match request {
        Request::Run { .. } => "run",
        Request::Admit { .. } => "admit",
        Request::Keep { .. } => "keep",
        Request::KeepPasted { .. } => "keep pasted",
        Request::Connect { .. } => "connect",
        Request::ConnectLocal { .. } => "connect local",
        Request::Installations { .. } => "installations",
        Request::TokenRemoved { .. } => "token removed",
        Request::Setup { .. } => "setup",
        Request::Browser { .. } => "browser",
        Request::Note(Note::ForgeLacking { .. }) => "lacking",
        Request::Note(Note::BoxLink { .. }) => "box link",
        Request::Note(Note::ForgeSetupStopped { .. } | Note::LocalStopped { .. }) => "setup stopped",
        Request::Note(Note::ForgeNotConnected { .. }) => "not connected",
        Request::ReadHandover { .. } => "read handover",
        Request::RemoveHandover { .. } => "remove handover",
        Request::AfterReconcile { .. } => "after reconcile",
        Request::Forge(event) => match event.as_ref() {
            vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Connecting, .. } => "connecting",
            vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Link(_), .. } => "link",
            vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Refused(_), .. } => "connect refused",
            vocabulary::Event::ConnectEnded { connected: true, .. } => "connected",
            vocabulary::Event::ConnectEnded { connected: false, .. } => "connect ended",
            vocabulary::Event::InstallAnswered { answer: InstallAnswer::Link(_), .. } => "install link",
            vocabulary::Event::InstallAnswered { answer: InstallAnswer::Refused(_), .. } => "install refused",
            vocabulary::Event::InstallAnswered { answer: InstallAnswer::Connecting, .. } => "install ended",
            vocabulary::Event::AcceptAnswered { answer: AcceptAnswer::Accepted { .. }, .. } => "accepted",
            vocabulary::Event::AcceptAnswered { answer: AcceptAnswer::Refused(_), .. } => "accept refused",
            vocabulary::Event::AcceptAnswered { answer: AcceptAnswer::ForgeRefused(_), .. } => "accept stopped",
            vocabulary::Event::ReachableAnswered { .. } => "reachable answered",
            vocabulary::Event::PersonOf { .. } => "person",
            vocabulary::Event::Installation { .. } => "installation",
            vocabulary::Event::WayEnded { .. } => "way ended",
            vocabulary::Event::Connection { .. } => "connection",
            vocabulary::Event::AppRecorded { .. } => "app recorded",
            _ => "other",
        },
    }
}

/// The run an out names, with the plan it starts.
fn started(out: &[Request]) -> (Token, &Plan) {
    for request in out {
        if let Request::Run { run, plan } = request {
            return (*run, plan);
        }
    }
    panic!("no run started: {out:?}");
}

fn forge_event(out: &[Request], at: usize) -> &vocabulary::Event {
    match out.get(at) {
        Some(Request::Forge(event)) => event,
        other => panic!("no root event at {at}: {other:?}"),
    }
}

fn kept(out: &[Request]) -> (u64, Item) {
    for request in out {
        if let Request::Keep { keep, item, .. } = request {
            return (*keep, *item);
        }
    }
    panic!("nothing kept: {out:?}");
}

fn nothing() -> Outcome {
    Outcome::Lacking { lacking: Box::new([]), owner: None }
}

#[test]
fn a_paste_keeps_its_origin_then_ends_its_caller_connected() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let request = Token::new(91);
    let out = step(&mut setup, NOW, &facts, Event::Paste { forge: FORGE, request, app: Ok(nonzero(5)) });
    assert_eq!(names(&out).as_ref(), ["connecting", "run"]);
    let (run, plan) = started(&out);
    assert_eq!(plan, &Plan::Paste { forge: FORGE, app: nonzero(5) });
    assert_eq!(setup.runs().get(&run).expect("the run lives").kind, Kind::Paste);
    assert!(setup.owns(run));
    // The App's account is nobody's: the root hears it, and the origin is kept before the run ends.
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: nothing() });
    assert_eq!(names(&out).as_ref(), ["person", "keep"]);
    let vocabulary::Event::PersonOf { forge: FORGE, answer: PersonAnswer::NotTheirs } = forge_event(&out, 0) else {
        panic!("the person is no one's: {out:?}")
    };
    let (keep, item) = kept(&out);
    assert_eq!(item, Item::Origin);
    assert!(setup.runs().contains_key(&run), "the run waits on its origin");
    let out = step(&mut setup, NOW, &facts, Event::Kept { keep });
    assert_eq!(names(&out).as_ref(), ["connected"]);
    let vocabulary::Event::ConnectEnded { forge: FORGE, request: ended, why: None, stop: None, .. } =
        forge_event(&out, 0)
    else {
        panic!("the caller ends connected: {out:?}")
    };
    assert_eq!(*ended, request);
    assert!(setup.runs().is_empty() && !setup.owns(run));
    // The same keep is heard once.
    assert!(step(&mut setup, NOW, &facts, Event::Kept { keep }).is_empty());
}

#[test]
fn a_paste_of_a_value_the_routing_could_not_use_ends_with_its_words() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let reason = b"the pasted value changed".as_slice();
    let out = step(&mut setup, NOW, &facts, Event::Paste { forge: FORGE, request: Token::new(91), app: Err(reason) });
    assert_eq!(names(&out).as_ref(), ["connecting", "box link", "connect ended"]);
    let vocabulary::Event::ConnectEnded { connected: false, why: Some(why), .. } = forge_event(&out, 2) else {
        panic!("the caller ends with the words: {out:?}")
    };
    assert_eq!(why.as_ref(), reason);
    assert!(setup.runs().is_empty());
}

#[test]
fn an_install_answers_its_link_and_holds_its_return() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let request = Token::new(92);
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request, back: Some(bytes("/back")) });
    assert_eq!(names(&out).as_ref(), ["run"]);
    let (run, plan) = started(&out);
    assert_eq!(plan, &Plan::Install { forge: FORGE });
    let outcome = Outcome::Install { state: bytes("state"), url: bytes("https://github.test/install") };
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome });
    assert_eq!(names(&out).as_ref(), ["install link"]);
    let vocabulary::Event::InstallAnswered { forge: FORGE, request: asked, answer: InstallAnswer::Link(url), .. } =
        forge_event(&out, 0)
    else {
        panic!("the link answers: {out:?}")
    };
    assert_eq!((*asked, url.as_ref()), (request, b"https://github.test/install".as_slice()));
    let back = setup.links_mut().take(NOW, FORGE, b"state").expect("the return is held");
    assert_eq!(back.back.as_deref(), Some(b"/back".as_slice()));
    assert!(setup.runs().is_empty());
}

#[test]
fn a_stopped_install_answers_connecting_with_its_words() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(92), back: None });
    let (run, _) = started(&out);
    let failure = Failure { forge: FORGE, step: Stage::State, subject: bytes("install"), why: Why::Crowded };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    assert_eq!(names(&out).as_ref(), ["box link", "install ended"]);
    let vocabulary::Event::InstallAnswered { stopped: Some(why), .. } = forge_event(&out, 1) else {
        panic!("the stop's words answer: {out:?}")
    };
    assert_eq!(why.as_ref(), b"setup State install: Crowded");
}

#[test]
fn a_stateless_accept_keeps_the_set_then_hands_it_down() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    // GitHub told of the installation before it was accepted: a stray.
    let account = Some((9, bytes("octo")));
    let out =
        step(&mut setup, NOW, &facts, Event::Installation { forge: FORGE, id: 7, account, change: Change::Created });
    assert_eq!(names(&out).as_ref(), ["installation"]);
    let request = Token::new(93);
    let out = step(&mut setup, NOW, &facts, Event::Accept { forge: FORGE, request, installation: nonzero(7) });
    assert_eq!(names(&out).as_ref(), ["run"]);
    let (run, plan) = started(&out);
    assert_eq!(plan, &Plan::Accept { forge: FORGE, installation: nonzero(7), state: None });
    // The host kept the set in the records; the facts read it back.
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([7]);
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Nothing });
    assert_eq!(names(&out).as_ref(), ["installation", "installations", "accepted"]);
    let vocabulary::Event::Installation { installation: 7, state: Some(state), .. } = forge_event(&out, 0) else {
        panic!("the stray is told accepted: {out:?}")
    };
    assert!(!state.stray);
    let Some(Request::Installations { forge: FORGE, accepted }) = out.get(1) else { panic!("{out:?}") };
    assert_eq!(accepted.as_ref(), [7]);
    let vocabulary::Event::AcceptAnswered {
        request: asked, answer: AcceptAnswer::Accepted { installation: 7 }, ..
    } = forge_event(&out, 2)
    else {
        panic!("the caller hears it accepted: {out:?}")
    };
    assert_eq!(*asked, request);
}

#[test]
fn a_stopped_accept_is_classified_by_its_failure() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let out = step(
        &mut setup,
        NOW,
        &facts,
        Event::Accept { forge: FORGE, request: Token::new(93), installation: nonzero(7) },
    );
    let (run, _) = started(&out);
    let failure = Failure { forge: FORGE, step: Stage::Installation, subject: bytes("7"), why: Why::Missing };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    assert_eq!(names(&out).as_ref(), ["box link", "accept stopped"]);
    let vocabulary::Event::AcceptAnswered { answer: AcceptAnswer::ForgeRefused(AdoptionRefusal::NotFound), .. } =
        forge_event(&out, 1)
    else {
        panic!("a missing installation is not found: {out:?}")
    };
}

#[test]
fn a_stopped_accept_answers_the_refusal_its_failure_means_and_keeps_the_old_set() {
    // The accepted set is as full as its bound: 8.
    let full = [1, 2, 3, 4, 5, 6, 7, 8];
    let refusal = |accepted: &[u64], step, why| {
        let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
        facts.forges.get_mut(&FORGE).expect("forge").accepted = accepted.into();
        let ask = Event::Accept { forge: FORGE, request: Token::new(93), installation: nonzero(22) };
        let (run, _) = started(&step_of(&mut setup, &facts, ask));
        let failure = Failure { forge: FORGE, step, subject: bytes("22"), why };
        let out = self::step(&mut setup, NOW, &facts, Event::Stop { run, failure });
        // Nothing is handed down: the set the records keep stays as it was.
        assert_eq!(names(&out).as_ref(), ["box link", "accept stopped"], "{why:?}");
        let vocabulary::Event::AcceptAnswered { answer: AcceptAnswer::ForgeRefused(refusal), .. } =
            forge_event(&out, 1)
        else {
            panic!("the owner is refused: {out:?}")
        };
        *refusal
    };
    let at = Stage::Installation;
    assert_eq!(refusal(&[11], at, Why::Refused(401)), AdoptionRefusal::NoAccess);
    assert_eq!(refusal(&[11], at, Why::Refused(403)), AdoptionRefusal::NoAccess);
    assert_eq!(refusal(&[11], Stage::State, Why::KeyForm), AdoptionRefusal::NoAccess);
    assert_eq!(refusal(&[11], at, Why::Down), AdoptionRefusal::Unreachable);
    assert_eq!(refusal(&[11], at, Why::Unexpected), AdoptionRefusal::InvalidAnswer);
    assert_eq!(refusal(&full, at, Why::Unexpected), AdoptionRefusal::TooLarge);
    assert_eq!(refusal(&full, Stage::State, Why::Unexpected), AdoptionRefusal::InvalidAnswer);
    let known = [1, 2, 3, 4, 5, 6, 7, 22];
    assert_eq!(
        refusal(&known, at, Why::Unexpected),
        AdoptionRefusal::InvalidAnswer,
        "a set already holding it is not full"
    );
}

#[test]
fn a_deletion_during_an_accept_waits_then_rewrites_from_the_newly_kept_set() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([11]);
    let request = Token::new(93);
    let out = step(&mut setup, NOW, &facts, Event::Accept { forge: FORGE, request, installation: nonzero(22) });
    let (run, _) = started(&out);
    let out = step(
        &mut setup,
        NOW,
        &facts,
        Event::Installation { forge: FORGE, id: 11, account: None, change: Change::Deleted },
    );
    assert_eq!(names(&out).as_ref(), ["token removed", "installation"]);
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty(), "the deletion waits for the accept");
    // The accept's keep makes [11, 22] the set; the deletion then rewrites from it.
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([11, 22]);
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Nothing });
    assert_eq!(names(&out).as_ref(), ["installations", "accepted"]);
    let Some(Request::Installations { accepted, .. }) = out.first() else {
        panic!("the accept hands its set down: {out:?}")
    };
    assert_eq!(accepted.as_ref(), [11, 22]);
    let out = step(&mut setup, NOW, &facts, Event::Tick);
    assert_eq!(names(&out).as_ref(), ["keep"]);
    let (keep, item) = kept(&out);
    assert_eq!(item, Item::Accepted);
    let Some(Request::Keep { bytes, .. }) = out.first() else { panic!("{out:?}") };
    assert_eq!(bytes.expose(), accepted_item(&[22]).expose(), "neither the accept nor the deletion is lost");
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([22]);
    let out = step(&mut setup, NOW, &facts, Event::Kept { keep });
    let Some(Request::Installations { accepted, .. }) = out.first() else { panic!("{out:?}") };
    assert_eq!(accepted.as_ref(), [22]);
}

#[test]
fn a_stopped_reconcile_names_its_stop_and_neither_connects_nor_changes_the_connection() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").connected = true;
    let out = step(&mut setup, NOW, &facts, Event::Connected { forge: FORGE });
    assert!(out.is_empty());
    let (run, plan) = {
        let out = step(&mut setup, NOW, &facts, Event::Tick);
        let (run, plan) = started(&out);
        (run, plan.clone())
    };
    assert_eq!(plan, Plan::Reconcile { forge: FORGE, adopted: Box::new([]) });
    let failure = Failure { forge: FORGE, step: Stage::App, subject: bytes("app"), why: Why::Refused(401) };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    // The end alone: no connect, no connection told.
    assert_eq!(names(&out).as_ref(), ["setup"]);
    let Some(Request::Setup { end: SetupEnd::Stopped { reason, .. }, .. }) = out.first() else {
        panic!("the engine's own run ends stopped: {out:?}")
    };
    assert!(skein_lib::bytes::find(reason, b"Refused(401)").is_some(), "{reason:?}");
}

#[test]
fn a_manifest_admitted_before_the_apps_records_finishes_and_a_later_one_is_refused_without_a_run() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    let out = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(94), back: None });
    let (run, _) = started(&out);
    // The App's records arrive while the manifest waits.
    facts.forges.get_mut(&FORGE).expect("forge").holds_app = true;
    let outcome = Outcome::Manifest { state: bytes("s"), target: bytes("t"), manifest: bytes("m") };
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome });
    assert_eq!(names(&out).as_ref(), ["link"]);
    // A connected or a stopped forge keeps its state: the new App is refused with its words, and no run starts and
    // no connection is told.
    for connected in [true, false] {
        facts.forges.get_mut(&FORGE).expect("forge").connected = connected;
        let out = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(95), back: None });
        assert_eq!(names(&out).as_ref(), ["box link", "connect ended", "connecting"]);
        assert!(setup.runs().is_empty());
    }
}

#[test]
fn connected_starts_one_reconcile_which_hands_the_set_down() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([7, 8]);
    // Not connected in the root yet: nothing is due.
    assert!(step(&mut setup, NOW, &facts, Event::Connected { forge: FORGE }).is_empty());
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty());
    facts.forges.get_mut(&FORGE).expect("forge").connected = true;
    let out = step(&mut setup, NOW, &facts, Event::Tick);
    assert_eq!(names(&out).as_ref(), ["run"]);
    let (run, plan) = started(&out);
    assert_eq!(plan, &Plan::Reconcile { forge: FORGE, adopted: Box::new([]) });
    let active = setup.runs().get(&run).expect("the run lives");
    assert_eq!((active.kind, active.internal), (Kind::Reconcile, true));
    // One Reconcile per Connected: the run holds the forge, and the mark is spent.
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty());
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: nothing() });
    assert_eq!(names(&out).as_ref(), ["person", "installations"]);
    let Some(Request::Installations { accepted, .. }) = out.get(1) else { panic!("{out:?}") };
    assert_eq!(accepted.as_ref(), [7, 8]);
    assert!(setup.runs().is_empty(), "the engine's own run ends without its caller");
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty());
}

#[test]
fn connected_holds_its_one_reconcile_until_the_writing_run_ends() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").connected = true;
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(92), back: None });
    let (install, _) = started(&out);
    for _ in 0_u32..2 {
        assert!(step(&mut setup, NOW, &facts, Event::Connected { forge: FORGE }).is_empty());
    }
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty(), "the install still holds the forge");
    assert_eq!(setup.runs().len(), 1);
    let outcome = Outcome::Install { state: bytes("s"), url: bytes("u") };
    step(&mut setup, NOW, &facts, Event::Done { run: install, outcome });
    let out = step(&mut setup, NOW, &facts, Event::Tick);
    let (run, plan) = started(&out);
    assert_eq!(plan, &Plan::Reconcile { forge: FORGE, adopted: Box::new([]) });
    assert!(setup.runs().get(&run).expect("the run lives").internal);
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty(), "one reconcile for the two Connecteds");
}

#[test]
fn a_deleted_accepted_installation_rewrites_the_set_then_hands_it_down() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([7, 8]);
    let out = step(
        &mut setup,
        NOW,
        &facts,
        Event::Installation { forge: FORGE, id: 7, account: None, change: Change::Deleted },
    );
    assert_eq!(names(&out).as_ref(), ["token removed", "installation"]);
    let out = step(&mut setup, NOW, &facts, Event::Tick);
    assert_eq!(names(&out).as_ref(), ["keep"]);
    let (keep, item) = kept(&out);
    assert_eq!(item, Item::Accepted);
    let Some(Request::Keep { bytes, .. }) = out.first() else { panic!("{out:?}") };
    assert_eq!(bytes.expose(), accepted_item(&[8]).expose());
    // The set is being written: the forge takes no other writer, and no second rewrite starts.
    let refused = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(94), back: None });
    assert_eq!(names(&refused).as_ref(), ["connect refused"]);
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty());
    assert!(setup.installations().deleting(FORGE));
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([8]);
    let out = step(&mut setup, NOW, &facts, Event::Kept { keep });
    assert_eq!(names(&out).as_ref(), ["installations"]);
    let Some(Request::Installations { forge: FORGE, accepted }) = out.first() else { panic!("{out:?}") };
    assert_eq!(accepted.as_ref(), [8]);
    assert!(!setup.installations().deleting(FORGE));
}

#[test]
fn a_reachable_read_answers_its_page_beside_a_writer_but_not_beside_a_reader() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let writing = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(92), back: None });
    assert_eq!(names(&writing).as_ref(), ["run"]);
    let request = Token::new(95);
    let out = step(&mut setup, NOW, &facts, Event::Reachable { forge: FORGE, request, installation: Some(7), page: 1 });
    assert_eq!(names(&out).as_ref(), ["run"]);
    let (run, plan) = started(&out);
    let Plan::Reachable { forge: FORGE, installation: Some(7), .. } = plan else { panic!("a page read: {plan:?}") };
    let again = step(
        &mut setup,
        NOW,
        &facts,
        Event::Reachable { forge: FORGE, request: Token::new(96), installation: None, page: 1 },
    );
    assert_eq!(names(&again).as_ref(), ["reachable answered"]);
    let vocabulary::Event::ReachableAnswered { answer: ReachableAnswer::Refused(ForgeRefusal::Busy), .. } =
        forge_event(&again, 0)
    else {
        panic!("a second read is busy: {again:?}")
    };
    let out = step(
        &mut setup,
        NOW,
        &facts,
        Event::Done { run, outcome: Outcome::Reachable { rows: Box::new([]), more: false } },
    );
    assert_eq!(names(&out).as_ref(), ["reachable answered"]);
    let vocabulary::Event::ReachableAnswered { forge: FORGE, request: asked, answer: ReachableAnswer::Page(page) } =
        forge_event(&out, 0)
    else {
        panic!("the page answers: {out:?}")
    };
    assert_eq!((*asked, page.rows.len(), page.more), (request, 0, false));
    assert_eq!(setup.runs().len(), 1, "the writer stays");
}

#[test]
fn a_welcome_read_that_stops_answers_by_its_why() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let event =
        Event::Welcome { forge: FORGE, request: Token::new(97), installation: 7, account: 9, login: bytes("octo") };
    let out = step(&mut setup, NOW, &facts, event);
    let (run, plan) = started(&out);
    let Plan::WelcomeRepository { installation: 7, account: 9, .. } = plan else { panic!("a welcome read: {plan:?}") };
    let failure = Failure { forge: FORGE, step: Stage::Repository, subject: bytes("7"), why: Why::Refused(404) };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    assert_eq!(names(&out).as_ref(), ["reachable answered"]);
    let vocabulary::Event::ReachableAnswered {
        answer: ReachableAnswer::ForgeRefused(AdoptionRefusal::NotFound), ..
    } = forge_event(&out, 0)
    else {
        panic!("a missing repository is not found: {out:?}")
    };
    assert!(setup.runs().is_empty());
}

#[test]
fn a_busy_forge_refuses_each_writing_request() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(91), back: None });
    let out = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(92), back: None });
    assert_eq!(names(&out).as_ref(), ["connect refused"]);
    let out =
        step(&mut setup, NOW, &facts, Event::Paste { forge: FORGE, request: Token::new(93), app: Ok(nonzero(5)) });
    assert_eq!(names(&out).as_ref(), ["connect refused"]);
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(94), back: None });
    assert_eq!(names(&out).as_ref(), ["install refused"]);
    let out = step(
        &mut setup,
        NOW,
        &facts,
        Event::Accept { forge: FORGE, request: Token::new(95), installation: nonzero(7) },
    );
    assert_eq!(names(&out).as_ref(), ["accept refused"]);
    let vocabulary::Event::AcceptAnswered { answer: AcceptAnswer::Refused(ForgeRefusal::Busy), .. } =
        forge_event(&out, 0)
    else {
        panic!("busy: {out:?}")
    };
    assert_eq!(setup.runs().len(), 1);
    assert_eq!(setup.callers(), 1);
}

#[test]
fn a_full_table_refuses_with_its_live_figure() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge()), (OTHER, forge())]));
    step(&mut setup, NOW, &facts, Event::Manifest { forge: OTHER, request: Token::new(91), back: None });
    facts.figure = 1;
    let out = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(92), back: None });
    assert_eq!(names(&out).as_ref(), ["connect refused"]);
    let full = ForgeFull { table: ForgeTable::SetupRuns, figure: 1 };
    let vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Refused(ForgeRefusal::Full(found)), .. } =
        forge_event(&out, 0)
    else {
        panic!("full: {out:?}")
    };
    assert_eq!(*found, full);
    // The table has room again at the figure the routing names now.
    facts.figure = 2;
    let out = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(93), back: None });
    assert_eq!(names(&out).as_ref(), ["run"]);
}

#[test]
fn an_ended_forge_stops_the_request_with_its_words() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").ended = true;
    let out = step(&mut setup, NOW, &facts, Event::Manifest { forge: FORGE, request: Token::new(91), back: None });
    assert_eq!(names(&out).as_ref(), ["box link", "connect ended", "connecting"]);
    let vocabulary::Event::ConnectEnded { connected: false, why: Some(why), .. } = forge_event(&out, 1) else {
        panic!("the request ends: {out:?}")
    };
    assert_eq!(why.as_ref(), b"forge ended");
    assert!(setup.runs().is_empty() && setup.callers() == 0);
    // The setup host is not running: the same.
    let mut closed = facts.clone();
    closed.forges.get_mut(&FORGE).expect("forge").ended = false;
    closed.open = false;
    let out = step(&mut setup, NOW, &closed, Event::Install { forge: FORGE, request: Token::new(92), back: None });
    assert_eq!(names(&out).as_ref(), ["box link", "install ended"]);
    let vocabulary::Event::InstallAnswered { stopped: Some(why), .. } = forge_event(&out, 1) else { panic!("{out:?}") };
    assert_eq!(why.as_ref(), b"setup host is not running");
}

#[test]
fn a_forge_waiting_on_github_or_unreachable_is_admitted_by_the_routing() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").waiting = true;
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(91), back: None });
    assert_eq!(names(&out).as_ref(), ["admit"]);
    assert!(setup.runs().is_empty(), "no run lives before the routing admits it");
    assert_eq!(setup.callers(), 1);
    facts.forges.get_mut(&FORGE).expect("forge").waiting = false;
    facts.forges.get_mut(&FORGE).expect("forge").unreachable = true;
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(92), back: None });
    assert_eq!(names(&out).as_ref(), ["admit"]);
}

#[test]
fn a_run_the_routing_ends_is_finished_or_its_caller_answered() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(91), back: None });
    let (run, _) = started(&out);
    let end = SetupEnd::Stopped { forge: FORGE, reason: bytes("setup host: busy") };
    let out = step(&mut setup, NOW, &facts, Event::Ended { run, end, full: None });
    assert_eq!(names(&out).as_ref(), ["box link", "install ended"]);
    assert!(setup.runs().is_empty() && setup.callers() == 0);
    // A run no caller of the coordinator waits on goes back to the routing.
    let end = SetupEnd::Done { forge: FORGE, outcome: SetupOutcome::Done };
    let out = step(&mut setup, NOW, &facts, Event::Ended { run: Token::new(77), end, full: None });
    assert_eq!(names(&out).as_ref(), ["setup"]);
}

#[test]
fn an_install_link_expires_with_its_state() {
    let (mut setup, facts) = (setup(), facts(&[(FORGE, forge())]));
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(91), back: None });
    let (run, _) = started(&out);
    let outcome = Outcome::Install { state: bytes("state"), url: bytes("https://github.test/install") };
    step(&mut setup, NOW, &facts, Event::Done { run, outcome });
    assert_eq!(setup.next_deadline(), Some(NOW.saturating_add(Duration::from_secs(60))));
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty());
    let late = NOW.saturating_add(Duration::from_secs(61));
    let out = step(&mut setup, late, &facts, Event::Tick);
    assert_eq!(names(&out).as_ref(), ["way ended"]);
    let vocabulary::Event::WayEnded { forge: FORGE, why } = forge_event(&out, 0) else { panic!("{out:?}") };
    assert_eq!(why.as_ref(), EXPIRED_WHY);
    assert_eq!(setup.next_deadline(), None);
}

#[test]
fn forget_drops_everything_of_the_forge() {
    let (mut setup, mut facts) = (setup(), facts(&[(FORGE, forge()), (OTHER, forge())]));
    facts.forges.get_mut(&FORGE).expect("forge").accepted = Box::new([7]);
    // A paste waiting on its origin, a held link, a mark and a rewrite waiting on its keep, on FORGE; one run on OTHER.
    let out =
        step(&mut setup, NOW, &facts, Event::Paste { forge: FORGE, request: Token::new(91), app: Ok(nonzero(5)) });
    let (run, _) = started(&out);
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: nothing() });
    let (keep, _) = kept(&out);
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    step(&mut setup, NOW, &facts, Event::Connected { forge: FORGE });
    step(&mut setup, NOW, &facts, Event::Manifest { forge: OTHER, request: Token::new(92), back: None });
    step(&mut setup, NOW, &facts, Event::Forget { forge: FORGE });
    assert_eq!(setup.runs().len(), 1);
    assert_eq!(setup.runs().first().expect("the other run").1.forge, OTHER);
    assert_eq!(setup.callers(), 1);
    assert!(!setup.installations().marked(FORGE));
    assert_eq!(setup.links().counts().returns, 0);
    // The keep no one waits on any longer is not heard.
    assert!(step(&mut setup, NOW, &facts, Event::Kept { keep }).is_empty());
    // The forge is gone from the facts too: a request for it ends.
    facts.forges.remove(&FORGE);
    let out = step(&mut setup, NOW, &facts, Event::Install { forge: FORGE, request: Token::new(93), back: None });
    assert_eq!(names(&out).as_ref(), ["box link", "install ended"]);
}
