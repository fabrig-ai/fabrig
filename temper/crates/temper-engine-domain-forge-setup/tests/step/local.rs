//! The start of an owned, managed or fake Forgejo, driven with events and hand-built facts.
use super::forgejo::{FORGE, bytes, facts as facts_of, forge, kept, setup, step};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_connection::settings::Kind as ForgeKind;
use skein_forge_setup::host::Plan;
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::{Secret, Token};
use temper_engine_domain_forge_setup::local::{
    Admin, FileStep, First, Local, LocalFact, ReadAgain, Source, Stop, Trigger, Unread,
};
use temper_engine_domain_forge_setup::runs::{Extra, Kind, Run};
use temper_engine_domain_forge_setup::setup::{Event, Facts, Note, Plan as Stopped, Request, Setup, full_words};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_engine_domain_forge_vocabulary::{Connection, ForgeFull, ForgeTable, PersonAnswer};
use temper_protocol_records::Item;
use temper_protocol_records_forge::NotConnected;

fn local(source: Source, trigger: Trigger) -> Local {
    Local {
        source,
        trigger,
        pending: true,
        restored: true,
        read_again: ReadAgain::No,
        handover: None,
        file: FileStep::Idle,
        first: None,
        repositories: 0,
        adopting: None,
    }
}

/// The first repository a start makes: the Create the routing built, and its names.
fn first() -> First {
    let (org, repository): (Box<[u8]>, Box<[u8]>) = (Box::from(*b"acme"), Box::from(*b"shop"));
    let plan = Plan::Create { forge: FORGE, org: org.clone(), repository: repository.clone(), files: Box::new([]) };
    First { plan, org, repository }
}

/// The start of a managed forge, which reconciles at once, with a first repository and seeded repositories.
fn reconciled_start(trigger: Trigger, first: Option<First>, repositories: u64) -> (Setup, Facts, Token) {
    let (mut setup, facts) = started(Source::Managed, trigger, read_of(Admin::Valid, None));
    let start = setup.local_mut(FORGE).expect("the start");
    start.first = first;
    start.repositories = repositories;
    let reconcile = reconciling(&tick(&mut setup, &facts));
    (setup, facts, reconcile)
}

/// The run an out starts with an Adopt of the repository.
fn adopting(setup: &Setup, out: &[Request], id: u64) -> Token {
    let [Request::Run { run, plan: Plan::Adopt { forge: FORGE, repository } }] = out else {
        panic!("no Adopt: {out:?}")
    };
    assert_eq!(*repository, skein_forge_setup::host::Repository::Id(NonZeroU64::new(id).expect("a repository")));
    assert_eq!(setup.runs().get(run).expect("the run lives").kind, Kind::Adopt);
    *run
}

/// The tick starts the Adopt of the repository.
fn adopting_next(setup: &mut Setup, facts: &Facts, id: u64) -> Token {
    let out = tick(setup, facts);
    adopting(setup, &out, id)
}

fn made(id: u64) -> Outcome {
    Outcome::Created { id: NonZeroU64::new(id).expect("an id"), branch: Box::from(*b"main") }
}

fn read_of(admin: Admin, origin: Option<NotConnected>) -> LocalFact {
    LocalFact { admin, origin, adopted: Box::from([4_u64, 5]) }
}

/// A forge whose start is kept, and the facts its steps read.
fn started(source: Source, trigger: Trigger, read: LocalFact) -> (Setup, Facts) {
    let mut setup = setup();
    let mut served = forge("temper-bot");
    served.local = Some(read);
    let facts = facts_of(served);
    let out = step(&mut setup, &facts, Event::LocalKept { forge: FORGE, local: local(source, trigger) });
    assert!(out.is_empty(), "keeping a start says nothing");
    (setup, facts)
}

fn tick(setup: &mut Setup, facts: &Facts) -> Box<[Request]> {
    step(setup, facts, Event::Tick)
}

#[expect(clippy::wildcard_enum_match_arm, reason = "the start answers with a few of the root's many events")]
fn shape(out: &[Request]) -> Box<[&'static str]> {
    let mut names = skein_lib::Queue::with_capacity(8);
    for request in out {
        names.push(match request {
            Request::Run { .. } => "run",
            Request::ReadHandover { .. } => "read",
            Request::RemoveHandover { .. } => "remove",
            Request::Keep { .. } => "keep",
            Request::ConnectLocal { .. } => "connect",
            Request::Note(_) => "note",
            Request::Forge(event) => match event.as_ref() {
                vocabulary::Event::Connection { .. } => "state",
                vocabulary::Event::PersonOf { .. } => "person",
                vocabulary::Event::FirstMade { .. } => "made",
                vocabulary::Event::FirstFailed { .. } => "first failed",
                _ => "other",
            },
            _ => "other",
        });
    }
    names.into_boxed()
}

/// The connections an out gives the root, in order.
fn states(out: &[Request]) -> Box<[Connection]> {
    let mut states = skein_lib::Queue::with_capacity(4);
    for request in out {
        if let Request::Forge(event) = request
            && let vocabulary::Event::Connection { forge: FORGE, state } = event.as_ref()
        {
            states.push(state.clone());
        }
    }
    states.into_boxed()
}

/// The forge's start.
fn start(setup: &Setup) -> &Local {
    setup.local(FORGE).expect("the forge has a start")
}

/// The file's call is waiting for the routing's answer.
fn reading_file(setup: &Setup) -> bool {
    match start(setup).file {
        FileStep::Reading { .. } => true,
        FileStep::Idle | FileStep::Read(_) | FileStep::Removing { .. } | FileStep::Removed { .. } => false,
    }
}

/// The one request an out holds is the connect: the start has nothing left to make or adopt.
fn connects(out: &[Request]) {
    let [Request::ConnectLocal { forge: FORGE }] = out else { panic!("not the connect: {out:?}") };
}

fn failed(words: &str) -> Connection {
    Connection::SetUpFailed { why: bytes(words) }
}

/// The one stop an out notes.
fn stop_of(out: &[Request]) -> &Stop {
    for request in out {
        if let Request::Note(Note::LocalStopped { number: FORGE, stop }) = request {
            return stop;
        }
    }
    panic!("no stop noted: {out:?}");
}

/// The run an out asks the routing to read the handover with.
fn reading(out: &[Request]) -> Token {
    for request in out {
        if let Request::ReadHandover { forge: FORGE, run } = request {
            return *run;
        }
    }
    panic!("no read asked: {out:?}");
}

fn secret(text: &str) -> Secret {
    Secret::new(bytes(text))
}

fn read_ended(setup: &mut Setup, facts: &Facts, run: Token, result: Result<Option<Secret>, Unread>) {
    let out = step(setup, facts, Event::HandoverRead { forge: FORGE, run, result });
    assert!(out.is_empty(), "an answer waits for the tick: {out:?}");
}

/// The run an out starts with a Reconcile of the adopted ids.
fn reconciling(out: &[Request]) -> Token {
    assert_eq!(shape(out).as_ref(), ["state", "run"]);
    assert_eq!(states(out).as_ref(), [Connection::Connecting]);
    let Some(Request::Run { run, plan: Plan::Reconcile { forge: FORGE, adopted } }) = out.get(1) else {
        panic!("no Reconcile: {out:?}")
    };
    assert_eq!(adopted.as_ref(), [4, 5]);
    *run
}

/// A Reconcile's end through the Origin's keep, up to the hand back.
fn reconciled(setup: &mut Setup, facts: &Facts, run: Token, outcome: Outcome) -> Box<[Request]> {
    let out = step(setup, facts, Event::Done { run, outcome });
    let Some(Request::Keep { keep, forge: FORGE, item: Item::Origin, .. }) = out.last() else {
        panic!("the Origin is kept: {out:?}")
    };
    assert!(setup.runs().contains_key(&run), "the run waits on the keep");
    kept(setup, facts, *keep)
}

fn failure(step: Stage, why: Why) -> Failure {
    Failure { forge: FORGE, step, subject: bytes("admin"), why }
}

#[test]
fn a_prepared_start_reads_takes_over_removes_reconciles_keeps_the_origin_then_connects() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["read", "state"]);
    assert_eq!(states(&out).as_ref(), [Connection::Connecting]);
    let run = reading(&out);
    assert!(reading_file(&setup) && !start(&setup).pending);
    assert!(tick(&mut setup, &facts).is_empty(), "nothing is due while the file is read");
    read_ended(&mut setup, &facts, run, Ok(Some(secret("admin-token"))));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["state", "run"]);
    assert_eq!(states(&out).as_ref(), [Connection::Connecting]);
    let Some(Request::Run { run: takeover, plan: Plan::TakeOver { forge: FORGE, admin_token } }) = out.get(1) else {
        panic!("no TakeOver: {out:?}")
    };
    assert_eq!(admin_token.expose(), b"admin-token");
    assert_eq!(setup.runs().get(takeover).expect("the run lives").kind, Kind::LocalTakeOver);
    let takeover = *takeover;
    let out = step(&mut setup, &facts, Event::Done { run: takeover, outcome: Outcome::Nothing });
    let [Request::RemoveHandover { forge: FORGE, run }] = out.as_ref() else { panic!("not the removal: {out:?}") };
    assert_eq!(*run, takeover);
    assert_eq!(setup.runs().get(&takeover).expect("the run lives").kind, Kind::LocalRemoval);
    let out = step(&mut setup, &facts, Event::HandoverRemoved { forge: FORGE, run: takeover, result: Ok(()) });
    assert!(out.is_empty(), "the removal waits for the tick");
    let reconcile = reconciling(&tick(&mut setup, &facts));
    assert!(!setup.runs().contains_key(&takeover), "the removal is over");
    assert_eq!(setup.runs().get(&reconcile).expect("the run lives").kind, Kind::LocalReconcile);
    let id = NonZeroU64::new(9);
    let out = step(&mut setup, &facts, Event::Done { run: reconcile, outcome: Outcome::Person { id } });
    assert_eq!(shape(&out).as_ref(), ["person", "keep"]);
    let Some(Request::Forge(person)) = out.first() else { panic!("the person first: {out:?}") };
    let vocabulary::Event::PersonOf { forge: FORGE, answer: PersonAnswer::Is(9) } = person.as_ref() else {
        panic!("the person: {out:?}")
    };
    assert_eq!(setup.runs().get(&reconcile).expect("the run lives").kind, Kind::LocalConnect);
    let Some(Request::Keep { keep, item: Item::Origin, .. }) = out.last() else { panic!("the Origin: {out:?}") };
    let out = kept(&mut setup, &facts, *keep);
    connects(&out);
    assert!(setup.runs().is_empty(), "the start goes on without a run");
    assert!(tick(&mut setup, &facts).is_empty(), "nothing is left due");
}

#[test]
fn a_prepared_start_with_no_file_goes_straight_to_the_reconcile() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    connects(&out);
}

#[test]
fn a_managed_start_reconciles_at_once_and_without_an_admin_record_is_not_connected() {
    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Valid, None));
    reconciling(&tick(&mut setup, &facts));
    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Missing, None));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["state"]);
    assert_eq!(states(&out).as_ref(), [Connection::NotConnected]);
    assert!(setup.runs().is_empty());
}

#[test]
fn a_prepared_start_without_an_admin_record_stops_not_prepared_as_its_trigger_shows() {
    let words = "the box's preparation left no handover";
    for (trigger, state) in [
        (Trigger::Start, Connection::NotConnected),
        (Trigger::StartAsked, Connection::NotSetUp),
        (Trigger::Asked, failed(words)),
    ] {
        let (mut setup, facts) = started(Source::Prepared, trigger, read_of(Admin::Missing, None));
        let run = reading(&tick(&mut setup, &facts));
        read_ended(&mut setup, &facts, run, Ok(None));
        let out = tick(&mut setup, &facts);
        assert_eq!(shape(&out).as_ref(), ["note", "state"], "{trigger:?}");
        assert_eq!(stop_of(&out), &Stop::NotPrepared);
        assert_eq!(states(&out).as_ref(), [state], "{trigger:?}");
    }
}

#[test]
fn a_fake_start_without_a_handover_is_not_set_up() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::StartFake, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["state"]);
    assert_eq!(states(&out).as_ref(), [Connection::NotSetUp]);
    assert!(setup.runs().is_empty());
}

#[test]
fn an_unreadable_file_stops_and_discards_what_the_start_held() {
    for (why, words) in [
        (Unread::TooLarge, "the handover is unreadable: forge 3's admin_token: TooLarge"),
        (Unread::Kernel(13), "the handover is unreadable: forge 3's admin_token: Kernel(13)"),
    ] {
        for (trigger, state) in [(Trigger::Asked, failed(words)), (Trigger::Start, Connection::NotConnected)] {
            let (mut setup, facts) = started(Source::Prepared, trigger, read_of(Admin::Valid, None));
            let run = reading(&tick(&mut setup, &facts));
            read_ended(&mut setup, &facts, run, Err(why));
            let out = tick(&mut setup, &facts);
            // No removal is asked: the unreadable file is left where it is.
            assert_eq!(shape(&out).as_ref(), ["note", "state"], "{why:?}");
            assert_eq!(stop_of(&out), &Stop::Unreadable { why });
            assert_eq!(states(&out).as_ref(), [state], "{why:?} {trigger:?}");
            assert!(start(&setup).handover.is_none() && start(&setup).file.idle());
        }
    }
}

#[test]
fn a_failed_removal_stops_with_its_errno() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Asked, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(Some(secret("admin-token"))));
    let out = tick(&mut setup, &facts);
    let Some(Request::Run { run: takeover, .. }) = out.get(1) else { panic!("no TakeOver: {out:?}") };
    let takeover = *takeover;
    step(&mut setup, &facts, Event::Done { run: takeover, outcome: Outcome::Nothing });
    step(&mut setup, &facts, Event::HandoverRemoved { forge: FORGE, run: takeover, result: Err(13_i32) });
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["note", "state"]);
    assert_eq!(stop_of(&out), &Stop::Removal { errno: 13_i32 });
    assert_eq!(states(&out).as_ref(), [failed("removing the handover: forge 3's admin_token: errno 13")]);
    assert!(setup.runs().is_empty(), "the removal's run is over");
}

#[test]
fn an_answer_for_another_run_changes_nothing() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, Token::new(999), Ok(None));
    assert!(reading_file(&setup));
    let removal = step(&mut setup, &facts, Event::HandoverRemoved { forge: FORGE, run, result: Ok(()) });
    assert!(removal.is_empty());
    assert!(reading_file(&setup));
    assert!(!setup.local_due(FORGE));
}

#[test]
fn a_record_of_another_forge_is_noted_and_fails_the_start_unless_it_began_with_the_box() {
    let other = NotConnected::OtherForge { kind: ForgeKind::GitHub, api: Box::from("10.0.0.1:3000") };
    let words = "reconciling: its records were made for github at 10.0.0.1:3000";
    for (trigger, expected) in [(Trigger::Start, None), (Trigger::Asked, Some(failed(words)))] {
        let (mut setup, facts) = started(Source::Managed, trigger, read_of(Admin::Valid, Some(other.clone())));
        let out = tick(&mut setup, &facts);
        let Some(Request::Note(Note::ForgeNotConnected { number: FORGE, why })) = out.last() else {
            panic!("the records are noted: {out:?}")
        };
        assert_eq!(why, &other);
        assert_eq!(states(&out).as_ref(), expected.as_slice(), "{trigger:?}");
        assert!(setup.runs().is_empty(), "no Reconcile is started");
    }
}

#[test]
fn unreadable_records_fail_the_start_in_their_words() {
    let (mut setup, facts) = started(Source::Managed, Trigger::StartAsked, read_of(Admin::Unreadable, None));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["state", "note"]);
    assert_eq!(states(&out).as_ref(), [failed("reconciling: its records are unreadable")]);
    let Some(Request::Note(Note::ForgeNotConnected { why: NotConnected::Unreadable, .. })) = out.last() else {
        panic!("the records are noted: {out:?}")
    };
    let (mut setup, facts) =
        started(Source::Managed, Trigger::Start, read_of(Admin::Valid, Some(NotConnected::Unreadable)));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["note"]);
}

#[test]
fn a_busy_forge_stops_the_asked_start_busy() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run =
        Run { forge: FORGE, kind: Kind::Manifest, internal: false, extra: Extra::found(Connection::NotConnected) };
    setup.runs_mut().insert(Token::new(1), run).expect("room for a run");
    let out = step(&mut setup, &facts, Event::LocalStarted { forge: FORGE });
    assert_eq!(shape(&out).as_ref(), ["note", "state"]);
    assert_eq!(stop_of(&out), &Stop::Busy);
    assert_eq!(states(&out).as_ref(), [failed("taking the handover: setup host busy")]);
}

#[test]
fn one_forges_stopped_start_leaves_another_forges_start_and_facts_untouched() {
    const OTHER: u16 = 4;
    let (mut setup, mut facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let mut other = forge("other-bot");
    other.local = Some(read_of(Admin::Valid, None));
    facts.forges.insert(OTHER, other).expect("room for the other forge");
    step(&mut setup, &facts, Event::LocalKept { forge: OTHER, local: local(Source::Managed, Trigger::Start) });
    let facts_before = facts.forges.get(&OTHER).cloned();
    let run =
        Run { forge: FORGE, kind: Kind::Manifest, internal: false, extra: Extra::found(Connection::NotConnected) };
    setup.runs_mut().insert(Token::new(1), run).expect("room for a run");
    let out = step(&mut setup, &facts, Event::LocalStarted { forge: FORGE });
    assert_eq!(stop_of(&out), &Stop::Busy);
    assert_eq!(
        states(&out).as_ref(),
        [failed("taking the handover: setup host busy")],
        "only the stopped forge is told"
    );
    let kept = setup.local(OTHER).expect("the other forge keeps its start");
    assert!(kept.pending && kept.restored && kept.handover.is_none() && kept.file.idle(), "its start is as it was");
    assert_eq!(facts.forges.get(&OTHER).cloned(), facts_before, "the other forge's facts are as they were");
    assert!(setup.local_due(OTHER), "the other forge's start still waits its turn");
}

#[test]
fn a_full_table_stops_a_pending_start_in_the_full_words() {
    let (mut setup, mut facts) = started(Source::Managed, Trigger::Asked, read_of(Admin::Valid, None));
    facts.figure = 0;
    let out = tick(&mut setup, &facts);
    let full = ForgeFull { table: ForgeTable::SetupRuns, figure: 0 };
    assert_eq!(stop_of(&out), &Stop::Full(full));
    assert_eq!(states(&out).as_ref(), [Connection::SetUpFailed { why: full_words(0) }]);
}

#[test]
fn an_unserved_or_unreachable_forge_stops_the_start_missing() {
    for unreachable in [false, true] {
        let (mut setup, mut facts) = started(Source::Managed, Trigger::Asked, read_of(Admin::Valid, None));
        let fact = facts.forges.get_mut(&FORGE).expect("the forge");
        fact.served = unreachable;
        fact.unreachable = unreachable;
        let out = tick(&mut setup, &facts);
        assert_eq!(stop_of(&out), &Stop::Missing, "unreachable: {unreachable}");
        assert_eq!(states(&out).as_ref(), [failed("taking the handover: setup host missing")]);
    }
}

#[test]
fn a_takeover_stopped_for_a_handover_that_is_not_an_admins_names_its_step_and_removes_nothing() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Asked, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(Some(secret("plain-token"))));
    let out = tick(&mut setup, &facts);
    let Some(Request::Run { run: takeover, .. }) = out.get(1) else { panic!("no TakeOver: {out:?}") };
    let out = step(&mut setup, &facts, Event::Stop { run: *takeover, failure: failure(Stage::Admin, Why::NotAdmin) });
    assert_eq!(shape(&out).as_ref(), ["note", "state"], "a stopped takeover asks no removal of the handover");
    let expected = Stop::Stopped { plan: Stopped::TakeOver, stage: Stage::Admin, why: Why::NotAdmin };
    assert_eq!(stop_of(&out), &expected);
    assert_eq!(states(&out).as_ref(), [failed("taking the handover: Admin: NotAdmin")]);
    assert!(setup.runs().is_empty());
}

#[test]
fn a_takeover_or_reconcile_stop_fails_the_start_with_its_words() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Asked, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(Some(secret("admin-token"))));
    let out = tick(&mut setup, &facts);
    let Some(Request::Run { run: takeover, .. }) = out.get(1) else { panic!("no TakeOver: {out:?}") };
    let out =
        step(&mut setup, &facts, Event::Stop { run: *takeover, failure: failure(Stage::Token, Why::Refused(403)) });
    assert_eq!(shape(&out).as_ref(), ["note", "state"]);
    let expected = Stop::Stopped { plan: Stopped::TakeOver, stage: Stage::Token, why: Why::Refused(403) };
    assert_eq!(stop_of(&out), &expected);
    assert_eq!(states(&out).as_ref(), [failed("taking the handover: Token: Refused(403)")]);
    assert!(setup.runs().is_empty());

    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Valid, None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let out = step(&mut setup, &facts, Event::Stop { run: reconcile, failure: failure(Stage::Admin, Why::NotAdmin) });
    let expected = Stop::Stopped { plan: Stopped::Reconcile, stage: Stage::Admin, why: Why::NotAdmin };
    assert_eq!(stop_of(&out), &expected);
    assert_eq!(states(&out).as_ref(), [failed("reconciling: Admin: NotAdmin")], "a managed start shows its stops");
    assert!(setup.runs().is_empty());

    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let out = step(&mut setup, &facts, Event::Stop { run: reconcile, failure: failure(Stage::Bot, Why::Missing) });
    assert_eq!(states(&out).as_ref(), [Connection::NotConnected], "a prepared start that began with the box hides it");
}

#[test]
fn an_asked_start_with_no_file_reconciles_the_kept_token_and_names_its_stop() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Asked, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let refused = failure(Stage::Admin, Why::Refused(401));
    let out = step(&mut setup, &facts, Event::Stop { run: reconcile, failure: refused });
    assert_eq!(shape(&out).as_ref(), ["note", "state"]);
    let expected = Stop::Stopped { plan: Stopped::Reconcile, stage: Stage::Admin, why: Why::Refused(401) };
    assert_eq!(stop_of(&out), &expected);
    assert_eq!(states(&out).as_ref(), [failed("reconciling: Admin: Refused(401)")]);
    assert!(setup.runs().is_empty());
}

#[test]
fn a_restored_forge_reads_the_file_once_more_after_its_reconcile() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    setup.local_mut(FORGE).expect("the start").read_again = ReadAgain::AfterReconcile;
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    let [Request::ReadHandover { forge: FORGE, .. }] = out.as_ref() else { panic!("the file is read again: {out:?}") };
    let again = reading(&out);
    assert_ne!(again, run);
    read_ended(&mut setup, &facts, again, Ok(None));
    let out = tick(&mut setup, &facts);
    connects(&out);
    assert_eq!(start(&setup).read_again, ReadAgain::No);
}

#[test]
fn a_file_found_by_the_second_read_starts_a_takeover() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    setup.local_mut(FORGE).expect("the start").read_again = ReadAgain::AfterReconcile;
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let again = reading(&reconciled(&mut setup, &facts, reconcile, Outcome::Nothing));
    read_ended(&mut setup, &facts, again, Ok(Some(secret("late-token"))));
    let out = tick(&mut setup, &facts);
    let Some(Request::Run { plan: Plan::TakeOver { .. }, .. }) = out.get(1) else { panic!("no TakeOver: {out:?}") };
}

#[test]
fn a_start_asked_while_a_making_runs_waits_for_it_then_reads_the_file() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    setup.local_mut(FORGE).expect("the start").pending = false;
    let making =
        Run { forge: FORGE, kind: Kind::Making, internal: true, extra: Extra::found(Connection::NotConnected) };
    setup.runs_mut().insert(Token::new(1), making).expect("room for a run");
    let out = step(&mut setup, &facts, Event::LocalStarted { forge: FORGE });
    assert!(out.is_empty(), "a making holds the ask back");
    assert!(start(&setup).pending && start(&setup).trigger == Trigger::Asked);
    assert!(!setup.local_due(FORGE), "not while the making runs");
    setup.runs_mut().remove(&Token::new(1));
    assert!(setup.local_due(FORGE));
    let out = tick(&mut setup, &facts);
    assert_eq!(shape(&out).as_ref(), ["read", "state"]);
}

#[test]
fn a_start_asked_for_a_forge_with_no_start_is_not_connected() {
    let facts = facts_of(forge("temper-bot"));
    let out = step(&mut setup(), &facts, Event::LocalStarted { forge: FORGE });
    assert_eq!(states(&out).as_ref(), [Connection::NotConnected]);
}

#[test]
fn a_pending_start_waits_for_the_box_to_restore() {
    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Valid, None));
    setup.local_mut(FORGE).expect("the start").restored = false;
    assert!(!setup.local_due(FORGE));
    assert!(tick(&mut setup, &facts).is_empty());
    assert!(step(&mut setup, &facts, Event::Restored).is_empty());
    assert!(setup.local_due(FORGE));
    reconciling(&tick(&mut setup, &facts));
}

#[test]
fn a_forgotten_forge_keeps_no_start() {
    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Valid, None));
    step(&mut setup, &facts, Event::Forget { forge: FORGE });
    assert!(setup.local(FORGE).is_none() && !setup.local_due(FORGE));
}

#[test]
fn after_the_origin_the_first_repository_is_made_then_the_start_connects() {
    let (mut setup, facts, reconcile) = reconciled_start(Trigger::Start, Some(first()), 0);
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    assert_eq!(shape(&out).as_ref(), ["run"]);
    let [Request::Run { run, plan: Plan::Create { forge: FORGE, org, repository, .. } }] = out.as_ref() else {
        panic!("no Create: {out:?}")
    };
    assert_eq!((org.as_ref(), repository.as_ref()), (b"acme".as_slice(), b"shop".as_slice()));
    let run = *run;
    let active = setup.runs().get(&run).expect("the run lives");
    assert!(active.kind == Kind::LocalCreate && active.internal);
    assert!(start(&setup).first.is_none(), "the first repository is made once");
    assert!(tick(&mut setup, &facts).is_empty(), "nothing is due while the Create runs");
    let out = step(&mut setup, &facts, Event::Done { run, outcome: made(7) });
    assert_eq!(shape(&out).as_ref(), ["made", "connect"]);
    let Some(Request::Forge(event)) = out.first() else { panic!("the first is made: {out:?}") };
    let vocabulary::Event::FirstMade { forge: FORGE, id: 7 } = event.as_ref() else {
        panic!("not the first made: {out:?}")
    };
    assert!(setup.runs().is_empty());
}

#[test]
fn a_made_first_repository_goes_on_to_the_adoptions() {
    let (mut setup, facts, reconcile) = reconciled_start(Trigger::Start, Some(first()), 1);
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    let [Request::Run { run, plan: Plan::Create { .. } }] = out.as_ref() else { panic!("no Create: {out:?}") };
    let out = step(&mut setup, &facts, Event::Done { run: *run, outcome: made(1) });
    assert_eq!(shape(&out).as_ref(), ["made"]);
    let adopt = adopting_next(&mut setup, &facts, 1);
    connects(&step(&mut setup, &facts, Event::Done { run: adopt, outcome: Outcome::Nothing }));
}

#[test]
fn a_create_stop_fails_the_first_repository_and_the_start_in_its_words() {
    let (mut setup, facts, reconcile) = reconciled_start(Trigger::Start, Some(first()), 2);
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    let [Request::Run { run, .. }] = out.as_ref() else { panic!("no Create: {out:?}") };
    let out = step(&mut setup, &facts, Event::Stop { run: *run, failure: failure(Stage::Org, Why::Refused(403)) });
    assert_eq!(shape(&out).as_ref(), ["first failed", "note", "state"]);
    let Some(Request::Forge(event)) = out.first() else { panic!("the first failed: {out:?}") };
    let vocabulary::Event::FirstFailed { forge: FORGE, step: vocabulary::CreateStep::Org } = event.as_ref() else {
        panic!("not an Org failure: {out:?}")
    };
    let Some(Request::Note(Note::ForgeSetupStopped { number: FORGE, plan, stage, why })) = out.get(1) else {
        panic!("the stop is noted: {out:?}")
    };
    assert_eq!((*plan, *stage, *why), (Stopped::Create, Stage::Org, Why::Refused(403)));
    assert_eq!(states(&out).as_ref(), [failed("making acme/shop: Org (Refused(403))")]);
    assert!(setup.runs().is_empty());
    assert!(!setup.local_adopting(FORGE), "no adoption follows a failed first repository");
    assert!(tick(&mut setup, &facts).is_empty());
}

#[test]
fn seeded_repositories_are_adopted_in_order_skipping_the_adopted_then_the_start_connects() {
    let (mut setup, mut facts, reconcile) = reconciled_start(Trigger::Start, None, 3);
    facts.forges.get_mut(&FORGE).expect("the forge").local =
        Some(LocalFact { admin: Admin::Valid, origin: None, adopted: Box::from([2_u64]) });
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    assert!(out.is_empty(), "the adoptions wait for the tick");
    assert!(setup.local_adopting(FORGE) && setup.local_adoption_due(FORGE, facts.figure));
    let out = tick(&mut setup, &facts);
    let first = adopting(&setup, &out, 1);
    assert!(!setup.local_adoption_due(FORGE, facts.figure), "one Adopt at a time");
    assert!(tick(&mut setup, &facts).is_empty());
    assert!(step(&mut setup, &facts, Event::Done { run: first, outcome: Outcome::Nothing }).is_empty());
    assert_eq!(start(&setup).adopting, Some(2));
    let out = tick(&mut setup, &facts);
    let third = adopting(&setup, &out, 3);
    connects(&step(&mut setup, &facts, Event::Done { run: third, outcome: Outcome::Nothing }));
    assert!(!setup.local_adopting(FORGE) && setup.runs().is_empty());
}

#[test]
fn an_adoption_ends_at_the_repository_adopted_last_with_the_rest_already_adopted() {
    let (mut setup, mut facts, reconcile) = reconciled_start(Trigger::Start, None, 2);
    facts.forges.get_mut(&FORGE).expect("the forge").local =
        Some(LocalFact { admin: Admin::Valid, origin: None, adopted: Box::from([1_u64, 2]) });
    assert!(reconciled(&mut setup, &facts, reconcile, Outcome::Nothing).is_empty());
    connects(&tick(&mut setup, &facts));
    assert!(!setup.local_adopting(FORGE));
}

#[test]
fn an_adopt_stop_fails_the_start_or_hides_it_by_its_trigger() {
    for (trigger, expected) in
        [(Trigger::Start, Connection::NotConnected), (Trigger::Asked, failed("adopting: Admin: NotAdmin"))]
    {
        let (mut setup, facts, reconcile) = reconciled_start(trigger, None, 2);
        assert!(reconciled(&mut setup, &facts, reconcile, Outcome::Nothing).is_empty());
        let run = adopting_next(&mut setup, &facts, 1);
        // A managed start shows its stops, a prepared one that began with the box hides them.
        setup.local_mut(FORGE).expect("the start").source = Source::Prepared;
        let out = step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Admin, Why::NotAdmin) });
        assert_eq!(shape(&out).as_ref(), ["note", "state"], "{trigger:?}");
        let stopped = Stop::Stopped { plan: Stopped::Adopt, stage: Stage::Admin, why: Why::NotAdmin };
        assert_eq!(stop_of(&out), &stopped);
        assert_eq!(states(&out).as_ref(), [expected]);
        assert!(setup.runs().is_empty() && !setup.local_adopting(FORGE));
        assert!(tick(&mut setup, &facts).is_empty(), "the next repository is not started");
    }
}

#[test]
fn an_adoption_waits_for_room_and_for_a_free_forge() {
    let (mut setup, mut facts, reconcile) = reconciled_start(Trigger::Start, None, 1);
    assert!(reconciled(&mut setup, &facts, reconcile, Outcome::Nothing).is_empty());
    facts.figure = 0;
    assert!(!setup.local_adoption_due(FORGE, facts.figure));
    assert!(tick(&mut setup, &facts).is_empty(), "no room for a run");
    facts.figure = 2;
    let run =
        Run { forge: FORGE, kind: Kind::Manifest, internal: false, extra: Extra::found(Connection::NotConnected) };
    setup.runs_mut().insert(Token::new(1), run).expect("room for a run");
    assert!(tick(&mut setup, &facts).is_empty(), "the forge is busy");
    setup.runs_mut().remove(&Token::new(1));
    adopting_next(&mut setup, &facts, 1);
}

#[test]
fn an_unserved_forge_ends_its_adoption_stopped() {
    let (mut setup, mut facts, reconcile) = reconciled_start(Trigger::Start, None, 1);
    assert!(reconciled(&mut setup, &facts, reconcile, Outcome::Nothing).is_empty());
    facts.forges.get_mut(&FORGE).expect("the forge").served = false;
    let out = tick(&mut setup, &facts);
    let [Request::Setup { end: temper_engine_domain_boundary::SetupEnd::Stopped { forge: FORGE, reason }, .. }] =
        out.as_ref()
    else {
        panic!("not a stopped end: {out:?}")
    };
    assert_eq!(reason.as_ref(), b"setup host has no entry for this forge");
    assert!(setup.runs().is_empty() && !setup.local_adopting(FORGE));
}

#[test]
fn a_read_again_with_no_handover_goes_on_to_the_first_repository_or_the_adoptions() {
    for with_first in [true, false] {
        let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
        let start = setup.local_mut(FORGE).expect("the start");
        start.read_again = ReadAgain::AfterReconcile;
        start.repositories = 1;
        start.first = if with_first { Some(first()) } else { None };
        let run = reading(&tick(&mut setup, &facts));
        read_ended(&mut setup, &facts, run, Ok(None));
        let reconcile = reconciling(&tick(&mut setup, &facts));
        let again = reading(&reconciled(&mut setup, &facts, reconcile, Outcome::Nothing));
        read_ended(&mut setup, &facts, again, Ok(None));
        let out = tick(&mut setup, &facts);
        if with_first {
            let [Request::Run { plan: Plan::Create { .. }, .. }] = out.as_ref() else { panic!("no Create: {out:?}") };
        } else {
            assert!(out.is_empty() && setup.local_adopting(FORGE), "{out:?}");
        }
    }
}

#[test]
fn the_first_repository_can_be_set_or_taken_away() {
    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Valid, None));
    assert!(step(&mut setup, &facts, Event::LocalFirst { forge: FORGE, first: Some(first()) }).is_empty());
    assert!(start(&setup).first.is_some());
    assert!(step(&mut setup, &facts, Event::LocalFirst { forge: FORGE, first: None }).is_empty());
    assert!(start(&setup).first.is_none());
}

#[test]
fn an_adoption_the_root_asked_for_ends_for_the_root_not_for_the_start() {
    use temper_engine_domain_boundary::{SetupEnd, SetupOutcome};
    let (mut setup, facts) = started(Source::Managed, Trigger::Start, read_of(Admin::Valid, None));
    for stops in [false, true] {
        let run = Token::new(40);
        let asked =
            Run { forge: FORGE, kind: Kind::Adopt, internal: false, extra: Extra::found(Connection::NotConnected) };
        setup.runs_mut().insert(run, asked).expect("room for a run");
        let out = if stops {
            step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, Why::Refused(403)) })
        } else {
            step(&mut setup, &facts, Event::Done { run, outcome: Outcome::Nothing })
        };
        let [Request::Setup { run: ended, end }] = out.as_ref() else { panic!("not the root's end: {out:?}") };
        assert_eq!(*ended, run);
        match end {
            SetupEnd::Done { forge: FORGE, outcome: SetupOutcome::Done } if !stops => {}
            SetupEnd::Stopped { forge: FORGE, reason } if stops => {
                assert_eq!(reason.as_ref(), b"setup Repository admin: Refused(403)");
            }
            SetupEnd::Done { .. } | SetupEnd::Stopped { .. } => panic!("the wrong end: {end:?}"),
        }
        assert!(setup.runs().is_empty());
    }
}

/// The facts of a forge whose end is kept.
fn ended_facts() -> Facts {
    let mut ended = forge("temper-bot");
    ended.ended = true;
    ended.local = Some(read_of(Admin::Valid, None));
    facts_of(ended)
}

#[test]
fn an_ended_forge_restored_starts_nothing() {
    let (mut setup, _) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let ended = ended_facts();
    assert!(tick(&mut setup, &ended).is_empty(), "no read of its file");
    assert!(setup.runs().is_empty());
}

#[test]
fn a_forge_ended_while_its_file_is_read_takes_nothing_over() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    let ended = ended_facts();
    read_ended(&mut setup, &ended, run, Ok(Some(secret("admin-token"))));
    assert!(tick(&mut setup, &ended).is_empty(), "no takeover for an ended forge");
    assert!(setup.runs().is_empty());
}

#[test]
fn a_forge_ended_during_its_reconcile_keeps_no_origin_and_connects_nothing() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let out = step(&mut setup, &ended_facts(), Event::Done { run: reconcile, outcome: Outcome::Nothing });
    let [Request::Setup { .. }] = out.as_ref() else { panic!("nothing goes on but the stop: {out:?}") };
    assert!(setup.runs().is_empty());
}
