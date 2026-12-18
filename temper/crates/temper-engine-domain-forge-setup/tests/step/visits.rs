//! The browser's visits to GitHub's links, decided by the coordinator's step.
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_setup::host::Plan;
use skein_forge_setup::plan::Outcome;
use skein_lib::{Duration, Map, Queue, Secret, Time, Token};
use temper_engine_domain_forge_setup::links::{BUSY_WHY, REQUEST_WHY};
use temper_engine_domain_forge_setup::setup::{Browser, Event, Facts, Forge, Limits, Request, Setup, Visit};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_protocol_records::Item;

const FORGE: u16 = 1;
const OTHER: u16 = 2;
const NOW: Time = Time::ZERO;
const CALL: Token = Token::new(500);

fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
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

fn forge(accepted: &[u64]) -> Forge {
    Forge {
        github: true,
        bot: None,
        ended: false,
        served: true,
        unreachable: false,
        waiting: false,
        connected: false,
        accepted: Box::from(accepted),
        holds_app: false,
        mark: false,
        local: None,
        making: None,
    }
}

fn facts(figure: u32, forges: &[(u16, Forge)]) -> Facts {
    let mut table = Map::with_capacity(4);
    for (number, forge) in forges {
        table.insert(*number, forge.clone()).expect("room for the forge");
    }
    Facts { open: true, advancing: true, figure, forges: table }
}

fn step(setup: &mut Setup, now: Time, facts: &Facts, event: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    setup.step(now, facts, event, &mut out);
    out.into_boxed()
}

fn visit(setup: &mut Setup, now: Time, facts: &Facts, forge: u16, visit: Visit) -> Box<[Request]> {
    step(setup, now, facts, Event::Visit { forge, call: CALL, visit })
}

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
fn maybe(text: Option<&str>) -> Option<Box<[u8]>> {
    match text {
        Some(text) => Some(bytes(text)),
        None => None,
    }
}

fn setup_visit(state: Option<&str>, request: bool) -> Visit {
    let installation = if request { None } else { NonZeroU64::new(22) };
    Visit::Setup { installation, state: maybe(state), request }
}

/// What each request is, in short.
#[expect(clippy::wildcard_enum_match_arm, reason = "the visits touch a few of the root's many events")]
fn answers(out: &[Request]) -> Box<[&'static str]> {
    let mut names = Queue::with_capacity(8);
    for request in out {
        let name = match request {
            Request::Browser { call, .. } => {
                assert_eq!(*call, CALL);
                "browser"
            }
            Request::Run { .. } => "run",
            Request::Admit { .. } => "admit",
            Request::Connect { .. } => "connect",
            Request::Note(_) => "note",
            Request::Forge(event) => match event.as_ref() {
                vocabulary::Event::WayEnded { .. } => "way ended",
                _ => "other",
            },
            _ => "other",
        };
        names.push(name);
    }
    names.into_boxed()
}

fn browser(out: &[Request]) -> &Browser {
    for request in out {
        if let Request::Browser { answer, .. } = request {
            return answer;
        }
    }
    panic!("no browser answer: {out:?}");
}

fn run_of(out: &[Request]) -> (Token, &Plan) {
    for request in out {
        if let Request::Run { run, plan } = request {
            return (*run, plan);
        }
    }
    panic!("no run started: {out:?}");
}

fn kept(out: &[Request]) -> (u64, Item) {
    for request in out {
        if let Request::Keep { keep, item, .. } = request {
            return (*keep, *item);
        }
    }
    panic!("nothing kept: {out:?}");
}

fn way_ended(out: &[Request]) -> Option<&[u8]> {
    for request in out {
        if let Request::Forge(event) = request
            && let vocabulary::Event::WayEnded { why, .. } = event.as_ref()
        {
            return Some(why);
        }
    }
    None
}

fn ended(why: Option<&str>) -> Browser {
    Browser::Ended(maybe(why))
}

fn location(status: u16, to: &str) -> Browser {
    Browser::Location { status, to: bytes(to) }
}

fn install_outcome() -> Outcome {
    Outcome::Install { state: bytes("next"), url: bytes("https://github.test/install") }
}

#[test]
fn a_live_page_is_answered_and_an_unknown_one_is_ended() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold_page(NOW, FORGE, bytes("state"), bytes("<form>"));
    let out = visit(&mut setup, NOW, &facts, FORGE, Visit::Page { state: bytes("state") });
    assert_eq!(browser(&out), &Browser::Manifest(bytes("<form>")));
    // The page stays for a reload.
    let out = visit(&mut setup, NOW, &facts, FORGE, Visit::Page { state: bytes("state") });
    assert_eq!(browser(&out), &Browser::Manifest(bytes("<form>")));
    let out = visit(&mut setup, NOW, &facts, FORGE, Visit::Page { state: bytes("other") });
    assert_eq!(browser(&out), &ended(None));
    let out = visit(&mut setup, NOW, &facts, OTHER, Visit::Page { state: bytes("state") });
    assert_eq!(browser(&out), &ended(None), "a page is its forge's");
    let late = NOW.saturating_add(Duration::from_secs(60));
    let out = visit(&mut setup, late, &facts, FORGE, Visit::Page { state: bytes("state") });
    assert_eq!(browser(&out), &ended(None), "an expired page is gone");
}

#[test]
fn the_redirect_stages_convert_and_its_done_answers_the_install_link() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold_page(NOW, FORGE, bytes("state"), bytes("<form>"));
    setup.links_mut().hold(NOW, FORGE, bytes("state"), Some(bytes("/back")));
    let visit_code = Visit::Redirect { state: bytes("state"), code: Secret::new(bytes("code")) };
    let out = visit(&mut setup, NOW, &facts, FORGE, visit_code);
    assert_eq!(answers(&out).as_ref(), ["run"]);
    let (run, plan) = run_of(&out);
    let Plan::Convert { forge: FORGE, state, .. } = plan else { panic!("a conversion: {plan:?}") };
    assert_eq!(state.as_ref(), b"state");
    assert!(setup.owns(run));
    // The page is used once: a repeat of the redirect is ended.
    let again = Visit::Redirect { state: bytes("state"), code: Secret::new(bytes("code")) };
    assert_eq!(browser(&visit(&mut setup, NOW, &facts, FORGE, again)), &ended(None));
    // The conversion keeps the origin, then installs; the install's link answers the browser.
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Made { owner: None } });
    let (keep, item) = kept(&out);
    assert_eq!(item, Item::Origin);
    let out = step(&mut setup, NOW, &facts, Event::Kept { keep });
    let (follow, plan) = run_of(&out);
    assert_eq!((follow, plan), (run, &Plan::Install { forge: FORGE }));
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: install_outcome() });
    assert_eq!(browser(&out), &location(302, "https://github.test/install"));
    let back = setup.links_mut().take(NOW, FORGE, b"next").expect("the new state is held");
    assert_eq!(back.back.as_deref(), Some(b"/back".as_slice()));
    assert!(setup.runs().is_empty() && !setup.owns(run));
}

#[test]
fn a_setup_visit_with_a_state_goes_back_or_closes_its_tab_once_accepted() {
    for (back, answer) in
        [(Some("/forges?from=manifest"), location(303, "/forges?from=manifest")), (None, Browser::Connected)]
    {
        let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
        setup.links_mut().hold(NOW, FORGE, bytes("state"), maybe(back));
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), false));
        assert_eq!(answers(&out).as_ref(), ["run"]);
        let (run, plan) = run_of(&out);
        let Plan::Accept { forge: FORGE, installation, state: Some(state) } = plan else { panic!("accept: {plan:?}") };
        assert_eq!((installation.get(), state.as_ref()), (22, b"state".as_slice()));
        let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Nothing });
        assert_eq!(browser(&out), &answer);
        assert!(way_ended(&out).is_none());
        // The state was consumed: a refresh is ended.
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), false));
        assert_eq!(answers(&out).as_ref(), ["run"], "an unknown state still goes to the host, which refuses it");
    }
}

#[test]
fn independent_install_states_each_accept_the_same_installation_and_go_back_to_their_own_page() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold(NOW, FORGE, bytes("first"), Some(bytes("/first")));
    setup.links_mut().hold(NOW, FORGE, bytes("second"), Some(bytes("/second")));
    for (state, back) in [("second", "/second"), ("first", "/first")] {
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some(state), false));
        let (run, plan) = run_of(&out);
        let Plan::Accept { forge: FORGE, installation, state: Some(held) } = plan else { panic!("accept: {plan:?}") };
        assert_eq!((installation.get(), held.as_ref()), (22, state.as_bytes()));
        let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Nothing });
        assert_eq!(browser(&out), &location(303, back));
    }
    assert_eq!(setup.links().counts().returns, 0, "both states are spent");
}

#[test]
fn a_stopped_accept_ends_its_visit_and_its_way() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), false));
    let (run, _) = run_of(&out);
    let failure = skein_forge_setup::plan::Failure {
        forge: FORGE,
        step: skein_forge_setup::plan::Stage::Installation,
        subject: bytes("accept"),
        why: skein_forge_setup::plan::Why::Missing,
    };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    assert_eq!(browser(&out), &ended(None));
    assert_eq!(way_ended(&out), Some(b"setup Installation accept: Missing".as_slice()));
}

#[test]
fn an_unknown_or_spent_state_is_refused_by_the_host_and_leaves_the_rows_end_alone() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold(NOW, FORGE, bytes("spent"), None);
    let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("spent"), false));
    let (run, _) = run_of(&out);
    step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Nothing });
    // The state is spent; GitHub's return with it, or with one never held, goes to the host, which refuses it.
    for state in ["spent", "unknown"] {
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some(state), false));
        let (run, _) = run_of(&out);
        let failure = skein_forge_setup::plan::Failure {
            forge: FORGE,
            step: skein_forge_setup::plan::Stage::State,
            subject: bytes("setup"),
            why: skein_forge_setup::plan::Why::Unknown,
        };
        let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
        assert_eq!(browser(&out), &ended(None), "{state}");
        assert_eq!(way_ended(&out), None, "{state}: the row's end is left alone");
    }
}

#[test]
fn a_state_held_past_its_life_is_refused_by_the_host_like_an_unknown_one() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold(NOW, FORGE, bytes("state"), Some(bytes("/back")));
    let late = NOW.saturating_add(Duration::from_secs(60));
    let out = visit(&mut setup, late, &facts, FORGE, setup_visit(Some("state"), false));
    let Plan::Accept { state: Some(held), .. } = run_of(&out).1 else { panic!("the host decides: {out:?}") };
    assert_eq!(held.as_ref(), b"state");
}

#[test]
fn a_redirects_conversion_stop_ends_its_visit_and_its_way_and_a_repeat_is_ended() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold_page(NOW, FORGE, bytes("state"), bytes("<form>"));
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    let redirect = || Visit::Redirect { state: bytes("state"), code: Secret::new(bytes("code")) };
    let out = visit(&mut setup, NOW, &facts, FORGE, redirect());
    let (run, _) = run_of(&out);
    let failure = skein_forge_setup::plan::Failure {
        forge: FORGE,
        step: skein_forge_setup::plan::Stage::App,
        subject: bytes("convert"),
        why: skein_forge_setup::plan::Why::Refused(404),
    };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    assert_eq!(browser(&out), &ended(None));
    assert_eq!(
        way_ended(&out),
        Some(b"setup conversion refused (404): the App may exist on GitHub without temper holding its key".as_slice())
    );
    assert!(!answers(&out).contains(&"connect"), "no App is connected");
    let out = visit(&mut setup, NOW, &facts, FORGE, redirect());
    assert_eq!((browser(&out), answers(&out).len()), (&ended(None), 1), "a repeat starts nothing");
}

#[test]
fn a_redirects_install_stop_ends_its_visit_and_its_way_with_the_app_kept_and_connecting() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    setup.links_mut().hold_page(NOW, FORGE, bytes("state"), bytes("<form>"));
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    let redirect = Visit::Redirect { state: bytes("state"), code: Secret::new(bytes("code")) };
    let (run, _) = run_of(&visit(&mut setup, NOW, &facts, FORGE, redirect));
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Made { owner: None } });
    let (keep, _) = kept(&out);
    assert_eq!(run_of(&step(&mut setup, NOW, &facts, Event::Kept { keep })).0, run, "the install follows the keep");
    let failure = skein_forge_setup::plan::Failure {
        forge: FORGE,
        step: skein_forge_setup::plan::Stage::State,
        subject: bytes("install"),
        why: skein_forge_setup::plan::Why::Crowded,
    };
    let out = step(&mut setup, NOW, &facts, Event::Stop { run, failure });
    assert_eq!(browser(&out), &ended(None));
    assert_eq!(way_ended(&out), Some(b"setup State install: Crowded".as_slice()));
    assert!(answers(&out).contains(&"connect"), "the kept App still connects");
}

#[test]
fn a_setup_visit_without_a_state_goes_to_forges_when_accepted_and_is_ended_when_not() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[22]))]));
    let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(None, false));
    assert_eq!(answers(&out).len(), 1);
    assert_eq!(browser(&out), &location(303, "/forges"));
    let facts = self::facts(4, &[(FORGE, forge(&[7]))]);
    let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(None, false));
    assert_eq!(answers(&out).len(), 1);
    assert_eq!(browser(&out), &ended(None));
}

#[test]
fn a_members_request_is_explained_and_ends_the_way_once() {
    for back in [Some("/forges"), None] {
        let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
        setup.links_mut().hold(NOW, FORGE, bytes("state"), maybe(back));
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), true));
        assert_eq!(browser(&out), &Browser::Request);
        assert_eq!(way_ended(&out), Some(REQUEST_WHY));
        assert_eq!(setup.links().counts().returns, 0);
        assert!(setup.runs().is_empty());
        // The state is spent, and a request without one is nobody's.
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), true));
        assert_eq!((browser(&out), way_ended(&out)), (&ended(None), None));
        let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(None, true));
        assert_eq!((browser(&out), way_ended(&out)), (&ended(None), None));
    }
}

/// A person's Install runs on the forge: it is busy until that run ends.
fn busy(setup: &mut Setup, facts: &Facts, forge: u16) -> Token {
    let out = step(setup, NOW, facts, Event::Install { forge, request: Token::new(91), back: None });
    run_of(&out).0
}

#[test]
fn a_visit_for_a_busy_forge_waits_for_its_run_then_accepts() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    let install = busy(&mut setup, &facts, FORGE);
    setup.links_mut().hold(NOW, FORGE, bytes("state"), Some(bytes("/back")));
    let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), false));
    assert!(out.is_empty(), "the visit waits for the forge's run: {out:?}");
    assert_eq!(setup.links().counts().visits, 1);
    // A tick while the run lives releases nothing.
    assert!(step(&mut setup, NOW, &facts, Event::Tick).is_empty());
    step(&mut setup, NOW, &facts, Event::Done { run: install, outcome: install_outcome() });
    let out = step(&mut setup, NOW, &facts, Event::Tick);
    assert_eq!(answers(&out).as_ref(), ["run"]);
    let (run, plan) = run_of(&out);
    let Plan::Accept { forge: FORGE, state: Some(_), .. } = plan else { panic!("an accept: {plan:?}") };
    assert_eq!(setup.links().counts().visits, 0);
    let out = step(&mut setup, NOW, &facts, Event::Done { run, outcome: Outcome::Nothing });
    assert_eq!(browser(&out), &location(303, "/back"));
}

#[test]
fn a_redirect_for_a_busy_forge_is_ended_and_its_way_with_it() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    let _install = busy(&mut setup, &facts, FORGE);
    setup.links_mut().hold_page(NOW, FORGE, bytes("state"), bytes("<form>"));
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    let redirect = Visit::Redirect { state: bytes("state"), code: Secret::new(bytes("code")) };
    let out = visit(&mut setup, NOW, &facts, FORGE, redirect);
    assert_eq!(browser(&out), &ended(None));
    assert_eq!(way_ended(&out), Some(BUSY_WHY));
}

#[test]
fn a_visit_waiting_past_its_life_is_ended_busy() {
    let (mut setup, facts) = (setup(), facts(4, &[(FORGE, forge(&[]))]));
    let _install = busy(&mut setup, &facts, FORGE);
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    assert!(visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), false)).is_empty());
    let almost = NOW.saturating_add(Duration::from_secs(59));
    assert!(step(&mut setup, almost, &facts, Event::Tick).is_empty());
    let late = NOW.saturating_add(Duration::from_secs(60));
    let out = step(&mut setup, late, &facts, Event::Tick);
    assert_eq!(browser(&out), &Browser::Ended(None));
    assert_eq!(way_ended(&out), Some(BUSY_WHY));
    assert_eq!(setup.links().counts().visits, 0);
}

#[test]
fn a_visit_with_no_room_is_ended_with_the_full_words() {
    let (mut setup, facts) = (setup(), facts(1, &[(FORGE, forge(&[])), (OTHER, forge(&[]))]));
    let _install = busy(&mut setup, &facts, OTHER);
    setup.links_mut().hold(NOW, FORGE, bytes("state"), None);
    let out = visit(&mut setup, NOW, &facts, FORGE, setup_visit(Some("state"), false));
    let words = temper_engine_domain_forge_setup::setup::full_words(1);
    assert_eq!(browser(&out), &Browser::Ended(Some(words.clone())));
    assert_eq!(way_ended(&out), Some(words.as_ref()));
    // The redirect has no room either, and its page is spent.
    setup.links_mut().hold_page(NOW, FORGE, bytes("again"), bytes("<form>"));
    let redirect = Visit::Redirect { state: bytes("again"), code: Secret::new(bytes("code")) };
    let out = visit(&mut setup, NOW, &facts, FORGE, redirect);
    assert_eq!(browser(&out), &Browser::Ended(Some(words)));
    assert_eq!(setup.links().counts().pages, 0);
}
