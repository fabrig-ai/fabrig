//! A managed Forgejo's admin Connect, driven with events and hand-built facts.
use super::forgejo::{BOT, FORGE, bytes, connect_ended, facts as facts_of, forge, kept, names, setup, step};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_setup::host::{File, Plan};
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::Token;
use temper_engine_domain_forge_setup::runs::Kind;
use temper_engine_domain_forge_setup::setup::{Event, Facts, Note, Plan as Stopped, Request, Setup};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_engine_domain_forge_vocabulary::{AdminStop, ConnectAnswer, CreateStep, ForgeRefusal, SetupStage};
use temper_protocol_records::Item;

const REQUEST: u64 = 91;

fn create() -> Plan {
    let files = Box::new([File { path: bytes(".forgejo/workflows/temper.yml"), content: bytes("on: push") }]);
    Plan::Create { forge: FORGE, org: bytes("acme"), repository: bytes("first"), files }
}

fn admin(setup: &mut Setup, facts: &Facts, create: Option<Result<Plan, &'static [u8]>>) -> Box<[Request]> {
    let event = Event::Admin { forge: FORGE, request: Token::new(REQUEST), pasted: Ok(()), create };
    step(setup, facts, event)
}

/// The run an admin's Connect starts, with its Reconcile.
fn reconciling(out: &[Request]) -> Token {
    assert_eq!(names(out).as_ref(), ["connecting", "run"]);
    for request in out {
        if let Request::Run { run, plan: Plan::Reconcile { forge: FORGE, adopted } } = request {
            assert!(adopted.is_empty(), "nothing is adopted");
            return *run;
        }
    }
    panic!("no Reconcile started: {out:?}");
}

/// The one keep an out holds: its number and item.
fn keeping(out: &[Request]) -> (u64, Item) {
    match out {
        [Request::KeepPasted { keep, forge: FORGE, item, .. }] => (*keep, *item),
        [Request::Keep { keep, forge: FORGE, item: Item::Origin, .. }] => (*keep, Item::Origin),
        other => panic!("not one keep: {other:?}"),
    }
}

fn created() -> Outcome {
    Outcome::Created { id: NonZeroU64::new(12).expect("an id"), branch: bytes("main") }
}

/// A Connect with a Create, up to its Create running: the run, and the facts it runs on.
fn creating() -> (Setup, Facts, Token) {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let run = reconciling(&admin(&mut setup, &facts, Some(Ok(create()))));
    let out = step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing });
    let (keep, item) = keeping(&out);
    assert_eq!(item, Item::Origin);
    let out = kept(&mut setup, &facts, keep);
    let [Request::Run { run: same, plan }] = out.as_ref() else { panic!("one Create: {out:?}") };
    assert_eq!((*same, plan), (run, &create()));
    (setup, facts, run)
}

fn ended(out: &[Request]) -> (bool, Option<Box<[u8]>>, Option<AdminStop>) {
    let (connected, why) = connect_ended(out);
    for request in out {
        if let Request::Forge(event) = request
            && let vocabulary::Event::ConnectEnded { stop, .. } = event.as_ref()
        {
            return (connected, why, *stop);
        }
    }
    unreachable!("connect_ended found one");
}

#[test]
fn reconcile_keeps_the_origin_then_the_admin_token_then_connects_locally() {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let run = reconciling(&admin(&mut setup, &facts, None));
    assert_eq!(setup.runs().get(&run).expect("the run lives").kind, Kind::Reconcile);
    assert!(setup.owns(run));
    let out = step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing });
    let (keep, item) = keeping(&out);
    assert_eq!(item, Item::Origin);
    let out = kept(&mut setup, &facts, keep);
    let (keep, item) = keeping(&out);
    assert_eq!(item, Item::AdminToken);
    assert!(setup.runs().contains_key(&run), "the run waits on the keep");
    let out = kept(&mut setup, &facts, keep);
    assert_eq!(names(&out).as_ref(), ["connect local", "connected"]);
    assert_eq!(ended(&out), (true, None, None));
    assert!(setup.runs().is_empty() && !setup.owns(run));
}

#[test]
fn a_create_runs_after_the_origin_and_first_made_comes_before_the_admin_token() {
    let (mut setup, facts, run) = creating();
    assert_eq!(setup.runs().get(&run).expect("the run lives").kind, Kind::LocalCreate);
    let out = step(&mut setup, &facts, Event::Done { run, outcome: created() });
    assert_eq!(names(&out).as_ref(), ["first made", "keep pasted"]);
    let Some(Request::Forge(made)) = out.first() else { panic!("first made first: {out:?}") };
    let vocabulary::Event::FirstMade { forge: FORGE, id: 12 } = made.as_ref() else {
        panic!("the repository: {out:?}")
    };
    let (keep, item) = keeping(&out[1..]);
    assert_eq!(item, Item::AdminToken);
    let out = kept(&mut setup, &facts, keep);
    assert_eq!(names(&out).as_ref(), ["connect local", "connected"]);
    assert_eq!(ended(&out), (true, None, None));
    assert!(setup.runs().is_empty());
}

#[test]
fn a_refused_create_stops_in_its_words_with_nothing_kept_after_the_origin() {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let words = b"the runner label is invalid".as_slice();
    let run = reconciling(&admin(&mut setup, &facts, Some(Err(words))));
    let out = step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing });
    let (keep, item) = keeping(&out);
    assert_eq!(item, Item::Origin);
    let out = kept(&mut setup, &facts, keep);
    assert_eq!(names(&out).as_ref(), ["note", "connect ended"]);
    assert_eq!(ended(&out), (false, Some(Box::from(words)), Some(AdminStop::Other)));
    assert!(setup.runs().is_empty() && setup.callers() == 0);
}

fn create_stop(failure: Failure) -> Box<[Request]> {
    let (mut setup, facts, run) = creating();
    let out = step(&mut setup, &facts, Event::Stop { run, failure });
    assert!(setup.runs().is_empty() && setup.callers() == 0);
    out
}

#[test]
fn a_create_stop_tells_the_first_repository_failed_notes_it_and_gives_the_bounded_words() {
    let failure = Failure { forge: FORGE, step: Stage::Org, subject: bytes("org"), why: Why::Refused(403) };
    let out = create_stop(failure);
    assert_eq!(names(&out).as_ref(), ["first failed", "note", "note", "connect ended"]);
    let Some(Request::Forge(failed)) = out.first() else { panic!("first failed first: {out:?}") };
    let vocabulary::Event::FirstFailed { forge: FORGE, step: CreateStep::Org } = failed.as_ref() else {
        panic!("the org step failed: {out:?}")
    };
    let Some(Request::Note(Note::ForgeSetupStopped {
        number: FORGE,
        plan: Stopped::Create,
        stage: Stage::Org,
        why: Why::Refused(403),
    })) = out.get(1)
    else {
        panic!("the Create stop is noted: {out:?}")
    };
    let (connected, why, stop) = ended(&out);
    assert!(!connected);
    assert_eq!(why.as_deref(), Some(b"making acme/first: Org (Refused(403))".as_slice()));
    assert_eq!(stop, Some(AdminStop::Refused { status: 403, stage: SetupStage::Org }));
}

#[test]
fn a_create_stops_in_at_most_256_bytes() {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let plan = Plan::Create {
        forge: FORGE,
        org: bytes(&"o".repeat(201)),
        repository: bytes(&"é".repeat(100)),
        files: Box::new([]),
    };
    let run = reconciling(&admin(&mut setup, &facts, Some(Ok(plan))));
    let (keep, _) = keeping(&step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing }));
    kept(&mut setup, &facts, keep);
    let failure = Failure { forge: FORGE, step: Stage::File, subject: bytes("file"), why: Why::Taken };
    let out = step(&mut setup, &facts, Event::Stop { run, failure });
    let (_, why, _) = ended(&out);
    let why = why.expect("words");
    // 7 + 201 + 1 bytes, then 47 of the repository's two-byte characters: the cut leaves the half one out.
    assert!(why.starts_with(b"making oooo"));
    assert_eq!(why.len(), 255);
}

fn stop_of(step_at: Stage, why: Why) -> AdminStop {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let run = reconciling(&admin(&mut setup, &facts, None));
    let failure = Failure { forge: FORGE, step: step_at, subject: bytes("admin"), why };
    let out = step(&mut setup, &facts, Event::Stop { run, failure });
    let (connected, why, stop) = ended(&out);
    assert!(!connected && why.is_some() && setup.runs().is_empty());
    stop.expect("a stop maps")
}

#[test]
fn an_admin_stop_maps_its_failure() {
    assert_eq!(stop_of(Stage::Admin, Why::NotAdmin), AdminStop::NotAdmin);
    assert_eq!(stop_of(Stage::Admin, Why::Unmarked), AdminStop::Unmarked);
    assert_eq!(stop_of(Stage::Admin, Why::Down), AdminStop::Other);
    assert_eq!(stop_of(Stage::Admin, Why::Refused(401)), AdminStop::Refused { status: 401, stage: SetupStage::Admin });
    assert_eq!(stop_of(Stage::Person, Why::Refused(403)), AdminStop::Refused { status: 403, stage: SetupStage::Admin });
    assert_eq!(stop_of(Stage::Token, Why::Refused(500)), AdminStop::Refused { status: 500, stage: SetupStage::Token });
}

#[test]
fn a_local_refusal_stops_as_other_in_its_words() {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let words = b"the pasted value is not a token".as_slice();
    let event = Event::Admin { forge: FORGE, request: Token::new(REQUEST), pasted: Err(words), create: None };
    let out = step(&mut setup, &facts, event);
    assert_eq!(names(&out).as_ref(), ["connecting", "note", "connect ended"]);
    assert_eq!(ended(&out), (false, Some(Box::from(words)), Some(AdminStop::Other)));
    assert!(setup.runs().is_empty() && setup.callers() == 0);
}

#[test]
fn a_busy_forge_is_refused_before_a_run() {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let run = reconciling(&admin(&mut setup, &facts, None));
    let out = admin(&mut setup, &facts, None);
    assert_eq!(names(&out).as_ref(), ["connect refused"]);
    let [Request::Forge(event)] = out.as_ref() else { panic!("one refusal: {out:?}") };
    let vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Refused(ForgeRefusal::Busy), .. } = event.as_ref()
    else {
        panic!("the forge is busy: {out:?}")
    };
    assert_eq!(setup.runs().len(), 1);
    assert!(setup.runs().contains_key(&run));
}

#[test]
fn an_ended_forge_at_a_kept_stops_the_run() {
    let mut gone = forge(BOT);
    gone.ended = true;
    // At the origin's Kept, and at the admin token's.
    for at in [Item::Origin, Item::AdminToken] {
        let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
        let run = reconciling(&admin(&mut setup, &facts, None));
        let out = step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing });
        let (mut keep, mut item) = keeping(&out);
        if at == Item::AdminToken {
            (keep, item) = keeping(&kept(&mut setup, &facts, keep));
        }
        assert_eq!(item, at);
        let out = kept(&mut setup, &facts_of(gone.clone()), keep);
        assert_eq!(names(&out).as_ref(), ["note", "connect ended"]);
        assert_eq!(ended(&out), (false, Some(Box::from(b"forge ended".as_slice())), Some(AdminStop::Other)));
        assert!(setup.runs().is_empty());
    }
}
