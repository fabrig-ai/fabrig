//! Notes readers keep their preparations while waiting for the shared work lane.
use crate::engine::application;
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::test_access;
use crate::tests::*;
use jig_domain_contract as contract;
use jig_domain_link::{Form, Scheme};

const FIRST: u64 = 1;
const SECOND: u64 = 2;
const CHANNEL: Token = Token::new(7);
const TASKS: u32 = 2; // FIRST and SECOND are the fixture's only live tasks.
const DEFERRED: u32 = 1; // Only FIRST has its notes load refused.
// Each conversation reads its own goal, project and deployment indexes.
const SCOPES: u32 = 3;
// Two distinct conversation scopes and their shared project and deployment.
const ALL_SCOPES: u32 = TASKS + 2;

fn ready() -> (Core, Limits) {
    let (mut core, limits) = core();
    core.lifecycle.set_opened_for_test(true);
    make_task(&mut core, &limits, FIRST);
    make_task(&mut core, &limits, SECOND);
    runs::run_choice::host(&mut core, &limits, CHANNEL, &[b"scripted"]);
    watch_outputs(&mut core, &limits, CoreEvent::Account(accounts::Event::Want));
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        })),
    );
    (core, limits)
}

fn prepare(core: &mut Core, limits: &Limits, task: u64) -> Box<[Output]> {
    fire_activation(core, limits, task)
}

fn load(out: &[Output]) -> Option<Token> {
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(engine_store::Out::Load { load: owner, range: engine_store::Range::Notes(_) }) = held
        {
            return Some(*owner);
        }
    }
    None
}

fn planned(out: &[Output]) -> List<u64> {
    // At most the fixture's two live tasks can finish their brief here.
    let mut tasks = List::with_capacity(TASKS);
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Hosting(Assemble::Claimed(claimed)) = held
        {
            tasks.push(claimed.task).expect("two fixture tasks");
        }
    }
    tasks
}

#[test]
fn a_resumed_run_waits_for_its_decided_effects_outcome() {
    let (mut core, limits) = ready();
    let key = CallKey { task: FIRST, attempt: 1, completion: 2, position: 1 };
    assert!(core.reserve_connector_call(key));
    core.record_call(key, CallPart::Effect { connector: 1, entry: 9, deadline: Wall::EPOCH, outcome: None });
    let before = core.tasks.task(FIRST).unwrap().clone();
    let out = prepare(&mut core, &limits, FIRST);
    assert!(load(&out).is_none(), "no resumed preparation while recovery is pending");
    assert!(!core.preparation.contexts().contains_key(&FIRST));
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()), "waiting on recovery is not runnable work");
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(core.tasks.task(FIRST).unwrap().phase, before.phase);
    same_accounting(&before, core.tasks.task(FIRST).unwrap());
    core.calls.seed_decision(
        key,
        CallPart::Effect {
            connector: 1,
            entry: 9,
            deadline: Wall::EPOCH,
            outcome: Some(connector::OutboxOutcome::Made),
        },
    );
    assert!(core.due_ready(core.decision.now(), core.decision.wall()), "settlement releases the deferred activation");
    let out = prepare(&mut core, &limits, FIRST);
    assert!(load(&out).is_some(), "settled effect permits resumed preparation");
}

fn preparing() -> (Core, Limits, Token) {
    let (mut core, limits) = ready();
    let out = prepare(&mut core, &limits, FIRST);
    let owner = load(&out).expect("cold notes index load");
    (core, limits, owner)
}

fn failed(core: &mut Core, limits: &Limits, owner: Token) -> Box<[Output]> {
    watch_store_outputs(core, limits, point_answer(owner, None, true))
}

fn empty_page(core: &mut Core, limits: &Limits, owner: Token) -> Box<[Output]> {
    watch_store_outputs(core, limits, point_answer(owner, None, false))
}

fn same_accounting(before: &tasks::TaskRecord, after: &tasks::TaskRecord) {
    assert_eq!(after.run().unwrap().refusals, before.run().unwrap().refusals);
    assert_eq!(after.run().unwrap().retry_notice, before.run().unwrap().retry_notice);
    assert_eq!(after.tries(), before.tries());
    assert_eq!(after.attempt, before.attempt);
    assert_eq!(after.made, before.made);
    assert_eq!(after.numbers, before.numbers);
}

// Preparations can outnumber the two briefs gathering at once.
fn four_ready() -> (Core, Limits) {
    let mut limits = limits();
    limits.tasks.tasks = 4;
    limits.fleet.attempts = 4;
    limits.tasks.project_tasks = 4;
    limits.tasks.tree_tasks = 4;
    let mut core = core_with_limits(&limits);
    core.lifecycle.set_opened_for_test(true);
    for task in 1..=4 {
        make_task(&mut core, &limits, task);
    }
    runs::run_choice::host(&mut core, &limits, CHANNEL, &[b"scripted"]);
    watch_outputs(&mut core, &limits, CoreEvent::Account(accounts::Event::Want));
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        })),
    );
    (core, limits)
}

fn no_brief_failure(out: &[Output]) {
    for request in out {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Application(application::Out::BriefFailed { task, failure }) = now
        {
            panic!("task {task} failed: {failure:?}");
        }
    }
}

fn finish_index(core: &mut Core, limits: &Limits, task: u64, mut owner: Token, pages: u32) -> Box<[Output]> {
    let before = core.tasks.task(task).expect("preparing task").clone();
    let mut out: Box<[Output]> = Box::new([]);
    for _ in 0..pages {
        out = empty_page(core, limits, owner);
        no_brief_failure(&out);
        if let Some(next) = load(&out) {
            owner = next;
        }
    }
    assert_eq!(planned(&out).as_slice(), [task]);
    let after = core.tasks.task(task).expect("prepared task");
    let mut claimed_spend = None;
    for request in &out {
        if let Some(assignment) = super::briefs::agent_assignment(request) {
            assert_eq!(after.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt: assignment.attempt }));
            claimed_spend = Some(assignment.run.budget);
        }
    }
    let mut expected = before;
    expected.numbers.reserved = expected.numbers.reserved.checked_add(claimed_spend.expect("one claim")).unwrap();
    assert!(after.attempt > expected.attempt);
    expected.attempt = after.attempt;
    same_accounting(&expected, after);
    out
}

const THIRD: u64 = 3;
const PROJECT: u32 = 1;
const PLANNER: u16 = super::briefs::SERVING;
const GOALS: [u64; 3] = [FIRST, SECOND, THIRD];
const FIRST_RESULT: u64 = 12;
const SECOND_RESULT: u64 = 13;
const SECOND_INPUT: u64 = 14;
const THIRD_RESULT: u64 = 15;

fn cold_goals() -> (Core, Limits) {
    let bounds = brief::Limits { sections: 6, ..limits().brief };
    let (mut core, mut limits) = super::briefs::tree_core_with_sections(&[PLANNER], bounds);
    limits.load_slots = 1;
    core.lifecycle.set_opened_for_test(true);
    let funder = tasks::Funder::Period { project: PROJECT, period: 1 };
    let rows = GOALS.map(|task| new_row(&core, task, funder, Some(1)));
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new(rows));
    let rows = [(FIRST, FIRST_RESULT), (SECOND, SECOND_RESULT), (THIRD, THIRD_RESULT)].map(|(task, dependency)| {
        let mut row = core.tasks.task(task).unwrap().clone();
        row.dependencies = Box::new([dependency]);
        if task == SECOND {
            row.spec.inputs = Box::new([SECOND_INPUT]);
        }
        row
    });
    let ledger = *core.tasks.funding(funder).unwrap();
    fixtures::restore(&mut core, &limits, Box::new(rows));
    send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    runs::run_choice::host(&mut core, &limits, CHANNEL, &[b"scripted"]);
    runs::run_choice::account(&mut core, &limits, accounts::Event::Want);
    runs::run_choice::granted(&mut core, &limits, 1);
    (core, limits)
}

fn work_load(out: &[Output], expected: engine_store::Range) -> Token {
    no_brief_failure(out);
    let mut token = None;
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(engine_store::Out::Load { load, range }) = held
        {
            assert_eq!(*range, expected);
            assert!(token.replace(*load).is_none(), "one work slot");
        }
    }
    token.expect("the next waiting load takes the slot")
}

fn result_load(out: &[Output], task: u64) -> Token {
    work_load(out, engine_store::Range::Record(Key::Tasks(tasks::Key::Ended(task))))
}

fn scope_load(out: &[Output], scope: notes::Scope) -> Token {
    work_load(out, engine_store::Range::Notes(notes::Range::Lines { scope, after: None }))
}

fn result_loaded(core: &mut Core, limits: &Limits, load: Token, task: u64) -> Box<[Output]> {
    let row = fixtures::ended_report(task, tasks::Party::Person(1));
    watch_store_outputs(core, limits, ended_answer(load, Some(Box::new(row)), false))
}

fn prepare_workspace(core: &mut Core, limits: &Limits, out: &[Output], task: u64) {
    let mut attempt = None;
    for request in out {
        if let Output::Port(Request::Ask(
            contract::Connector(PLANNER),
            contract::Ask::Parts(contract::parts::Ask::Plan(context)),
        )) = request
        {
            assert_eq!(context.task, task);
            assert!(attempt.replace(context.attempt).is_none());
        }
    }
    let attempt = attempt.expect("the task reaches workspace planning");
    let part = Token::new(task);
    let out = watch_connector_outputs(
        core,
        limits,
        PLANNER,
        contract::Up::Parts(contract::parts::Up::Planned {
            task,
            sections: Box::new([]),
            workspace: contract::parts::Workspace::Items(contract::parts::Items {
                optional: Box::new([]),
                token: part,
                size: 0,
                guide_limit: 0,
                writes: Box::new([]),
                holds: Box::new([]),
                credentials: Box::new([]),
            }),
        }),
    );
    no_brief_failure(&out);
    let mut claim = None;
    for request in &out {
        if let Output::Port(Request::Ask(contract::Connector(PLANNER), contract::Ask::Parts(ask))) = request {
            assert!(claim.replace(ask).is_none(), "one workspace request");
        }
    }
    let row = core.tasks.task(task).unwrap();
    let Some(contract::parts::Ask::Claim {
        task: owner,
        attempt: named,
        part: token,
        requester,
        executor,
        optional,
        ..
    }) = claim
    else {
        panic!("workspace claim: {claim:?}")
    };
    assert_eq!((*owner, *named, *token), (task, attempt, part));
    assert_eq!((*requester, *executor), (row.requester, row.executor()));
    assert!(optional.is_empty());
}

#[test]
fn simultaneous_first_runs_take_turns_until_workspaces_are_ready() {
    let (mut core, limits) = cold_goals();
    let before = GOALS.map(|task| core.tasks.task(task).unwrap().clone());
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    for task in GOALS {
        crate::routing::children::remember_due(&mut core, task, false);
    }
    let out = watch_decision(fire(&mut core, &env, Timer::Activate));
    let first = result_load(&out, FIRST_RESULT);
    for _ in [SECOND, THIRD] {
        let out = watch_decision(fire(&mut core, &env, Timer::Activate));
        no_brief_failure(&out);
    }

    let out = result_loaded(&mut core, &limits, first, FIRST_RESULT);
    assert_eq!(
        core.tasks.task(FIRST).unwrap().phase,
        tasks::Phase::Active(tasks::Active::Preparing),
        "a queued result must not send the first goal back to Due at its cold notes index"
    );
    let second = result_load(&out, SECOND_RESULT);
    let out = result_loaded(&mut core, &limits, second, SECOND_RESULT);
    let third = result_load(&out, THIRD_RESULT);
    let out = result_loaded(&mut core, &limits, third, THIRD_RESULT);
    let goal = scope_load(&out, notes::Scope::Goal { project: PROJECT, goal: FIRST });
    let out = empty_page(&mut core, &limits, goal);
    let input = result_load(&out, SECOND_INPUT);
    let out = result_loaded(&mut core, &limits, input, SECOND_INPUT);
    let project = scope_load(&out, notes::Scope::Project { project: PROJECT });
    let out = empty_page(&mut core, &limits, project);
    let deployment = scope_load(&out, notes::Scope::Deployment);
    let mut out = empty_page(&mut core, &limits, deployment);
    for (task, next) in [(FIRST, SECOND), (SECOND, THIRD)] {
        prepare_workspace(&mut core, &limits, &out, task);
        let page = scope_load(&out, notes::Scope::Goal { project: PROJECT, goal: next });
        out = empty_page(&mut core, &limits, page);
    }
    prepare_workspace(&mut core, &limits, &out, THIRD);
    assert!(load(&out).is_none());
    assert!(core.preparation.due_tasks().is_empty());
    for row in before {
        same_accounting(&row, core.tasks.task(row.number).unwrap());
    }
}

#[test]
fn more_preparations_than_briefs_wait_and_resume_without_counting() {
    let (mut core, limits) = four_ready();
    let out = prepare(&mut core, &limits, FIRST);
    let mut owner = load(&out).expect("first cold index holds notes busy");
    for task in 2..=4 {
        let before = core.tasks.task(task).expect("live task").clone();
        let out = prepare(&mut core, &limits, task);
        assert!(load(&out).is_none());
        no_brief_failure(&out);
        assert_eq!(core.preparation.note_waits().get(&task), Some(&crate::runs::preparation::NoteBrief::Operation));
        let after = core.tasks.task(task).expect("waiting task");
        assert_eq!(after.phase, tasks::Phase::Active(tasks::Active::Preparing));
        same_accounting(&before, after);
    }
    assert_eq!(limits.brief.briefs, 2);
    assert_eq!(core.preparation.note_waits().capacity(), limits.tasks.tasks);
    for task in 1..=4 {
        // The first index loads shared project and deployment scopes too.
        let pages = if task == FIRST { SCOPES } else { 1 };
        let out = finish_index(&mut core, &limits, task, owner, pages);
        if task < 4 {
            owner = load(&out).expect("the next waiting index starts");
        } else {
            assert!(load(&out).is_none());
        }
    }
    assert!(core.preparation.note_waits().is_empty());
    assert!(core.preparation.due_tasks().is_empty());
}

#[test]
fn a_refused_load_defers_its_task_with_two_other_waiters() {
    let (mut core, limits) = four_ready();
    let out = prepare(&mut core, &limits, FIRST);
    let owner = load(&out).expect("first index in flight");
    let before = core.tasks.task(FIRST).expect("preparing task").clone();
    for task in 2..=3 {
        assert!(load(&prepare(&mut core, &limits, task)).is_none());
    }
    let out = failed(&mut core, &limits, owner);
    no_brief_failure(&out);
    let after = core.tasks.task(FIRST).expect("deferred task");
    assert_eq!(after.phase, tasks::Phase::Active(tasks::Active::Due));
    same_accounting(&before, after);
    assert_eq!(core.preparation.due_tasks().len(), DEFERRED);
    let owner = load(&out).expect("second task resumes after the refused load");
    let out = finish_index(&mut core, &limits, SECOND, owner, SCOPES);
    let owner = load(&out).expect("third task resumes next");
    let out = finish_index(&mut core, &limits, 3, owner, 1);
    assert!(load(&out).is_none());
    assert!(core.preparation.note_waits().is_empty());
}

fn fill_wait_table(core: &mut Core) {
    for task in 100..u64::from(core.preparation.note_waits().capacity()).checked_add(100).expect("fixture markers") {
        assert!(
            core.preparation.wait_for_notes(task, crate::runs::preparation::NoteBrief::Activation),
            "bounded marker"
        );
    }
    assert_eq!(core.preparation.note_waits().len(), core.preparation.note_waits().capacity());
}

fn capacity_pause(core: &mut Core, limits: &Limits, task: u64, before: &tasks::TaskRecord, out: &[Output]) {
    let mut failures = 0_u32;
    for request in out {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Application(application::Out::BriefFailed { task: failed, failure }) = now
        {
            assert_eq!(*failed, task);
            assert_eq!(failure.fate, jig_domain_brief::GatherFate::Capacity);
            assert_eq!(failure.section, b"notes");
            assert_eq!(failure.words.as_ref(), b"no room for the index");
            failures = failures.checked_add(1).expect("bounded outputs");
        }
    }
    assert_eq!(failures, 1, "one capacity failure reaches the root");
    assert!(load(out).is_none());
    let row = core.tasks.task(task).expect("paused task");
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = row.phase else {
        panic!("capacity pauses the task: {:?}", row.phase);
    };
    assert!(until > Wall::EPOCH);
    assert_eq!(row.tries(), before.tries());
    assert_eq!(row.attempt, before.attempt);
    assert_eq!(row.numbers, before.numbers);
    assert_eq!(row.made, before.made);
    assert_eq!(row.run().unwrap().reasons, before.run().unwrap().reasons);
    assert_eq!(row.inbox, before.inbox);
    assert_eq!(
        row.run().unwrap().refusals,
        before.run().unwrap().refusals.checked_add(1).expect("one capacity refusal")
    );
    assert_eq!(
        row.run().unwrap().retry_notice,
        Some(tasks::RetryNotice::Refused {
            count: row.run().unwrap().refusals,
            reason: Some(b"notes: no room for the index".as_slice().into()),
        }),
    );
    assert!(!core.preparation.contexts().contains_key(&task));
    assert!(core.runs.transcript(task).is_none());
    assert!(!core.preparation.note_waits().contains_key(&task));
    let now = core.tasks.next_deadline().expect("backoff alarm");
    assert!(now > Time::ZERO);
    drop(fire(core, &Env { now, wall: until, limits: *limits }, Timer::Tasks));
    assert!(core.preparation.due_tasks().contains_key(&task), "backoff makes the paused task due again");
    let row = core.tasks.task(task).expect("due again");
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), before.tries());
    assert_eq!(row.attempt, before.attempt);
}

#[test]
fn a_full_notes_wait_table_pauses_a_starting_brief() {
    let (mut core, limits, _) = preparing();
    fill_wait_table(&mut core);
    let before = core.tasks.task(SECOND).expect("live task").clone();
    let out = prepare(&mut core, &limits, SECOND);
    capacity_pause(&mut core, &limits, SECOND, &before, &out);
}

#[test]
fn a_full_notes_wait_table_pauses_a_deferred_brief() {
    let (mut core, limits, owner) = preparing();
    fill_wait_table(&mut core);
    let before = core.tasks.task(FIRST).expect("preparing task").clone();
    let out = failed(&mut core, &limits, owner);
    capacity_pause(&mut core, &limits, FIRST, &before, &out);
}

#[test]
fn a_stale_notes_waiter_does_not_strand_the_next_preparation() {
    let (mut core, limits) = four_ready();
    let out = prepare(&mut core, &limits, FIRST);
    let mut owner = load(&out).expect("first index in flight");
    for task in 2..=3 {
        assert!(load(&prepare(&mut core, &limits, task)).is_none());
    }
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Tasks(tasks::Event::HoldTask { task: SECOND, why: tasks::Hold::Stopped }),
    );
    let held = core.tasks.task(SECOND).expect("held waiter").clone();
    assert!(!core.preparation.contexts().contains_key(&SECOND));
    for _ in 0..SCOPES {
        let out = empty_page(&mut core, &limits, owner);
        no_brief_failure(&out);
        owner = load(&out).expect("third index starts even though the second preparation is gone");
    }
    assert_eq!(core.tasks.task(SECOND).expect("still held").phase, held.phase);
    same_accounting(&held, core.tasks.task(SECOND).expect("still held"));
    let out = finish_index(&mut core, &limits, 3, owner, 1);
    assert!(load(&out).is_none());
    assert!(core.preparation.note_waits().is_empty());
}

#[test]
fn refused_notes_room_returns_due_without_a_replacement_load() {
    let (mut core, limits, owner) = preparing();
    let before = core.tasks.task(FIRST).expect("preparing task").clone();
    let runs = core.counters.deployment().runs;
    let out = failed(&mut core, &limits, owner);
    assert!(load(&out).is_none());
    let row = core.tasks.task(FIRST).expect("deferred task");
    assert_eq!(before.phase, tasks::Phase::Active(tasks::Active::Preparing));
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    same_accounting(&before, row);
    assert_eq!(core.counters.deployment().runs, runs);
    assert!(core.preparation.contexts().is_empty());
    assert_eq!(core.flights.result_read_flights(), 0);
    assert!(core.runs.results_empty());
    assert!(core.runs.transcripts_empty());
    assert_eq!(core.flights.note_flights(), 0);
    assert!(core.preparation.note_waits().is_empty(), "the one-shot activation marker was consumed");
    assert_eq!(core.preparation.due_tasks().len(), DEFERRED);
}

#[test]
fn a_later_due_activation_prepares_the_refused_brief_again() {
    let (mut core, limits, owner) = preparing();
    let before = core.tasks.task(FIRST).expect("preparing task").clone();
    failed(&mut core, &limits, owner);
    assert_eq!(core.due(core.decision.now(), core.decision.wall()), Some(Timer::Activate));
    let out = prepare(&mut core, &limits, FIRST);
    let mut owner = load(&out).expect("later preparation issues a fresh load");
    let row = core.tasks.task(FIRST).expect("preparing again");
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Preparing));
    same_accounting(&before, row);
    let mut out = out;
    for _ in 0..SCOPES {
        out = empty_page(&mut core, &limits, owner);
        if let Some(next) = load(&out) {
            owner = next;
        }
    }
    assert!(planned(&out).as_slice().contains(&FIRST));
}

#[test]
fn a_busy_notes_operation_still_releases_its_waiting_brief() {
    let (mut core, limits, mut owner) = preparing();
    let out = prepare(&mut core, &limits, SECOND);
    assert!(load(&out).is_none());
    assert_eq!(core.preparation.note_waits().get(&SECOND), Some(&crate::runs::preparation::NoteBrief::Operation));
    let mut finished = List::with_capacity(TASKS);
    for _ in 0..ALL_SCOPES {
        let out = empty_page(&mut core, &limits, owner);
        for task in &planned(&out) {
            finished.push(*task).expect("fixture task count");
        }
        if let Some(next) = load(&out) {
            owner = next;
        }
    }
    assert_eq!(finished.as_slice(), [FIRST, SECOND]);
    assert!(core.preparation.note_waits().is_empty());
    assert!(core.preparation.due_tasks().is_empty());
}

#[test]
fn a_step_leaves_an_agent_due_until_the_activation_timer_fires() {
    use crate::engine::{self, Admit, Engine, Peer, Request};
    let (core, limits, _) = preparing();
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Retention, &mut out);
    out.clear();
    step_core_for_test(&mut engine, &env, CoreEvent::Tasks(tasks::Event::PreparationWaiting { task: FIRST }), &mut out);
    for request in &out {
        if let Request::Held(Peer::Store(load)) = request {
            panic!("made due without starting a load: {load:?}");
        }
    }
    assert_eq!(test_access::core(&engine).tasks.task(FIRST).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
    assert!(
        test_access::core(&engine).preparation.contexts().is_empty(),
        "the waiting decision does not prepare again"
    );
    drop(finish_decision(&mut engine.core, &env));
    let _header = engine.core.decision_header(false);
    settle_fleet(&mut engine.core.fleet, &env.with(env.limits.fleet));
    assert!(idle(&engine), "a due activation is reported by the timer query");
    assert_eq!(due(&engine, env.now, env.wall, Admit::All), Some(Timer::Activate));
    assert_eq!(next_deadline(&engine, env.now, env.wall, Admit::All), Some(env.now));
    assert_ne!(due(&engine, env.now, env.wall, Admit::Finishing), Some(Timer::Activate));
    assert_ne!(next_deadline(&engine, env.now, env.wall, Admit::Finishing), Some(env.now));

    fresh(&mut engine.core.counters, Family::Message).expect("a message dirties the header");
    assert_eq!(due(&engine, env.now, env.wall, Admit::Finishing), Some(Timer::Advance));
    assert_eq!(due(&engine, env.now, env.wall, Admit::All), Some(Timer::Activate), "activation precedes advance");

    out.clear();
    engine::fire(&mut engine, &env, Timer::Activate, &mut out);
    assert_eq!(
        test_access::core(&engine).tasks.task(FIRST).unwrap().phase,
        tasks::Phase::Active(tasks::Active::Preparing)
    );
    assert_eq!(test_access::core(&engine).preparation.contexts().len(), 1);
    assert_ne!(due(&engine, env.now, env.wall, Admit::All), Some(Timer::Activate));
}

#[test]
fn a_tasks_end_clears_its_unused_activation_marker() {
    let (mut core, limits) = ready();
    assert!(core.preparation.wait_for_notes(FIRST, crate::runs::preparation::NoteBrief::Activation), "bounded marker");
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(FIRST)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task: FIRST, reason: b"done".as_slice().into(), grace: None, message: None },
        }),
    );
    watch_outputs(&mut core, &limits, CoreEvent::Tasks(tasks::Event::EffectsSettled { task: FIRST }));
    watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Effects(contract::effects::Up::Released { task: FIRST }),
    );
    assert!(core.tasks.task(FIRST).is_none());
    assert!(core.preparation.note_waits().is_empty());
}

#[test]
fn preparation_without_a_transcript_reaches_the_brief_inside_the_core() {
    let (mut core, limits) = ready();
    let out = prepare(&mut core, &limits, FIRST);
    assert_eq!(core.tasks.task(FIRST).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
    assert!(load(&out).is_some(), "preparation reached the notes stage of the brief");
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(engine_store::Out::Load { range: engine_store::Range::Window { .. }, .. }) = held
        {
            panic!("a preparation without a transcript needs no load handoff");
        }
    }
}

#[test]
fn a_transcript_continuation_keeps_its_slot_while_every_other_slot_is_taken() {
    use crate::engine::{self, Engine, Event, Peer, Request};
    let (mut core, limits) = ready();
    previous_window(&mut core, &limits, 0, false);
    crate::routing::children::remember_due(&mut core, FIRST, false);
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Activate, &mut out);
    let mut load_token = None;
    while let Some(request) = out.pop() {
        match request {
            Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
            Request::Write(_) => {}
            Request::Held(Peer::Store(engine_store::Out::Load {
                load,
                range: engine_store::Range::Window { task: FIRST, from: (1, 1) },
            })) => {
                assert!(load_token.replace(load).is_none(), "one held request for the entire window");
            }
            other @ (Request::Held(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Now(_)) => {
                panic!("unexpected preparation output: {other:?}")
            }
        }
    }
    let token = load_token.expect("the engine loads the window on the held port");
    for n in 1..limits.load_slots {
        fixture_window(&mut engine.core, u64::from(n) + 100, (1, 1));
    }
    assert!(!test_access::core(&engine).loads.room(&limits));
    assert_eq!(test_access::core(&engine).flights.note_flights(), 0);
    engine::step(
        &mut engine,
        &env,
        Event::Store(engine_store::In::Loaded {
            load: token,
            result: engine_store::Answer::Rows(engine_store::Rows::Turns {
                turns: Box::new([turn(1), turn(2)]),
                more: true,
            }),
        }),
        &mut out,
    );
    assert!(out.is_empty(), "the store, not the engine, issues the continuation");
    assert!(!test_access::core(&engine).loads.room(&limits), "the nonterminal page keeps its slot");
    assert_eq!(test_access::core(&engine).flights.note_flights(), 0);
    engine::step(
        &mut engine,
        &env,
        Event::Store(engine_store::In::Loaded {
            load: token,
            result: engine_store::Answer::Rows(engine_store::Rows::Turns { turns: Box::new([turn(3)]), more: false }),
        }),
        &mut out,
    );
    assert!(!loads::awaited(test_access::core(&engine), token), "the final page retires the window's token");
    let mut notes_page = None;
    for request in &out {
        if let Request::Held(Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Notes(_) })) =
            request
        {
            assert!(notes_page.replace(*load).is_none());
        }
    }
    let notes_page = notes_page.expect("notes take the freed slot in the same decision");
    assert_ne!(notes_page, token);
    assert!(!test_access::core(&engine).loads.room(&limits), "notes now hold the last slot");
    assert!(test_access::core(&engine).flights.note_flights() > 0, "all three turns reached the brief");
    let window = test_access::core(&engine).runs.transcript(FIRST).unwrap();
    assert!(window.loaded);
    assert_eq!(window.turns.len(), 3);
    let rendered = read_brief_part(
        test_access::core(&engine),
        BriefTextLimits { parts: 1, read_bytes: 256, brief_bytes: 256 },
        FIRST,
        BriefPart::TranscriptTail,
    )
    .unwrap();
    assert_eq!(rendered.as_ref(), b"assistant: conversation before restart\nassistant: conversation before restart\nassistant: conversation before restart\n");
    let mut next = Some(notes_page);
    for _ in 0..SCOPES {
        let out = empty_page(&mut engine.core, &limits, next.expect("next cold notes scope"));
        next = load(&out);
    }
    assert!(next.is_none());
    assert!(test_access::core(&engine).loads.room(&limits), "the last notes page returns the slot");
}

fn turn(number: u32) -> TranscriptRow {
    (
        TurnRecord {
            task: FIRST,
            attempt: 1,
            turn: number,
            spent: 0,
            read: None,
            opens_window: number == 1,
            at: Wall::EPOCH,
            transcript: Box::from([0xff, 0x80].as_slice()),
        },
        Some(b"assistant: conversation before restart\n".as_slice().into()),
    )
}

fn previous_window(core: &mut Core, limits: &Limits, transient: u32, closed: bool) {
    core.counters.deployment.runs = core.counters.deployment.runs.max(1);
    let mut proof = RunProof::claimed(FIRST, 1, 1, None, fleet::HostKind::Worker);
    proof.window = Some(CurrentWindow { attempt: 1, turn: 1, closed });
    core.runs.seed_proof(FIRST, proof);
    let mut row = core.tasks.task(FIRST).unwrap().clone();
    row.attempt = 1;
    row.run_mut().unwrap().tries.transient = transient;
    let ledger = *core.tasks.funding(row.funder).unwrap();
    fixtures::restore(core, limits, Box::new([row]));
    send_task(core, limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(core, limits, tasks::Event::Check);
    send_task(core, limits, tasks::Event::Restored);
}

fn preparation_loads(out: &[Output]) -> List<(u64, (u64, u32))> {
    let mut loads = List::with_capacity(TASKS);
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(engine_store::Out::Load { range: engine_store::Range::Window { task, from }, .. }) = held
        {
            loads.push((*task, *from)).expect("fixture task count bounds loads");
        }
    }
    loads
}

#[test]
fn a_full_store_work_lane_keeps_a_windowed_agent_due() {
    for (transient, closed) in [(0, false), (1, true), (1, false)] {
        let (mut core, limits) = ready();
        previous_window(&mut core, &limits, transient, closed);
        drop(fire(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, Timer::Retention));
        let other_load = fixture_window(&mut core, 100, (1, 1));
        for n in 1..limits.load_slots {
            fixture_window(&mut core, u64::from(n) + 100, (1, 1));
        }
        assert!(!core.loads.room(&limits));
        let out = prepare(&mut core, &limits, FIRST);
        assert_eq!(core.tasks.task(FIRST).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
        assert_eq!(core.preparation.due_tasks().len(), 1);
        assert!(core.preparation.due_tasks().contains_key(&FIRST));
        assert!(!core.preparation.contexts().contains_key(&FIRST));
        assert!(core.runs.transcript(FIRST).is_none());
        assert!(preparation_loads(&out).is_empty());
        assert_eq!(core.tasks.task(FIRST).unwrap().tries().transient, transient);
        let now = Time::ZERO;
        let wall = Wall::EPOCH;
        assert_ne!(core.due(now, wall), Some(Timer::Activate));
        let finishing = core.next_finishing_deadline(now, wall);
        assert_ne!(finishing, Some(now), "no unrelated timer is due now");
        assert_eq!(core.next_deadline(now, wall), finishing, "a blocked window adds no runnable timer");
        drop(watch_store_outputs(
            &mut core,
            &limits,
            engine_store::In::Loaded {
                load: other_load,
                result: engine_store::Answer::Failed(engine_store::Failure::Gone),
            },
        ));
        assert_eq!(core.due(now, wall), Some(Timer::Activate));
        assert_eq!(core.next_deadline(now, wall), Some(now));
        let out = prepare(&mut core, &limits, FIRST);
        assert_eq!(preparation_loads(&out).as_slice(), [(FIRST, (1, 1))]);
        assert_eq!(core.tasks.task(FIRST).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
    }
}

fn warm_first_notes(core: &mut Core, limits: &Limits) {
    let task = core.tasks.task(FIRST).expect("fixture task");
    let mut scopes = List::with_capacity(SCOPES);
    scopes
        .push(notes::Scope::Goal { project: task.project, goal: core.note_goal(task).expect("fixture goal") })
        .unwrap();
    scopes.push(notes::Scope::Project { project: task.project }).unwrap();
    scopes.push(notes::Scope::Deployment).unwrap();
    let mut out = watch_outputs(
        core,
        limits,
        CoreEvent::Notes(notes::Event::Index { owner: Token::new(700), scopes, most: limits.notes.lines }),
    );
    for _ in 0..SCOPES {
        let page = load(&out).expect("one cold scope");
        out = empty_page(core, limits, page);
    }
    assert!(load(&out).is_none());
}

#[test]
fn a_full_store_work_lane_does_not_delay_an_agent_without_a_window() {
    fn retry() -> (Core, Limits) {
        let (mut core, limits) = ready();
        previous_window(&mut core, &limits, 1, false);
        core.runs.proof_mut(FIRST).unwrap().window = None;
        (core, limits)
    }
    for setup in [ready, retry] {
        let (mut core, limits) = setup();
        warm_first_notes(&mut core, &limits);
        for n in 0..limits.load_slots {
            fixture_window(&mut core, u64::from(n) + 100, (1, 1));
        }
        assert!(!core.loads.room(&limits));
        let out = prepare(&mut core, &limits, FIRST);
        assert!(preparation_loads(&out).is_empty());
        let tasks::Phase::Active(tasks::Active::Claimed { .. }) = core.tasks.task(FIRST).unwrap().phase else {
            panic!("a warm window claims without a load slot");
        };
        assert!(core.preparation.due_tasks().is_empty());
        assert!(!core.preparation.contexts().contains_key(&FIRST));
        for request in &out {
            if let Some(Assignment { task: FIRST, transcript, .. }) = super::briefs::agent_assignment(request) {
                assert!(transcript.is_empty(), "a run without a saved window carries no transcript");
            }
        }
        assert!(load(&out).is_none(), "warm notes need no room either");
        assert_eq!(planned(&out).as_slice(), [FIRST]);
    }
}

fn behind_window() -> (Core, Limits, Token, tasks::TaskRecord, Box<[Output]>) {
    const WINDOW_TASK: u64 = 100;
    let (mut core, mut limits) = ready();
    limits.load_slots = 1;
    let window = fixture_window(&mut core, WINDOW_TASK, (1, 1));
    let before = core.tasks.task(FIRST).expect("due task").clone();
    let out = prepare(&mut core, &limits, FIRST);
    (core, limits, window, before, out)
}

#[test]
fn cold_notes_wait_for_a_window_to_release_its_slot() {
    let (mut core, limits, window, before, out) = behind_window();
    assert!(load(&out).is_none());
    no_brief_failure(&out);
    let after = core.tasks.task(FIRST).expect("preparing task");
    assert_eq!(after.phase, tasks::Phase::Active(tasks::Active::Preparing));
    same_accounting(&before, after);
    assert!(core.preparation.contexts().contains_key(&FIRST));
    assert_eq!(core.flights.note_flights(), 1);
    assert_ne!(
        core.due(core.decision.now(), core.decision.wall()),
        Some(Timer::Activate),
        "no reactivation to poll load room"
    );
    let out = failed(&mut core, &limits, window);
    assert!(load(&out).is_some(), "the queued page takes the freed slot without a new activation");
}

#[test]
fn stopping_releases_a_notes_reader_waiting_for_room() {
    let (mut core, limits, window, _, _) = behind_window();
    watch_outputs(&mut core, &limits, CoreEvent::Application(application::In::Stopping));
    let out = failed(&mut core, &limits, window);
    assert!(load(&out).is_none(), "stopping does not issue the queued page");
    assert!(!core.notes.busy(), "the child received a terminal for its unsent page");
    assert_eq!(core.flights.note_flights(), 0);
}
