//! A person's adoption access check, driven with events and hand-built facts.
use super::forgejo::{BOT, FORGE, bytes, facts as facts_of, forge, setup, step};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_setup::host::{Plan, Repository};
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::Token;
use temper_engine_domain_boundary::SetupEnd;
use temper_engine_domain_forge_setup::runs::Kind;
use temper_engine_domain_forge_setup::setup::{Event, Facts, Note, Plan as Stopped, Request, Setup};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_engine_domain_forge_vocabulary::{AdoptionRefusal, ForgeFull};

const REQUEST: u64 = 77;

fn ask(setup: &mut Setup, facts: &Facts, forge: u16) -> Box<[Request]> {
    let event = Event::Access {
        forge,
        request: Token::new(REQUEST),
        owner: bytes("acme"),
        name: bytes("app"),
        expected: NonZeroU64::new(9),
    };
    step(setup, facts, event)
}

/// The run an access starts, once it is admitted to the host.
fn started(out: &[Request]) -> Token {
    let [
        Request::Run {
            run,
            plan: Plan::Adopt { forge: FORGE, repository: Repository::Path { owner, name, expected } },
        },
    ] = out
    else {
        panic!("one Adopt on a path: {out:?}")
    };
    assert_eq!((owner.as_ref(), name.as_ref(), *expected), (b"acme".as_slice(), b"app".as_slice(), NonZeroU64::new(9)));
    *run
}

/// The one answer an out holds.
fn answer(out: &[Request]) -> Result<(), AdoptionRefusal> {
    for request in out {
        if let Request::Forge(event) = request
            && let vocabulary::Event::AccessAnswered { forge: FORGE, request, answer } = event.as_ref()
        {
            assert_eq!(*request, Token::new(REQUEST));
            return *answer;
        }
    }
    panic!("no access answer: {out:?}");
}

fn running() -> (Setup, Facts, Token) {
    let (mut setup, facts) = (setup(), facts_of(forge(BOT)));
    let run = started(&ask(&mut setup, &facts, FORGE));
    assert_eq!(setup.runs().get(&run).expect("the run lives").kind, Kind::Access);
    assert_eq!(setup.callers(), 1);
    (setup, facts, run)
}

#[test]
fn a_done_answers_ok() {
    let (mut setup, facts, run) = running();
    let out = step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing });
    assert_eq!(out.len(), 1);
    assert_eq!(answer(&out), Ok(()));
    assert!(setup.runs().is_empty() && setup.callers() == 0);
}

fn stop_of(at: Stage, why: Why) -> AdoptionRefusal {
    let (mut setup, facts, run) = running();
    let failure = Failure { forge: FORGE, step: at, subject: bytes("repository"), why };
    let out = step(&mut setup, &facts, Event::Stop { run, failure });
    let [Request::Note(Note::ForgeSetupStopped { number: FORGE, plan: Stopped::Adopt, stage, why: noted }), _] =
        out.as_ref()
    else {
        panic!("the stop is noted, then answered: {out:?}")
    };
    assert_eq!((*stage, *noted), (at, why));
    assert!(setup.runs().is_empty() && setup.callers() == 0);
    answer(&out).expect_err("a stop refuses")
}

#[test]
fn each_stop_maps_to_its_refusal() {
    assert_eq!(stop_of(Stage::Admin, Why::Missing), AdoptionRefusal::NoAccess);
    assert_eq!(stop_of(Stage::Admin, Why::Down), AdoptionRefusal::NoAccess);
    assert_eq!(stop_of(Stage::Repository, Why::Missing), AdoptionRefusal::NotFound);
    assert_eq!(stop_of(Stage::Repository, Why::Refused(403)), AdoptionRefusal::NoAccess);
    assert_eq!(stop_of(Stage::Person, Why::Missing), AdoptionRefusal::InvalidAnswer);
    assert_eq!(stop_of(Stage::Person, Why::Refused(403)), AdoptionRefusal::InvalidAnswer);
    for at in [Stage::Repository, Stage::Person, Stage::Bot] {
        assert_eq!(stop_of(at, Why::Down), AdoptionRefusal::Unreachable);
        assert_eq!(stop_of(at, Why::TimedOut), AdoptionRefusal::Unreachable);
        assert_eq!(stop_of(at, Why::Busy), AdoptionRefusal::InFlight);
    }
    for why in [Why::NotAdmin, Why::Unknown, Why::Unexpected, Why::Taken, Why::Crowded] {
        assert_eq!(stop_of(Stage::Repository, why), AdoptionRefusal::InvalidAnswer);
    }
}

#[test]
fn a_busy_forge_answers_in_flight_before_any_run() {
    let (mut setup, facts, run) = running();
    let out = ask(&mut setup, &facts, FORGE);
    assert_eq!(out.len(), 1);
    assert_eq!(answer(&out), Err(AdoptionRefusal::InFlight));
    assert_eq!(setup.runs().len(), 1);
    assert!(setup.runs().contains_key(&run));
    assert_eq!(setup.callers(), 1);
}

#[test]
fn a_full_table_answers_in_flight_before_any_run() {
    let (mut setup, mut facts, _) = running();
    facts.figure = 1;
    let event = Event::Access {
        forge: 4,
        request: Token::new(REQUEST),
        owner: bytes("acme"),
        name: bytes("app"),
        expected: None,
    };
    let out = step(&mut setup, &facts, event);
    let [Request::Forge(event)] = out.as_ref() else { panic!("one answer: {out:?}") };
    let vocabulary::Event::AccessAnswered { forge: 4, answer: Err(AdoptionRefusal::InFlight), .. } = event.as_ref()
    else {
        panic!("the table is full: {out:?}")
    };
    assert_eq!((setup.runs().len(), setup.callers()), (1, 1));
}

#[test]
fn an_ended_forge_answers_unreachable_and_notes_the_end() {
    let (mut setup, facts, run) = running();
    let mut gone = forge(BOT);
    gone.ended = true;
    let failure = Failure { forge: FORGE, step: Stage::Repository, subject: bytes("repository"), why: Why::Missing };
    let out = step(&mut setup, &facts_of(gone), Event::Stop { run, failure });
    assert_eq!(answer(&out), Err(AdoptionRefusal::Unreachable));
    let Some(Request::Note(Note::BoxLink { line })) = out.first() else { panic!("the end is noted: {out:?}") };
    assert_eq!(line.as_ref(), b"forge ended".as_slice());
    assert!(setup.runs().is_empty() && setup.callers() == 0);
    // The facts the run began with are unchanged: only the forge's end made the difference.
    assert!(!facts.forges.get(&FORGE).expect("the forge").ended);
}

#[test]
fn an_unserved_forge_answers_unreachable_without_a_run() {
    let (mut setup, mut facts) = (setup(), facts_of(forge(BOT)));
    facts.forges.get_mut(&FORGE).expect("the forge").served = false;
    let out = ask(&mut setup, &facts, FORGE);
    assert_eq!(answer(&out), Err(AdoptionRefusal::Unreachable));
    assert!(setup.runs().is_empty() && setup.callers() == 0);
}

fn handed_back(reason: &str, full: Option<ForgeFull>) -> Result<(), AdoptionRefusal> {
    let (mut setup, facts, run) = running();
    // The run is gone from the table, as when admission ended it: only its caller waits.
    setup.runs_mut().remove(&run);
    let end = SetupEnd::Stopped { forge: FORGE, reason: bytes(reason) };
    let out = step(&mut setup, &facts, Event::Ended { run, end, full });
    assert_eq!(setup.callers(), 0);
    answer(&out)
}

#[test]
fn an_end_handed_back_answers_in_flight_when_full_or_busy_else_unreachable() {
    let full = ForgeFull { table: vocabulary::ForgeTable::SetupRuns, figure: 4 };
    assert_eq!(handed_back("the setup table is full", Some(full)), Err(AdoptionRefusal::InFlight));
    assert_eq!(handed_back("setup host: busy", None), Err(AdoptionRefusal::InFlight));
    assert_eq!(handed_back("setup host is not running", None), Err(AdoptionRefusal::Unreachable));
}

#[test]
fn a_done_end_handed_back_answers_unreachable() {
    let (mut setup, facts, run) = running();
    setup.runs_mut().remove(&run);
    let end = SetupEnd::Done { forge: FORGE, outcome: temper_engine_domain_boundary::SetupOutcome::Done };
    let out = step(&mut setup, &facts, Event::Ended { run, end, full: None });
    assert_eq!(answer(&out), Err(AdoptionRefusal::Unreachable));
}
