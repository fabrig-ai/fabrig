//! The start of an owned, managed or fake Forgejo, driven with events and hand-built facts.
use super::forgejo::{FORGE, bytes, facts as facts_of, forge, kept, setup, step};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_connection::settings::Kind as ForgeKind;
use skein_forge_setup::host::Plan;
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::{Secret, Token};
use temper_engine_domain_forge_setup::local::{
    Admin, FileStep, Local, LocalFact, ReadAgain, Source, Stop, Trigger, Unread,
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
    }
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
            Request::AfterReconcile { .. } => "after",
            Request::Note(_) => "note",
            Request::Forge(event) => match event.as_ref() {
                vocabulary::Event::Connection { .. } => "state",
                vocabulary::Event::PersonOf { .. } => "person",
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

/// The one request an out holds is the hand back to the routing.
fn handed_back(out: &[Request]) {
    let [Request::AfterReconcile { forge: FORGE }] = out else { panic!("not the hand back: {out:?}") };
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
fn a_prepared_start_reads_takes_over_removes_reconciles_keeps_the_origin_then_hands_back() {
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
    handed_back(&out);
    assert!(setup.runs().is_empty(), "the routing goes on without a run");
    assert!(tick(&mut setup, &facts).is_empty(), "nothing is left due");
}

#[test]
fn a_prepared_start_with_no_file_goes_straight_to_the_reconcile() {
    let (mut setup, facts) = started(Source::Prepared, Trigger::Start, read_of(Admin::Valid, None));
    let run = reading(&tick(&mut setup, &facts));
    read_ended(&mut setup, &facts, run, Ok(None));
    let reconcile = reconciling(&tick(&mut setup, &facts));
    let out = reconciled(&mut setup, &facts, reconcile, Outcome::Nothing);
    handed_back(&out);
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
    let words = "the handover is unreadable: forge 3's admin_token: TooLarge";
    for (trigger, state) in [(Trigger::Asked, failed(words)), (Trigger::Start, Connection::NotConnected)] {
        let (mut setup, facts) = started(Source::Prepared, trigger, read_of(Admin::Valid, None));
        let run = reading(&tick(&mut setup, &facts));
        read_ended(&mut setup, &facts, run, Err(Unread::TooLarge));
        let out = tick(&mut setup, &facts);
        assert_eq!(shape(&out).as_ref(), ["note", "state"]);
        assert_eq!(stop_of(&out), &Stop::Unreadable { why: Unread::TooLarge });
        assert_eq!(states(&out).as_ref(), [state], "{trigger:?}");
        assert!(start(&setup).handover.is_none() && start(&setup).file.idle());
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
    handed_back(&out);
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
