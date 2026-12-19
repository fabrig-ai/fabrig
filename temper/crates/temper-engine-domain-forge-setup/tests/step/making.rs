//! The root's repository-making rows, driven with events and hand-built facts.
use super::forgejo::{FORGE, bytes, facts as facts_of, forge, setup, step};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_setup::host::{File, Plan};
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::Token;
use temper_engine_domain_forge_setup::local::{Admin, FileStep, Local, LocalFact, ReadAgain, Source, Trigger};
use temper_engine_domain_forge_setup::making::{Fact, Row};
use temper_engine_domain_forge_setup::runs::{Extra, Kind, Run};
use temper_engine_domain_forge_setup::setup::{Event, Facts, Request, Setup};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_engine_domain_forge_vocabulary::{Connection, MakeFailure, MakeFrom, MakeStep, MakingFailed, MakingKey};

const ADDRESS: &str = "https://source.invalid/upstream/starter";

fn key(name: &str) -> MakingKey {
    MakingKey { forge: FORGE, org: bytes("work"), name: bytes(name) }
}

fn starter() -> Box<[File]> {
    Box::new([File { path: bytes(".forgejo/workflows/ci.yml"), content: bytes("runs-on: temper-host") }])
}

fn copy_row(name: &str) -> Row {
    Row { key: key(name), from: MakeFrom::Copy { address: bytes(ADDRESS) }, files: starter() }
}

fn empty_row(name: &str) -> Row {
    Row { key: key(name), from: MakeFrom::Empty, files: starter() }
}

/// The forge's facts with its next waiting row.
fn facts_with(next: Option<Row>) -> Facts {
    let mut served = forge("temper-bot");
    served.making = Some(Fact { due: None, next });
    facts_of(served)
}

fn tick(setup: &mut Setup, facts: &Facts) -> Box<[Request]> {
    step(setup, facts, Event::Tick)
}

/// The run a tick starts for the row, with its plan: the root hears the row started first.
fn started(out: &[Request], row: &MakingKey) -> (Token, Plan) {
    let [Request::Forge(first), Request::Run { run, plan }] = out else { panic!("not a started row: {out:?}") };
    let vocabulary::Event::MakingStarted { key } = first.as_ref() else { panic!("not Started: {first:?}") };
    assert_eq!(key, row);
    (*run, plan.clone())
}

fn stopped_with(out: &[Request]) -> (MakingKey, MakingFailed) {
    let [Request::Forge(event)] = out else { panic!("not one making event: {out:?}") };
    let vocabulary::Event::MakingStopped { key, failed } = event.as_ref() else { panic!("not Stopped: {event:?}") };
    (key.clone(), failed.clone())
}

fn failure(step: Stage, why: Why) -> Failure {
    Failure { forge: FORGE, step, subject: bytes("work/copied"), why }
}

fn copied(id: u64) -> Outcome {
    Outcome::Copied { id: NonZeroU64::new(id).expect("an id"), branch: bytes("trunk") }
}

fn making(setup: &Setup, run: Token) -> bool {
    match setup.runs().get(&run) {
        Some(active) => active.kind == Kind::Making,
        None => false,
    }
}

/// A run of the forge that writes, as a Reconcile does.
fn writing(setup: &mut Setup) -> Token {
    let run = setup.name();
    let active =
        Run { forge: FORGE, kind: Kind::Reconcile, internal: true, extra: Extra::found(Connection::NotConnected) };
    setup.runs_mut().insert(run, active).expect("room for a run");
    run
}

#[test]
fn a_copy_runs_on_a_connected_forge_and_ends_made_with_its_repository_and_default_branch() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    assert!(setup.making_ready(&facts));
    let (run, plan) = started(&tick(&mut setup, &facts), &key("copied"));
    assert_eq!(
        plan,
        Plan::Copy {
            forge: FORGE,
            org: bytes("work"),
            repository: bytes("copied"),
            from: bytes(ADDRESS),
            files: starter(),
        }
    );
    assert!(making(&setup, run));
    assert_eq!(setup.making_key(run), Some(&key("copied")));
    assert_eq!(setup.making_run(&key("copied")), Some(run));
    let out = step(&mut setup, &facts, Event::Done { run, outcome: copied(9) });
    let [Request::Forge(event)] = &*out else { panic!("not one event: {out:?}") };
    let vocabulary::Event::MakingMade { key: made, id, branch } = event.as_ref() else { panic!("not Made: {event:?}") };
    assert_eq!((made, *id, branch.as_ref()), (&key("copied"), 9, b"trunk".as_slice()));
    assert!(setup.runs().is_empty());
}

#[test]
fn an_empty_making_runs_create_with_the_starter() {
    let mut setup = setup();
    let facts = facts_with(Some(empty_row("fresh")));
    let (run, plan) = started(&tick(&mut setup, &facts), &key("fresh"));
    assert_eq!(plan, Plan::Create { forge: FORGE, org: bytes("work"), repository: bytes("fresh"), files: starter() });
    let created = Outcome::Created { id: NonZeroU64::new(3).expect("an id"), branch: bytes("main") };
    let out = step(&mut setup, &facts, Event::Done { run, outcome: created });
    let [Request::Forge(event)] = &*out else { panic!("not one event: {out:?}") };
    let vocabulary::Event::MakingMade { id, branch, .. } = event.as_ref() else { panic!("not Made: {event:?}") };
    assert_eq!((*id, branch.as_ref()), (3, b"main".as_slice()));
}

#[test]
fn a_row_waits_for_the_forges_writing_run() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let writer = writing(&mut setup);
    assert!(!setup.making_ready(&facts));
    assert!(tick(&mut setup, &facts).is_empty());
    assert_eq!(setup.runs().len(), 1);
    setup.runs_mut().remove(&writer);
    assert!(setup.making_ready(&facts));
    started(&tick(&mut setup, &facts), &key("copied"));
}

#[test]
fn a_row_waits_for_its_forge_to_connect() {
    let mut setup = setup();
    let mut served = forge("temper-bot");
    served.connected = false;
    served.making = Some(Fact { due: None, next: Some(copy_row("copied")) });
    let waiting = facts_of(served);
    assert!(!setup.making_ready(&waiting));
    assert!(tick(&mut setup, &waiting).is_empty());
    assert!(setup.runs().is_empty());
    let connected = facts_with(Some(copy_row("copied")));
    assert!(setup.making_ready(&connected));
    started(&tick(&mut setup, &connected), &key("copied"));
}

#[test]
fn one_row_runs_at_a_time() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (first, _) = started(&tick(&mut setup, &facts), &key("copied"));
    let next = facts_with(Some(empty_row("second")));
    assert!(!setup.making_ready(&next));
    assert!(tick(&mut setup, &next).is_empty());
    assert_eq!(setup.runs().len(), 1);
    assert!(setup.runs().contains_key(&first));
    // The next row goes once the first ends.
    step(&mut setup, &next, Event::Done { run: first, outcome: copied(9) });
    started(&tick(&mut setup, &next), &key("second"));
}

#[test]
fn an_excluded_forge_keeps_its_rows() {
    let mut setup = setup();
    let rows = Some(Fact { due: Some(key("made")), next: Some(copy_row("copied")) });
    let excluded: [fn(&mut temper_engine_domain_forge_setup::setup::Forge); 4] = [
        |fact| fact.served = false,
        |fact| fact.ended = true,
        |fact| fact.unreachable = true,
        |fact| fact.making = None,
    ];
    for exclude in excluded {
        let mut served = forge("temper-bot");
        served.making = rows.clone();
        exclude(&mut served);
        let facts = facts_of(served);
        assert!(!setup.making_ready(&facts));
        assert!(tick(&mut setup, &facts).is_empty());
        assert!(setup.runs().is_empty());
    }
    let mut closed = facts_with(Some(copy_row("copied")));
    closed.open = false;
    assert!(!setup.making_ready(&closed));
    assert!(tick(&mut setup, &closed).is_empty());
    let mut hinted = facts_with(Some(copy_row("copied")));
    hinted.advancing = false;
    assert!(tick(&mut setup, &hinted).is_empty(), "only the loop's own turn starts a row");
}

#[test]
fn the_table_full_starts_no_row() {
    let mut setup = setup();
    let mut facts = facts_with(Some(copy_row("copied")));
    facts.figure = 0;
    assert!(!setup.making_ready(&facts));
    assert!(tick(&mut setup, &facts).is_empty());
}

#[test]
fn a_row_is_copying_once_its_run_says_so() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
    let out = step(&mut setup, &facts, Event::Copying { run });
    let [Request::Forge(event)] = &*out else { panic!("not one event: {out:?}") };
    let vocabulary::Event::MakingCopying { key: copying } = event.as_ref() else { panic!("not Copying: {event:?}") };
    assert_eq!(*copying, key("copied"));
}

#[test]
fn said_words_are_kept_for_the_stop() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
    assert!(step(&mut setup, &facts, Event::Said { run, words: bytes("the source refused the clone") }).is_empty());
    let out = step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, Why::Refused(403)) });
    let (row, failed) = stopped_with(&out);
    assert_eq!(row, key("copied"));
    assert_eq!(failed.words.as_ref(), b"the source refused the clone");
    assert_eq!(failed.reason, MakeFailure::Refused { status: 403 });
    assert!(setup.runs().is_empty());
}

#[test]
fn a_stop_without_words_gives_the_general_ones() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
    let out = step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::File, Why::Unexpected) });
    let (_, failed) = stopped_with(&out);
    assert_eq!((failed.step, failed.reason), (MakeStep::File, MakeFailure::Other));
    assert_eq!(failed.words.as_ref(), b"setup File work/copied: Unexpected");
}

#[test]
fn a_copy_the_forge_refuses_ends_in_the_status_it_gave_and_adopts_nothing() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
    let out = step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, Why::Refused(422)) });
    let (row, failed) = stopped_with(&out);
    assert_eq!(row, key("copied"));
    assert_eq!((failed.step, failed.reason), (MakeStep::Repository, MakeFailure::Refused { status: 422 }));
    assert_eq!(failed.words.as_ref(), b"setup Repository work/copied: Refused(422)");
    assert!(setup.runs().is_empty(), "the stopped run is gone and nothing asks for an adoption");
}

#[test]
fn taken_empty_and_timed_out_stops_are_typed() {
    for (why, reason) in
        [(Why::Taken, MakeFailure::Taken), (Why::Empty, MakeFailure::Empty), (Why::TimedOut, MakeFailure::TimedOut)]
    {
        let mut setup = setup();
        let facts = facts_with(Some(copy_row("copied")));
        let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
        let out = step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, why) });
        let (_, failed) = stopped_with(&out);
        assert_eq!((failed.step, failed.reason), (MakeStep::Repository, reason));
    }
}

#[test]
fn a_taken_name_ends_the_row_in_words_naming_the_repository() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
    let out = step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, Why::Taken) });
    let (row, failed) = stopped_with(&out);
    assert_eq!(row, key("copied"));
    assert_eq!((failed.step, failed.reason), (MakeStep::Repository, MakeFailure::Taken));
    assert_eq!(failed.words.as_ref(), b"setup Repository work/copied: Taken");
    assert!(setup.runs().is_empty(), "the failed row holds no run and starts no adoption");
}

#[test]
fn a_busy_stop_waits_for_the_forge_without_failing_the_row() {
    let mut setup = setup();
    let facts = facts_with(Some(copy_row("copied")));
    let (run, plan) = started(&tick(&mut setup, &facts), &key("copied"));
    assert!(step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, Why::Busy) }).is_empty());
    assert!(setup.runs().contains_key(&run));
    assert!(setup.making_waiting(FORGE));
    assert!(setup.making_ready(&facts));
    // The same plan runs again on the same run, and the row is not started twice.
    let out = tick(&mut setup, &facts);
    let [Request::Run { run: again, plan: retried }] = &*out else { panic!("not a retry: {out:?}") };
    assert_eq!((*again, retried), (run, &plan));
    assert!(!setup.making_waiting(FORGE));
    // A waiting plan keeps while the forge is not connected.
    assert!(step(&mut setup, &facts, Event::Stop { run, failure: failure(Stage::Repository, Why::Busy) }).is_empty());
    let mut away = forge("temper-bot");
    away.connected = false;
    away.making = Some(Fact { due: None, next: None });
    assert!(tick(&mut setup, &facts_of(away)).is_empty());
    assert!(setup.making_waiting(FORGE));
}

#[test]
fn a_restart_runs_the_row_again() {
    let facts = facts_with(Some(copy_row("copied")));
    let mut before = setup();
    let (_, plan) = started(&tick(&mut before, &facts), &key("copied"));
    // The run is lost with the process, and the root restores the row waiting.
    let mut after = setup();
    let (run, again) = started(&tick(&mut after, &facts), &key("copied"));
    assert_eq!(plan, again);
    assert!(making(&after, run));
}

#[test]
fn a_made_row_asks_for_its_adoption_once_connected() {
    let mut setup = setup();
    let mut away = forge("temper-bot");
    away.connected = false;
    away.making = Some(Fact { due: Some(key("made")), next: None });
    let waiting = facts_of(away);
    assert!(!setup.making_ready(&waiting));
    assert!(tick(&mut setup, &waiting).is_empty());
    let mut served = forge("temper-bot");
    served.making = Some(Fact { due: Some(key("made")), next: None });
    let facts = facts_of(served);
    assert!(setup.making_ready(&facts));
    let out = tick(&mut setup, &facts);
    let [Request::Forge(event)] = &*out else { panic!("not one event: {out:?}") };
    let vocabulary::Event::MakingAdopt { key: adopted } = event.as_ref() else { panic!("not Adopt: {event:?}") };
    assert_eq!(*adopted, key("made"));
    assert!(setup.runs().is_empty(), "the adoption is the root's act");
}

#[test]
fn a_long_copy_holds_a_local_start_and_its_adoptions_until_it_ends() {
    let mut setup = setup();
    let local = Local {
        source: Source::Prepared,
        trigger: Trigger::Asked,
        pending: false,
        restored: true,
        read_again: ReadAgain::No,
        handover: None,
        file: FileStep::Idle,
        first: None,
        repositories: 2,
        adopting: Some(1),
    };
    let mut served = forge("temper-bot");
    served.local = Some(LocalFact { admin: Admin::Valid, origin: None, adopted: Box::new([]) });
    served.making = Some(Fact { due: None, next: Some(copy_row("copied")) });
    let facts = facts_of(served);
    assert!(step(&mut setup, &facts, Event::LocalKept { forge: FORGE, local }).is_empty());
    let (run, _) = started(&tick(&mut setup, &facts), &key("copied"));
    // The box restarts the forge beside the copy: the start waits, and so do the adoptions.
    let out = step(&mut setup, &facts, Event::LocalStarted { forge: FORGE });
    assert!(out.is_empty(), "the file is not read beside a copy: {out:?}");
    assert!(setup.local(FORGE).expect("the start").pending);
    assert!(setup.local_adopting(FORGE));
    assert!(!setup.local_due(FORGE));
    assert!(!setup.local_adoption_due(FORGE, facts.figure));
    assert!(tick(&mut setup, &facts).is_empty());
    assert_eq!(setup.runs().len(), 1);
    // The copy ends: the start goes on, reading its handover first.
    step(&mut setup, &facts, Event::Done { run, outcome: copied(9) });
    assert!(setup.local_due(FORGE));
    let out = tick(&mut setup, &facts);
    let [Request::ReadHandover { forge: FORGE, .. }, ..] = &*out else { panic!("the handover is read first: {out:?}") };
}
