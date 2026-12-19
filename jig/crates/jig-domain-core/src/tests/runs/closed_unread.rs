use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::tests::*;

fn unread_window(transient: u32, closed: bool) -> (Core, Limits) {
    let (mut core, limits) = core();
    make_task(&mut core, &limits, 1);
    let mut row = core.tasks.task(1).unwrap().clone();
    row.run_mut().unwrap().tries.transient = transient;
    let ledger = *core.tasks.funding(row.funder).unwrap();
    fixtures::restore(&mut core, &limits, Box::new([row]));
    send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task: 1 });
    let mut proof = RunProof::claimed(1, 1, 1, None, jig_domain_fleet::HostKind::Worker);
    proof.window = Some(CurrentWindow { attempt: 1, turn: 1, closed });
    core.runs.seed_proof(1, proof);
    core.begin_transcript(1, 1, Some((1, 1)));
    core.preparation.keep_context(1, core.tasks.run_context(1).unwrap());
    crate::routing::run::preparation::begin(&mut core, 1).expect("fixture attempt");
    core.runs.transcript_mut(1).unwrap().append_text(Some(b"partial text".as_slice().into()), 128);
    (core, limits)
}

fn answer_unread(core: &mut Core, limits: &Limits, work: &mut Queue<Work>) -> Queue<Output> {
    let load = fixture_window(core, 1, (1, 1));
    loads::loaded(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        work,
        load,
        engine_store::Answer::Failed(engine_store::Failure::Unread),
    )
}

fn assert_fresh(core: &Core, work: &mut Queue<Work>) {
    let Some(Work::StartBrief { task }) = work.pop() else { panic!("unread tail continues the brief") };
    assert_eq!(task, 1);
    assert!(work.is_empty(), "no preparation failure is counted");
    assert!(core.preparation.contexts().contains_key(&1));
    let transcript = core.runs.transcript(1).unwrap();
    assert!(transcript.window.is_none());
    assert!(transcript.last.is_none());
    assert!(transcript.texts.is_empty());
}

#[test]
fn an_unread_closed_tail_continues_the_brief_without_counting() {
    let (mut core, limits) = unread_window(0, true);
    let mut work = Queue::with_capacity(2);
    let _requests = answer_unread(&mut core, &limits, &mut work);
    assert_fresh(&core, &mut work);
    assert!(core.runs.transcript(1).unwrap().closed);
    assert_eq!(core.tasks.task(1).unwrap().tries(), tasks::Tries::NONE);
    assert_eq!(core.tasks.task(1).unwrap().run().unwrap().refusals, 0);
}

#[test]
fn an_unread_closed_tail_discards_a_loaded_prefix_and_ends_the_load() {
    use engine_store::{Answer, Failure, Rows};
    let (mut core, limits) = unread_window(0, true);
    let load = fixture_window(&mut core, 1, (1, 1));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut work = Queue::with_capacity(2);
    let turn = TurnRecord {
        task: 1,
        attempt: 1,
        turn: 1,
        spent: 0,
        read: None,
        opens_window: true,
        at: Wall::EPOCH,
        transcript: b"first turn".as_slice().into(),
    };
    let page =
        Answer::Rows(Rows::Turns { turns: Box::new([(turn, Some(b"first turn".as_slice().into()))]), more: true });
    assert!(loads::loaded(&mut core, &env, &mut work, load, page).is_empty());
    assert!(work.is_empty());
    assert!(loads::awaited(&core, load));
    assert_eq!(core.runs.transcript(1).unwrap().last, Some((1, 1)));

    let terminal = Answer::Failed(Failure::Unread);
    assert!(loads::loaded(&mut core, &env, &mut work, load, terminal).is_empty());
    assert_fresh(&core, &mut work);
    assert!(!loads::awaited(&core, load));
}

#[test]
fn an_unread_open_window_after_a_transient_try_counts_once_and_closes() {
    assert_open_unread_counts(1);
}

#[test]
fn an_unread_open_window_without_a_transient_retry_counts_once() {
    assert_open_unread_counts(0);
}

fn assert_open_unread_counts(before: u32) {
    let (mut core, limits) = unread_window(before, false);
    let mut work = Queue::with_capacity(2);
    let requests = answer_unread(&mut core, &limits, &mut work);
    let mut saved = false;
    for request in &requests {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof))))) = request {
            saved = proof.window.expect("unread window retained").closed;
        }
    }
    assert!(saved, "closure is saved in the failure decision");
    assert!(core.runs.proof(1).unwrap().window.unwrap().closed);
    let Some(Work::Tasks(event @ tasks::Event::PreparationCounted { task: 1, class: tasks::Class::Transient, .. })) =
        work.pop()
    else {
        panic!("an unread resume spends one transient try");
    };
    assert!(work.is_empty());
    assert!(!core.preparation.contexts().contains_key(&1));
    assert!(core.runs.transcript(1).is_none());
    send_task(&mut core, &limits, event);
    assert_eq!(core.tasks.task(1).unwrap().tries().transient, before.checked_add(1).expect("one counted failure"));
    assert_eq!(core.tasks.task(1).unwrap().run().unwrap().refusals, 0, "a failure, not an admission refusal");
    if before == 0 {
        let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = core.tasks.task(1).unwrap().phase else {
            panic!("the first counted failure backs off")
        };
    }
}

fn turn_record(task: u64, turn: u32) -> TurnRecord {
    TurnRecord {
        task,
        attempt: 1,
        turn,
        spent: 0,
        read: None,
        opens_window: true,
        at: Wall::EPOCH,
        transcript: b"first turn".as_slice().into(),
    }
}

#[test]
fn a_stale_unread_terminal_cannot_fail_a_later_preparation() {
    use engine_store::{Answer, Failure};
    let (mut core, limits) = unread_window(0, false);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let stale = fixture_window(&mut core, 1, (1, 1));
    let mut work = Queue::with_capacity(2);
    drop(loads::loaded(&mut core, &env, &mut work, stale, Answer::Failed(Failure::Unread)));
    let Some(Work::Tasks(tasks::Event::PreparationCounted { .. })) = work.pop() else {
        panic!("the load's own terminal counts the preparation")
    };
    assert!(work.is_empty());
    core.begin_transcript(1, 1, Some((1, 1)));
    let current = fixture_window(&mut core, 1, (1, 1));
    assert_ne!(stale, current, "a later load has its own generation");
    let tries = core.tasks.task(1).unwrap().tries();
    assert!(loads::loaded(&mut core, &env, &mut work, stale, Answer::Failed(Failure::Unread)).is_empty());
    assert!(work.is_empty(), "the stale terminal reaches no preparation");
    assert!(core.runs.transcript(1).is_some(), "the later preparation keeps its transcript");
    assert!(loads::awaited(&core, current), "the later load still waits for its own page");
    assert_eq!(core.tasks.task(1).unwrap().tries(), tries);
}

#[test]
fn incompatible_window_answers_fail_and_never_close_the_window() {
    use engine_store::{Answer, Failure, Rows};
    for answer in [
        Answer::Rows(Rows::Records { records: Box::new([]), more: true }),
        Answer::Rows(Rows::Read { rows: Box::new([]), next: None }),
        Answer::Rows(Rows::Turns { turns: Box::new([(turn_record(2, 1), None)]), more: false }),
        Answer::Rows(Rows::Turns { turns: Box::new([(turn_record(1, 2), None)]), more: false }),
        Answer::Cut { turn: turn_record(1, 1), bytes: 1, more: false },
        Answer::Failed(Failure::Busy),
        Answer::Failed(Failure::Gone),
        Answer::Failed(Failure::TooLinked { joins: 1 }),
        Answer::Failed(Failure::TurnProblem {
            task: 1,
            attempt: 1,
            turn: 1,
            owner: Box::new(fixtures::ended_report(1, tasks::Party::Person(1))),
            why: crate::reads::TurnFailure::Malformed,
        }),
        Answer::Failed(Failure::Failed),
    ] {
        let (mut core, limits) = unread_window(0, false);
        let load = fixture_window(&mut core, 1, (1, 1));
        let requests = watch_store_outputs(&mut core, &limits, engine_store::In::Loaded { load, result: answer });
        let mut failed = false;
        for request in requests {
            if let Output::Port(Request::Now(now)) = request
                && let Peer::Application(application::Out::BriefFailed { task: 1, failure }) = now
            {
                assert_eq!(failure.words.as_ref(), b"its window could not be loaded");
                failed = true;
            }
        }
        assert!(failed);
        assert_eq!(core.tasks.task(1).unwrap().tries().transient, 1);
        assert!(!core.runs.proof(1).unwrap().window.unwrap().closed);
        assert!(core.runs.transcript(1).is_none());
        assert!(!loads::awaited(&core, load));
        assert!(
            watch_store_outputs(
                &mut core,
                &limits,
                engine_store::In::Loaded { load, result: Answer::Failed(Failure::Unread) }
            )
            .is_empty(),
            "a failed window has exactly one terminal"
        );
    }
}
