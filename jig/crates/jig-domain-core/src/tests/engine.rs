//! Pass-through decisions and timer admission.

mod application_port;
mod charter_notes;
mod connectors;
mod controls;
mod entrance;
mod hosts;
mod parties;
mod start;
use crate::engine::Peer;
use crate::engine::application;
use crate::engine::host::Assemble;
use crate::reads::{Answer, ApplicationFacts, Read, Reader};
use crate::test_access;
use crate::{
    Config, Core, CoreEvent, Limits, Output, Timer,
    engine::{self, Admit, Engine, Event, Request},
    tests::{config, fixtures, limits},
};
use core::hash::{BuildHasher, BuildHasherDefault};
use jig_domain_contract::StartProblem;
use jig_domain_link::Problem;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Time, Token, Wall};
use std::hash::DefaultHasher;

const SEED: u64 = 41;
const WATCHER: Token = Token::new(900);

fn twins(config: &Config, limits: &Limits) -> (Core, Engine) {
    let declarations = super::empty_declarations(config);
    let core = Core::new(config.clone(), &declarations, limits).expect("fixture core configuration");
    let engine = Engine::new(config.clone(), &declarations, limits).expect("fixture engine configuration");
    (core, engine)
}

fn environment() -> Env<Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() }
}

fn fresh_engine(limits: &Limits) -> Engine {
    engine_with_settings_notices(limits, false, false)
}

fn engine_with_settings_notices(limits: &Limits, judges_entrances: bool, settings_revisions: bool) -> Engine {
    let config = config(SEED);
    let mut declarations = super::empty_declarations(&config);
    declarations[0].judges_entrances = judges_entrances;
    declarations[0].settings_revisions = settings_revisions;
    Engine::new(config, &declarations, limits).expect("fixture engine configuration")
}

fn started_twins() -> (Core, Engine, Env<Limits>) {
    let env = environment();
    let (mut core, mut engine) = twins(&config(SEED), &env.limits);
    fixtures::open_core(&mut core, &env);
    fixtures::open_core(&mut engine.core, &env);
    (core, engine, env)
}

fn sign_in() -> engine::party::In {
    const REPLY: Token = Token::new(60);
    engine::party::In::SignIn { until: None, held: None, reply_to: ReplyTo::new(REPLY), identity: fixtures::newcomer() }
}

fn unwatch() -> engine::party::In {
    engine::party::In::Unwatch { watcher: WATCHER }
}

fn same_decision(core: &Core, engine: &Engine, requests: &Queue<Output>, out: &Queue<Request>) {
    use engine::Peer;
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(requests.len(), out.len(), "decision length: {out:?}");
    for (request, output) in requests.iter().zip(out) {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(load) = held
        {
            let Request::Held(Peer::Store(wrapped)) = output else { panic!("one held store load: {output:?}") };
            assert_eq!(hash.hash_one(load), hash.hash_one(wrapped), "{wrapped:?} differs from {load:?}");
        } else if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(value) = held
        {
            let Request::Held(Peer::Party(wrapped)) = output else { panic!("held party output: {output:?}") };
            assert_eq!(hash.hash_one(value), hash.hash_one(wrapped), "{wrapped:?} differs from {value:?}");
        } else if let Output::Port(Request::Write(write)) = request {
            let Request::Write(wrapped) = output else { panic!("one store write: {output:?}") };
            assert_eq!(hash.hash_one(write), hash.hash_one(wrapped), "{wrapped:?} differs from {write:?}");
        } else {
            panic!("unexpected request in this fixture: {request:?}");
        }
    }
    assert_eq!(hash.hash_one(core), hash.hash_one(test_access::core(engine)), "core state after the decision");
}

#[test]
fn port_outputs_match_core_decisions_in_order() {
    let (mut core, mut engine, env) = started_twins();
    // Sign-in produces writes and a held reply in the same decision.
    for (event, input) in [(sign_in(), sign_in()), (unwatch(), unwatch())] {
        let requests = crate::routing::step(&mut core, &env, CoreEvent::Party(event));
        let mut out = Queue::uncapped();
        engine::step(&mut engine, &env, Event::Party(input), &mut out);
        same_decision(&core, &engine, &requests, &out);
    }
}

#[test]
fn step_keeps_the_existing_output_at_the_front() {
    const PROJECT: u32 = 1;
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let mut out = Queue::uncapped();
    out.push(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: PROJECT,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    engine::step(&mut engine, &env, Event::Party(unwatch()), &mut out);
    let Some(Request::Held(Peer::Application(application::Out::ProjectMade { project, .. }))) = out.pop() else {
        panic!("existing output first")
    };
    assert_eq!(project, PROJECT);
}

#[test]
fn append_converts_a_load_at_its_place_in_the_batch() {
    use engine::{Peer, store};

    let mut requests = Queue::uncapped();
    requests.push(Output::Port(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 1,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    }))));
    requests.push(Output::Port(Request::Held(Peer::Store(store::Out::Load {
        load: Token::new(17),
        range: store::Range::Window { task: 2, from: (3, 4) },
    }))));
    requests.push(Output::Port(Request::Held(Peer::Application(application::Out::Drained))));

    let mut out = Queue::uncapped();
    out.push(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 9,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    engine::hosts::emit(&mut engine.core, &env, requests, &mut out);
    let Some(Request::Held(Peer::Application(application::Out::ProjectMade { project: 9, .. }))) = out.pop() else {
        panic!("existing output first")
    };
    let Some(Request::Held(Peer::Application(application::Out::ProjectMade { project: 1, .. }))) = out.pop() else {
        panic!("held notification next")
    };
    let Some(Request::Held(Peer::Store(load))) = out.pop() else { panic!("load crosses the store port at its place") };
    assert_eq!(load, store::Out::Load { load: Token::new(17), range: store::Range::Window { task: 2, from: (3, 4) } });
    let Some(Request::Held(Peer::Application(application::Out::Drained))) = out.pop() else {
        panic!("the next request stays held")
    };
    assert!(out.is_empty());
}

#[test]
fn account_port_grants_an_application_credential() {
    use jig_domain_accounts as accounts;
    use jig_domain_link::{Form, Grant};
    use skein_lib::Duration;

    const NUMBER: u32 = 7;
    const GENERATION: u64 = 2;
    let (mut core, mut engine, env) = started_twins();
    let valid = Duration::from_secs(60);
    let credential = || accounts::Event::Credential { number: NUMBER, generation: GENERATION, valid };
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, Event::Account(credential()), &mut out);

    drop(crate::routing::step(&mut core, &env, CoreEvent::Account(credential())));
    let direct = core.accounts.credential_grant(NUMBER, env.now);
    assert_eq!(direct, Some(Grant { form: Form::Application, account: NUMBER, generation: GENERATION, valid }));
    assert_eq!(test_access::core(&engine).accounts.credential_grant(NUMBER, env.now), direct);
}

fn arm_timer(core: &mut Core, env: &Env<Limits>) {
    // Put the initial retention pass in flight, so its deadline cannot hide the task alarm.
    drop(crate::routing::fire(core, env, Timer::Retention));
    fixtures::arm_task_alarm(core, &env.limits);
    drop(crate::routing::step(core, env, CoreEvent::Party(sign_in())));
    drop(super::finish_decision(core, env));
    let _header = core.decision_header(true);
}

fn timer_twins() -> (Core, Engine, Env<Limits>) {
    let (mut core, mut engine, env) = started_twins();
    arm_timer(&mut core, &env);
    arm_timer(&mut engine.core, &env);
    (core, engine, env)
}

#[test]
fn timer_queries_keep_the_cores_admission_and_clocks() {
    let (core, engine, env) = timer_twins();
    let alarm = Time::from_nanos(fixtures::TASK_ALARM_AT.as_nanos());
    let expiry = Wall::from_nanos(super::SIGN_IN_WINDOW.as_nanos());
    for (now, wall, selected) in [
        (env.now, env.wall, None),
        (alarm, fixtures::TASK_ALARM_AT, Some(Timer::Tasks)),
        (env.now, expiry, Some(Timer::People)),
    ] {
        let all = core.due(now, wall);
        assert_eq!(all, selected);
        assert_eq!(engine::due(&engine, now, wall, Admit::All), all);
        assert_eq!(engine::due(&engine, now, wall, Admit::Finishing), core.finishing_due(now, wall));
        assert_eq!(engine::next_deadline(&engine, now, wall, Admit::All), core.next_deadline(now, wall));
        assert_eq!(
            engine::next_deadline(&engine, now, wall, Admit::Finishing),
            core.next_finishing_deadline(now, wall)
        );
    }
}

#[test]
fn firing_a_due_timer_matches_one_core_decision() {
    let (mut core, mut engine, mut env) = timer_twins();
    env.wall = fixtures::TASK_ALARM_AT;
    env.now = Time::from_nanos(env.wall.as_nanos());
    let requests = crate::routing::fire(&mut core, &env, Timer::Tasks);
    let mut out = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Tasks, &mut out);
    same_decision(&core, &engine, &requests, &out);
}

#[test]
fn sealing_adds_only_the_last_write_of_a_writing_decision() {
    use crate::{CoreRecord, Record, Write};
    use engine::Peer;

    let (mut core, mut engine) = twins(&config(SEED), &limits());
    assert!(core.decision_header(false).is_some(), "number the bootstrap decision");
    let mut out = Queue::uncapped();
    engine::seal(&mut engine, false, &mut out);
    assert!(out.pop().is_some());

    out.push(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 1,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    engine::seal(&mut engine, false, &mut out);
    assert_eq!(out.len(), 1, "a clean, nonwriting decision adds no header");
    engine::seal(&mut engine, true, &mut out);
    let Some(Request::Held(Peer::Application(application::Out::ProjectMade { project: 1, .. }))) = out.pop() else {
        panic!("the existing output stays first");
    };
    let Some(Request::Write(Write::Save(row @ Record::Core(CoreRecord::Deployment(_))))) = out.pop() else {
        panic!("a writing decision ends with one deployment header");
    };
    assert_eq!(Some(row), core.decision_header(true));
    assert!(out.is_empty());
    engine::seal(&mut engine, false, &mut out);
    assert!(out.is_empty(), "sealing numbered the decision once");
}

#[test]
fn idle_counts_the_bootstrap_header_until_numbered() {
    let mut engine = fresh_engine(&limits());
    assert!(!engine::idle(&engine), "a dirty deployment header owes finishing");
    assert!(engine.core.decision_header(false).is_some());
    assert!(engine::idle(&engine), "a fresh engine with a clean header has no work to advance");
    for admit in [Admit::All, Admit::Finishing] {
        assert_ne!(engine::due(&engine, Time::ZERO, Wall::EPOCH, admit), Some(Timer::Advance));
    }
}

fn engine_with_placement_ready() -> (Engine, Env<Limits>) {
    use jig_domain_fleet as fleet;
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let _header = engine.core.decision_header(false);
    assert!(engine::idle(&engine));
    let run = Token::new(1);
    let attempt = Token::new(2);
    let mut out = Queue::uncapped();
    fleet::step(
        &mut engine.core.fleet,
        &env.with(env.limits.fleet),
        fleet::Event::Start {
            reply_to: ReplyTo::new(attempt),
            run,
            attempt,
            workstream: 1,
            kinds: fleet::Kinds::Workers,
            version: fleet::Version { charter: 1, revision: 1 },
            placement: None,
            assignment: fleet::Assignment { turns: run, answered: run },
            grants: Box::new([]),
        },
        &mut out,
    );
    assert!(out.is_empty(), "the fleet holds the attempt for resumption");
    (engine, env)
}

#[test]
fn idle_counts_a_queued_placement_until_stopping() {
    let (mut engine, env) = engine_with_placement_ready();
    assert!(!engine::idle(&engine), "the fleet can resume");

    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, Event::Application(application::In::Stopping), &mut out);
    assert!(!engine::idle(&engine), "stopping still owes its first drain notification");
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let outputs = hash.hash_one(&out);
    let state = hash.hash_one(test_access::core(&engine));
    let later = Env { now: Time::from_nanos(1), ..env };
    for admit in [Admit::All, Admit::Finishing] {
        assert_ne!(engine::due(&engine, later.now, later.wall, admit), Some(Timer::Advance));
    }
    engine::fire(&mut engine, &later, Timer::Advance, &mut out);
    assert_eq!(hash.hash_one(&out), outputs, "a stopping engine appends nothing");
    assert_eq!(hash.hash_one(test_access::core(&engine)), state, "a stopping engine does not advance");

    let mut expected = Queue::uncapped();
    let (mut direct, _) = engine_with_placement_ready();
    engine::step(&mut direct, &env, Event::Application(application::In::Stopping), &mut expected);
    out.push(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 1,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    expected.push(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 1,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    let requests = super::finish_decision(&mut direct.core, &env);
    assert!(!requests.is_empty(), "the reference pass owes its drain terminal");
    engine::hosts::emit(&mut direct.core, &env, requests, &mut expected);
    engine::finish(&mut engine, &env, &mut out);
    assert_eq!(hash.hash_one(&out), hash.hash_one(&expected), "the finish pass appends the same marked outputs");
    assert_eq!(hash.hash_one(test_access::core(&engine)), hash.hash_one(test_access::core(&direct)));
    assert!(test_access::core(&engine).fleet.is_ready(), "stopping did not clear the queued placement");
    assert!(engine::idle(&engine), "stopping no longer resumes the fleet");
}

#[test]
fn idle_does_not_count_placement_while_settling() {
    let (mut engine, env) = engine_with_placement_ready();
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, Event::Application(application::In::Settling), &mut out);
    let _header = engine.core.decision_header(false);
    assert!(test_access::core(&engine).fleet.is_ready(), "the placement is still queued");
    assert!(engine::idle(&engine), "settling does not resume placement");
}

#[test]
fn idle_does_not_count_effect_staging() {
    let mut engine = fresh_engine(&limits());
    let _header = engine.core.decision_header(false);
    let _owner = engine.core.flights.effect_owner();
    assert!(!test_access::core(&engine).quiescent(true));
    assert!(engine::idle(&engine), "the effect waits for the rest of its input");
}

#[test]
fn construction_preserves_the_core_membership_refusal() {
    for name_over_bound in [false, true] {
        let mut config = config(SEED);
        let mut over = limits();
        let expected = if name_over_bound {
            // One byte more than the worker name bound.
            config.defaults.workers[0].name =
                skein_lib::bytes::zeroed(usize::try_from(over.fleet.worker_name_bytes + 1).expect("name bound fits"));
            Problem::WorkerName { worker: 0, limit: over.fleet.worker_name_bytes }
        } else {
            // One place fewer than the fixture's configured worker count.
            let limit = u32::try_from(config.defaults.workers.len() - 1).expect("fixture worker count");
            over.fleet.configured_workers = limit;
            Problem::Workers { limit }
        };
        let declarations = super::empty_declarations(&config);
        let problem = Core::new(config.clone(), &declarations, &over).expect_err("worker membership over its bound");
        assert_eq!(problem, StartProblem::Membership(expected));
        assert_eq!(Engine::new(config, &declarations, &over).expect_err("same worker membership refusal"), problem);
    }
}

#[test]
fn construction_at_the_bound_preserves_the_core_state() {
    let config = config(SEED);
    let mut at = limits();
    at.fleet.configured_workers = u32::try_from(config.defaults.workers.len()).expect("fixture worker count");
    let (core, engine) = twins(&config, &at);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(hash.hash_one(test_access::core(&engine)), hash.hash_one(core));
}

#[test]
fn mutable_access_updates_the_shared_core() {
    let mut engine = fresh_engine(&limits());
    let header = engine.core.counters.next_commit();
    assert_eq!(test_access::core(&engine).counters.deployment(), header);
}

const READ_REPLY: ReplyTo = ReplyTo::new(Token::new(901));
const RETAINED: u64 = 99;

fn retained_fixture() -> (Engine, Env<Limits>) {
    let (core, limits) = super::watch_core();
    (Engine::from_core(core), Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn read_input() -> Event {
    Event::Party(engine::party::In::Read {
        reader: Reader::Party { reply: READ_REPLY, sign_in: 10 },
        read: Read::Task { task: RETAINED },
    })
}

fn read_load(out: &mut Queue<Request>) -> Token {
    let Some(Request::Held(Peer::Store(engine::store::Out::Load { load, range: engine::store::Range::Read(range) }))) =
        out.pop()
    else {
        panic!("one held store load: {out:?}")
    };
    assert!(out.is_empty(), "there is no duplicate core request");
    assert_eq!(range.scope, crate::reads::Scope::Task { task: RETAINED });
    load
}

fn store_answer(
    engine: &mut Engine,
    env: &Env<Limits>,
    load: Token,
    result: engine::store::Answer,
    out: &mut Queue<Request>,
) {
    engine::step(engine, env, Event::Store(engine::store::In::Loaded { load, result }), out);
}

fn read_answer(out: &mut Queue<Request>) -> Answer {
    let Some(Request::Held(Peer::Party(engine::party::Out::Read { reply, answer }))) = out.pop() else {
        panic!("one held read answer: {out:?}")
    };
    assert_eq!(reply, READ_REPLY);
    assert!(out.is_empty());
    answer
}

#[test]
fn the_store_port_round_trips_a_retained_task_read() {
    use jig_domain_tasks as tasks;
    let (mut engine, env) = retained_fixture();
    let _header = engine.core.decision_header(false);
    let mut out = Queue::uncapped();
    out.push(Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 1,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    engine::step(&mut engine, &env, read_input(), &mut out);
    let Some(Request::Held(Peer::Application(application::Out::ProjectMade { project: 1, .. }))) = out.pop() else {
        panic!("previous output stays first")
    };
    let load = read_load(&mut out);
    assert!(!test_access::core(&engine).quiescent(true));
    assert!(engine::idle(&engine), "the read waits for the store's answer");

    let mut task = test_access::core(&engine).tasks.task(1).expect("task fixture").clone();
    task.number = RETAINED;
    task.root = RETAINED;
    task.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: Box::new([]),
    }));
    let row = super::stored_row(crate::Record::Tasks(tasks::Stored::Ended(Box::new(task))), None);
    store_answer(
        &mut engine,
        &env,
        load,
        engine::store::Answer::Rows(engine::store::Rows::Read { rows: Box::new([row]), next: None }),
        &mut out,
    );
    let Answer::Ended(ended) = read_answer(&mut out) else { panic!("retained task document") };
    let crate::reads::EndedValue::Task { document, .. } = ended.value else { panic!("task document") };
    assert_eq!(document.chip.number, RETAINED);
}

#[test]
fn a_store_terminal_without_a_live_load_changes_nothing() {
    use engine::store::{Answer, Failure};
    let (mut engine, mut env) = retained_fixture();
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, read_input(), &mut out);
    let old = read_load(&mut out);
    store_answer(&mut engine, &env, old, Answer::Failed(Failure::Gone), &mut out);
    assert_eq!(read_answer(&mut out), crate::reads::Answer::None(crate::reads::Why::Gone));
    assert_eq!(test_access::core(&engine).inspection_read_loads(), 1, "the retired read still occupies its slot");
    engine::reclaim(&mut engine);
    assert_eq!(test_access::core(&engine).inspection_read_loads(), 0, "reclaim frees the retired slot");
    engine::step(&mut engine, &env, read_input(), &mut out);
    let current = read_load(&mut out);
    assert_ne!(old, current, "a load token is never reused");

    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let before = hash.hash_one(test_access::core(&engine));
    env.now = Time::from_nanos(1);
    for name in [old, Token::new(u64::MAX)] {
        store_answer(&mut engine, &env, name, Answer::Failed(Failure::Busy), &mut out);
        assert!(out.is_empty());
        assert_eq!(hash.hash_one(test_access::core(&engine)), before, "an unowned terminal does not open a decision");
    }
    store_answer(&mut engine, &env, current, Answer::Failed(Failure::Gone), &mut out);
    assert_eq!(read_answer(&mut out), crate::reads::Answer::None(crate::reads::Why::Gone));
}

#[test]
fn a_failed_or_wrong_shaped_store_answer_ends_a_read_as_busy() {
    use engine::store::{Answer, Failure, Rows};
    let (mut engine, env) = retained_fixture();
    let mut out = Queue::uncapped();
    let turn = crate::TurnRecord {
        task: RETAINED,
        attempt: 1,
        turn: 1,
        spent: 0,
        opens_window: true,
        read: None,
        at: Wall::EPOCH,
        transcript: Box::new([]),
    };
    for result in [
        Answer::Failed(Failure::Failed),
        Answer::Rows(Rows::Records { records: Box::new([]), more: false }),
        Answer::Rows(Rows::Turns { turns: Box::new([]), more: true }),
        Answer::Cut { turn, bytes: 1, more: true },
        Answer::Failed(Failure::Unread),
    ] {
        engine::step(&mut engine, &env, read_input(), &mut out);
        let load = read_load(&mut out);
        store_answer(&mut engine, &env, load, result, &mut out);
        assert_eq!(read_answer(&mut out), crate::reads::Answer::None(crate::reads::Why::Busy));
        engine.core.reclaim();
    }
}

fn notes_request(engine: &mut Engine, env: &Env<Limits>, event: notes::Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    match event {
        notes::Event::Index { owner, scopes, most } => {
            engine::step(engine, env, Event::Application(application::In::Index { owner, scopes, most }), &mut out);
        }
        notes::Event::Recall { owner, by, page } => {
            engine::step(engine, env, Event::Application(application::In::Recall { owner, by, page }), &mut out);
        }
        event @ (notes::Event::Write { .. }
        | notes::Event::WriteLines { .. }
        | notes::Event::Edit { .. }
        | notes::Event::LoadFailed { .. }
        | notes::Event::Loaded { .. }
        | notes::Event::DropProject { .. }
        | notes::Event::EraseCharter { .. }
        | notes::Event::CharterMatched { .. }) => {
            crate::tests::step_core_for_test(engine, env, CoreEvent::Notes(event), &mut out);
        }
    }
    out
}

fn notes_page(out: &Queue<Request>, expected: notes::Range) -> Token {
    let mut token = None;
    for output in out {
        if let Request::Held(Peer::Store(engine::store::Out::Load { load, range })) = output {
            assert_eq!(range, &engine::store::Range::Notes(expected.clone()));
            assert!(token.replace(*load).is_none(), "one held store request");
        }
    }
    token.expect("the child requests its page through the port")
}

fn notes_terminal(
    engine: &mut Engine,
    env: &Env<Limits>,
    load: Token,
    result: engine::store::Answer,
) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, Event::Store(engine::store::In::Loaded { load, result }), &mut out);
    out
}

fn notes_records(records: Box<[crate::Record]>, more: bool) -> engine::store::Answer {
    engine::store::Answer::Rows(engine::store::Rows::Records { records, more })
}

fn recall(owner: Token) -> notes::Event {
    let mut scopes = List::with_capacity(1);
    scopes.push(notes::Scope::Deployment).unwrap();
    notes::Event::Recall { owner, by: notes::Recall::Search { scopes, query: Box::from(b"note".as_slice()) }, page: 0 }
}

fn notes_lines() -> notes::Range {
    notes::Range::Lines { scope: notes::Scope::Deployment, after: None }
}

fn line(name: u64) -> notes::Line {
    notes::Line { name, scope: notes::Scope::Deployment, revision: 1, description: Box::from(b"note".as_slice()) }
}

fn entry(name: u64) -> notes::Entry {
    let notes::Line { name, scope, revision, description } = line(name);
    notes::Entry {
        scope,
        name,
        description,
        revision,
        body: Box::from(b"body".as_slice()),
        references: List::with_capacity(0),
        author: notes::Author::Party { party: 1 },
        changed: Wall::EPOCH,
    }
}

#[test]
fn a_scope_recall_loads_and_returns_two_notes_in_order_through_the_port() {
    let mut env = environment();
    env.limits.notes.entries_per_scope = 2;
    env.limits.notes.load_rows = 2;
    env.limits.notes.recalled = 2;
    env.limits.load_slots = 1;
    let mut engine = fresh_engine(&env.limits);
    let owner = Token::new(900);
    let index = notes_page(&notes_request(&mut engine, &env, recall(owner)), notes_lines());
    assert_ne!(index, owner);
    assert!(!test_access::core(&engine).loads.room(&env.limits));
    let out = notes_terminal(
        &mut engine,
        &env,
        index,
        notes_records(
            Box::new([
                crate::Record::Notes(notes::Record::Line(line(3))),
                crate::Record::Notes(notes::Record::Line(line(5))),
            ]),
            false,
        ),
    );
    let first = notes_page(&out, notes::Range::Entry { name: 3 });
    assert_ne!(first, index);
    assert!(notes_terminal(&mut engine, &env, index, notes_records(Box::new([]), false)).is_empty());
    let wanted = [entry(3), entry(5)];
    let out = notes_terminal(
        &mut engine,
        &env,
        first,
        notes_records(Box::new([crate::Record::Notes(notes::Record::Entry(wanted[0].clone()))]), false),
    );
    let second = notes_page(&out, notes::Range::Entry { name: 5 });
    let out = notes_terminal(
        &mut engine,
        &env,
        second,
        notes_records(Box::new([crate::Record::Notes(notes::Record::Entry(wanted[1].clone()))]), false),
    );
    let mut recalled = false;
    for output in &out {
        if let Request::Now(Peer::Application(application::Out::Recalled { owner: to, entries, more })) = output {
            assert_eq!(*to, owner);
            assert_eq!(entries.as_slice(), wanted);
            assert!(!more);
            assert!(!recalled, "one recall answer");
            recalled = true;
        }
    }
    assert!(recalled);
    assert!(test_access::core(&engine).loads.room(&env.limits));
}

fn no_store_request(output: &Request) {
    if let Request::Held(Peer::Store(_)) = output {
        panic!("no store request while the work lane is full: {output:?}");
    }
}

fn assert_notes_busy(out: &Queue<Request>, owner: Token) {
    let mut refused = false;
    for output in out {
        no_store_request(output);
        if let Request::Now(Peer::Application(application::Out::NotesRefused { owner: to, why })) = output {
            assert_eq!((*to, *why), (owner, notes::Refusal::Busy));
            assert!(!refused, "one refusal");
            refused = true;
        }
    }
    assert!(refused);
}

#[test]
fn failed_or_incompatible_notes_pages_refuse_the_operation_once() {
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    let owner = Token::new(900);
    let header = test_access::core(&engine).counters.deployment();
    for result in [
        engine::store::Answer::Failed(engine::store::Failure::Gone),
        notes_records(Box::new([crate::Record::Core(crate::CoreRecord::Deployment(header))]), false),
        notes_records(Box::new([]), true),
        engine::store::Answer::Rows(engine::store::Rows::Turns { turns: Box::new([]), more: false }),
        engine::store::Answer::Rows(engine::store::Rows::Read { rows: Box::new([]), next: None }),
    ] {
        let load = notes_page(&notes_request(&mut engine, &env, recall(owner)), notes_lines());
        assert_notes_busy(&notes_terminal(&mut engine, &env, load, result), owner);
        assert!(notes_terminal(&mut engine, &env, load, notes_records(Box::new([]), false)).is_empty());
    }
}

#[test]
fn a_notes_load_refuses_full_room_once_and_a_project_drop_retries_after_the_window() {
    let mut env = environment();
    env.limits.load_slots = 1;
    let mut engine = fresh_engine(&env.limits);
    let owner = Token::new(900);
    let Output::Port(Request::Held(window)) = engine.core.loads.window(7, (1, 1)) else {
        panic!("window holds work room")
    };
    let Peer::Store(engine::store::Out::Load { load: window, .. }) = window else { panic!("store window") };
    assert_notes_busy(&notes_request(&mut engine, &env, recall(owner)), owner);
    let key = crate::CallKey { task: 3, attempt: 1, completion: 1, position: 1 };
    let proof = crate::RunProof::claimed(key.task, key.attempt, 1, None, jig_domain_fleet::HostKind::Worker);
    let core = &mut engine.core;
    core.runs.seed_proof(key.task, proof);
    assert!(core.calls.reserve_call(key, crate::CallHolder::Routed));
    let to = ReplyTo::new(owner);
    let call = core.begin_note_route(crate::routing::NoteRoute::Call { to, key, records: Box::new([]), is_now: false });
    let mut seen = false;
    for output in &notes_request(&mut engine, &env, recall(call)) {
        no_store_request(output);
        if let Request::Now(Peer::Hosting(Assemble::NoteBusy { to: waiter, key: held })) = output {
            assert!(!seen, "one call pressure answer");
            assert_eq!(waiter, &ReplyTo::new(owner));
            assert_eq!(*held, key);
            seen = true;
        }
    }
    assert!(seen);
    assert!(test_access::core(&engine).call_room(key), "the busy recall returned the call's place");
    assert!(!test_access::core(&engine).notes.busy());
    let out = notes_request(&mut engine, &env, notes::Event::DropProject { owner, project: 3 });
    for output in &out {
        no_store_request(output);
    }
    assert!(test_access::core(&engine).notes.busy(), "the child waits for its retried page");
    let out = notes_terminal(&mut engine, &env, window, engine::store::Answer::Failed(engine::store::Failure::Failed));
    let range = notes::Range::Project { project: 3, after: None };
    let page = notes_page(&out, range.clone());
    let out = notes_terminal(&mut engine, &env, page, engine::store::Answer::Failed(engine::store::Failure::Busy));
    let retry = notes_page(&out, range);
    assert_ne!(page, retry);
    assert!(notes_terminal(&mut engine, &env, page, notes_records(Box::new([]), false)).is_empty());
    notes_terminal(&mut engine, &env, retry, notes_records(Box::new([]), false));
    assert!(!test_access::core(&engine).notes.busy());
    assert!(test_access::core(&engine).loads.room(&env.limits));
}

#[test]
fn deletion_retries_outlive_the_table_without_reclaim() {
    use engine::store::{Answer, Failure};

    const WORK_SLOTS: u32 = 1;
    const RETRIES: u32 = 8; // More than the four slots: three reads and one work load.
    const OWNER: Token = Token::new(900);
    const PROJECT: u32 = 3;
    let mut env = environment();
    env.limits.load_slots = WORK_SLOTS;
    let mut engine = fresh_engine(&env.limits);
    let range = notes::Range::Project { project: PROJECT, after: None };
    let out = notes_request(&mut engine, &env, notes::Event::DropProject { owner: OWNER, project: PROJECT });
    let mut load = notes_page(&out, range.clone());
    for _ in 0..RETRIES {
        let out = notes_terminal(&mut engine, &env, load, Answer::Failed(Failure::Busy));
        let retry = notes_page(&out, range.clone());
        assert_ne!(retry, load);
        let late = notes_terminal(&mut engine, &env, load, Answer::Failed(Failure::Busy));
        assert!(late.is_empty(), "the retired token cannot reach the pending retry");
        load = retry;
    }
}

#[test]
fn terminal_work_keeps_quiescence_behind_reclaim() {
    const TASK: u64 = 7;
    const WINDOW: (u64, u32) = (1, 1);
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    let window = super::fixture_window(&mut engine.core, TASK, WINDOW);
    let _out = notes_terminal(&mut engine, &env, window, engine::store::Answer::Failed(engine::store::Failure::Failed));
    let empty_before = test_access::core(&engine).loads.is_empty();
    engine.core.reclaim();
    assert_eq!((empty_before, test_access::core(&engine).loads.is_empty()), (false, true));
}

#[test]
fn declarations_are_checked_in_construction_order() {
    use jig_domain_contract::{
        Connector, Declaration,
        effects::{EffectForm, EffectKind, Recovery},
        resources::{ResourceKind, Rule},
    };
    const FIRST: Connector = Connector(1);
    const SECOND: Connector = Connector(2);
    const UNKNOWN: Connector = Connector(3);
    let config = config(SEED);
    let mut limits = limits();
    limits.tasks.hold_kinds = 2;
    let [first, second, unknown] = [FIRST, SECOND, UNKNOWN].map(Declaration::empty);
    let resource = ResourceKind { kind: 4, hold: Rule::Shared };
    let other = ResourceKind { kind: 5, hold: Rule::Shared };
    let effect =
        EffectKind { kind: 4, form: EffectForm::Set, recovery: Recovery::Keyed, waits_for_dependencies: false };
    let duplicate_resource = Declaration { resources: Box::new([resource, resource]), ..first.clone() };
    let duplicate_effect = Declaration { effects: Box::new([effect, effect]), ..first.clone() };
    let paired = Declaration { resources: Box::new([resource]), effects: Box::new([effect]), ..first.clone() };
    let full = Declaration { resources: Box::new([resource, other]), ..second.clone() };
    let refusals: [(Box<[Declaration]>, StartProblem); 7] = [
        (Box::new([first.clone()]), StartProblem::Undeclared { connector: SECOND }),
        (Box::new([first.clone(), first.clone(), second.clone()]), StartProblem::Declared { connector: FIRST }),
        (Box::new([first, second.clone(), unknown]), StartProblem::Declared { connector: UNKNOWN }),
        (Box::new([duplicate_resource, second.clone()]), StartProblem::ResourceKind { connector: FIRST, kind: 4 }),
        (Box::new([duplicate_effect.clone(), second.clone()]), StartProblem::EffectKind { connector: FIRST, kind: 4 }),
        (Box::new([duplicate_effect]), StartProblem::EffectKind { connector: FIRST, kind: 4 }),
        (Box::new([paired.clone(), full]), StartProblem::HoldKinds { limit: 2 }),
    ];
    for (declarations, problem) in refusals {
        assert_eq!(Engine::new(config.clone(), &declarations, &limits).unwrap_err(), problem, "{declarations:?}");
    }

    let declarations = [Declaration { resources: Box::new([resource]), ..second }, paired];
    let engine = Engine::new(config, &declarations, &limits).expect("kind namespaces are separate and fit exactly");
    assert_eq!(test_access::core(&engine).config.declarations(), declarations.as_slice(), "kept in declaration order");
}

fn read_for_party_and_application(
    engine: &mut Engine,
    env: &Env<Limits>,
    party: u64,
    sign_in: u64,
    read: Read,
) -> (Answer, Option<Box<ApplicationFacts>>) {
    let mut own = Queue::uncapped();
    let mut app = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Party(engine::party::In::Read {
            reader: Reader::Party { reply: READ_REPLY, sign_in },
            read: read.clone(),
        }),
        &mut own,
    );
    engine::step(
        engine,
        env,
        Event::Party(engine::party::In::Read { reader: Reader::Application { reply: READ_REPLY, party }, read }),
        &mut app,
    );
    let Some(Request::Held(Peer::Application(application::Out::Read { reply, answer, facts }))) = app.pop() else {
        panic!("one held application answer: {app:?}");
    };
    assert_eq!(reply, READ_REPLY);
    assert_eq!(*answer, read_answer(&mut own));
    assert!(app.is_empty());
    (*answer, facts)
}

const OUTSIDER: u64 = 2;
const OUTSIDER_SIGN_IN: u64 = 12;
const READ_PROJECT: u32 = 1;
const READER: u64 = 1;
const READER_SIGN_IN: u64 = 10;

fn read_people(engine: &mut Engine, env: &Env<Limits>, other_role: Option<crate::people::Role>) {
    use jig_domain_people as people;
    let identity = test_access::core(engine).people.identity(READER).unwrap().clone();
    let owner = people::Holding { person: READER, role: people::Role::Owner };
    let holdings: Box<[people::Holding]> = match other_role {
        Some(role) => Box::new([owner, people::Holding { person: OUTSIDER, role }]),
        None => Box::new([owner]),
    };
    engine.core.people = people::Domain::new(&env.limits.people, Box::new([]), 1, Box::new([]));
    engine.core.people.start_restore(Wall::EPOCH);
    let people_env = env.with(env.limits.people);
    let expires = Wall::from_nanos(100);
    for record in [
        people::Stored::Person { number: READER, identity },
        people::Stored::Person { number: OUTSIDER, identity: fixtures::newcomer() },
        people::Stored::SignIn { number: READER_SIGN_IN, person: READER, expires },
        people::Stored::SignIn { number: OUTSIDER_SIGN_IN, person: OUTSIDER, expires },
        people::Stored::Roles { project: READ_PROJECT, holdings },
    ] {
        people::step(&mut engine.core.people, &people_env, people::Event::Restore { record }, &mut Queue::uncapped());
    }
    crate::tests::finish_people(&mut engine.core.people, &people_env);
}

#[test]
fn an_application_reads_a_task_with_its_partys_visibility() {
    use crate::reads::Why;
    let (mut engine, env) = retained_fixture();
    read_people(&mut engine, &env, None);
    for ((person, sign_in), see) in [((READER, READER_SIGN_IN), true), ((OUTSIDER, OUTSIDER_SIGN_IN), false)] {
        let (answer, facts) =
            read_for_party_and_application(&mut engine, &env, person, sign_in, Read::Task { task: 1 });
        if see {
            let Answer::Document(document) = answer else { panic!("visible task") };
            let crate::documents::Document::Task(task) = *document else { panic!("visible task document") };
            assert_eq!(task.chip.number, 1);
            let Some(ApplicationFacts::Task(facts)) = facts.as_deref() else { panic!("task facts") };
            assert_eq!(facts.requester_name.as_deref(), Some(b"A Person".as_slice()));
        } else {
            assert_eq!(answer, Answer::None(Why::Unknown));
            assert!(facts.is_none());
        }
    }
}

const HOLD_TASK: u64 = 1;
const HOLD_PERSON: u64 = 1;
const HOLD_SIGN_IN: u64 = 10;
const HOLD_CONNECTOR: u16 = 1;
const WAIT_WORDS: &[u8] = b"Idle: release it to keep it";
const ACCOUNT_WORDS: &[u8] = b"The copy account is at its limit.";

fn account_source(words: &[u8]) -> tasks::HoldSource {
    tasks::HoldSource::Account { connector: HOLD_CONNECTOR, entry: None, words: words.into() }
}

fn wait_source(words: &[u8]) -> tasks::HoldSource {
    tasks::HoldSource::Wait { words: words.into() }
}

fn hold_task(engine: &mut Engine, env: &Env<Limits>, task: u64, why: tasks::Hold, source: tasks::HoldSource) {
    super::send_task(&mut engine.core, &env.limits, tasks::Event::HoldFrom { task, why, source: Box::new(source) });
}

fn application_task_facts(engine: &mut Engine, env: &Env<Limits>) -> Box<jig_domain_contract::parts::TaskFacts> {
    let (_, facts) =
        read_for_party_and_application(engine, env, HOLD_PERSON, HOLD_SIGN_IN, Read::Task { task: HOLD_TASK });
    let facts = facts.expect("application read facts");
    let ApplicationFacts::Task(facts) = *facts else { panic!("one task's facts") };
    facts
}

#[test]
fn an_application_task_read_carries_verbatim_hold_words() {
    for (why, source, expected) in [
        (tasks::Hold::Waited, wait_source(WAIT_WORDS), WAIT_WORDS),
        (tasks::Hold::Effects, account_source(ACCOUNT_WORDS), ACCOUNT_WORDS),
    ] {
        let (mut engine, env) = retained_fixture();
        hold_task(&mut engine, &env, HOLD_TASK, why, source);
        let facts = application_task_facts(&mut engine, &env);
        assert_eq!(facts.hold_words.as_deref(), Some(expected), "{why:?}");
    }
}

#[test]
fn an_application_task_read_omits_empty_or_unrelated_hold_words() {
    for held in [
        Some((tasks::Hold::Waited, wait_source(b""))),
        Some((tasks::Hold::Effects, account_source(b""))),
        Some((
            tasks::Hold::Drift,
            tasks::HoldSource::Resource(tasks::Name {
                connector: HOLD_CONNECTOR,
                path: Box::new([b"copy".as_slice().into()]),
            }),
        )),
        None,
    ] {
        let (mut engine, env) = retained_fixture();
        // New holds reject empty words, but a retained live row can carry them.
        let mut row = test_access::core(&engine).tasks.task(HOLD_TASK).expect("live task fixture").clone();
        let expected = match &held {
            Some((why, _)) => Some(*why),
            None => None,
        };
        if let Some((why, source)) = held {
            row.phase =
                tasks::Phase::Held { was: tasks::Was::Active(tasks::Active::Due), why, source: Some(Box::new(source)) };
            row.held_since = Some(row.phase_since);
            row.revisions.hold = 1;
        }
        let ledger = *test_access::core(&engine).tasks.funding(row.funder).expect("fixture task's period");
        fixtures::restore(&mut engine.core, &env.limits, Box::new([row]));
        for event in [
            tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) },
            tasks::Event::Check,
            tasks::Event::Restored,
        ] {
            super::send_task(&mut engine.core, &env.limits, event);
        }
        let facts = application_task_facts(&mut engine, &env);
        let why = match facts.hold {
            Some(hold) => Some(hold.why),
            None => None,
        };
        assert_eq!((why, facts.hold_words), (expected, None));
    }
}

#[test]
fn an_application_task_page_carries_each_holds_words() {
    use crate::documents::{PhaseClass, QueryOrder, TaskQuery};
    const ACCOUNT_TASK: u64 = 2;
    let (mut engine, env) = retained_fixture();
    let funder = test_access::core(&engine).tasks.task(HOLD_TASK).expect("fixture task").funder;
    let account = super::new_row(test_access::core(&engine), ACCOUNT_TASK, funder, None);
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(HOLD_PERSON), Box::new([account]));
    hold_task(&mut engine, &env, HOLD_TASK, tasks::Hold::Waited, wait_source(WAIT_WORDS));
    hold_task(&mut engine, &env, ACCOUNT_TASK, tasks::Hold::Effects, account_source(ACCOUNT_WORDS));
    let read = Read::Tasks {
        query: TaskQuery {
            project: None,
            requester: None,
            root: None,
            parent: None,
            label: None,
            phase: Some(PhaseClass::Held),
            executor: None,
            tracked: None,
            work_roots: false,
            order: QueryOrder::Number,
            parts: List::uncapped(),
        },
        live: None,
        ended: None,
    };
    let (_, facts) = read_for_party_and_application(&mut engine, &env, HOLD_PERSON, HOLD_SIGN_IN, read);
    let Some(ApplicationFacts::Tasks(facts)) = facts.as_deref() else { panic!("task page facts") };
    let [wait, account] = facts.as_slice() else { panic!("two task facts: {facts:?}") };
    assert_eq!((wait.task, wait.hold_words.as_deref()), (HOLD_TASK, Some(WAIT_WORDS)));
    assert_eq!((account.task, account.hold_words.as_deref()), (ACCOUNT_TASK, Some(ACCOUNT_WORDS)));
}

#[test]
fn a_task_page_holds_no_more_live_rows_than_the_configured_document_rows() {
    use crate::documents::{QueryOrder, TaskQuery};
    const SECOND_TASK: u64 = 2;
    for (rows, expected) in [(1, 1), (2, 2)] {
        let (mut engine, mut env) = retained_fixture();
        env.limits.documents.rows = rows;
        let funder = test_access::core(&engine).tasks.task(HOLD_TASK).expect("fixture task").funder;
        let second = super::new_row(test_access::core(&engine), SECOND_TASK, funder, None);
        fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(HOLD_PERSON), Box::new([second]));
        let read = Read::Tasks {
            query: TaskQuery {
                project: None,
                requester: None,
                root: None,
                parent: None,
                label: None,
                phase: None,
                executor: None,
                tracked: None,
                work_roots: false,
                order: QueryOrder::Number,
                parts: List::uncapped(),
            },
            live: None,
            ended: None,
        };
        let (answer, _) = read_for_party_and_application(&mut engine, &env, HOLD_PERSON, HOLD_SIGN_IN, read);
        let Answer::Tasks(page) = answer else { panic!("task page: {answer:?}") };
        assert_eq!(page.live.len(), expected, "rows {rows}: the page holds the configured number of document rows");
    }
}

const WAITING: u64 = 4;
const PREREQUISITE_FIRST: u64 = 1;
const PREREQUISITE_SECOND: u64 = 2;
const PREREQUISITE_THIRD: u64 = 3;
const WAITING_ON: [u64; 3] = [PREREQUISITE_THIRD, PREREQUISITE_FIRST, PREREQUISITE_SECOND];
const VISIBLE_DEPENDENCIES: u32 = 1; // One document line, fewer than the waiting-on rows.

fn task_waiting_for_more_than_the_document_shows() -> (Engine, Env<Limits>) {
    let mut limits = limits();
    limits.tasks.dependencies = u32::try_from(WAITING_ON.len()).unwrap();
    limits.tasks.tasks = limits.tasks.dependencies.checked_add(1).unwrap(); // The prerequisites and their waiter.
    limits.tasks.project_tasks = limits.tasks.tasks;
    limits.documents.lines = VISIBLE_DEPENDENCIES;
    let mut core = super::core_with_limits(&limits);
    super::make_task(&mut core, &limits, PREREQUISITE_FIRST);
    let funder = core.tasks.task(PREREQUISITE_FIRST).unwrap().funder;
    for number in [PREREQUISITE_SECOND, PREREQUISITE_THIRD, WAITING] {
        let mut row = super::new_row(&core, number, funder, None);
        if number == WAITING {
            row.dependencies = Box::new(WAITING_ON);
        }
        fixtures::make_batch(&mut core, &limits, tasks::Party::Person(READER), Box::new([row]));
    }
    core.lifecycle.set_opened_for_test(true);
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    read_people(&mut engine, &env, None);
    (engine, env)
}

#[test]
fn a_task_read_carries_every_waiting_on_number_in_order() {
    use crate::documents::Document;
    let (mut engine, env) = task_waiting_for_more_than_the_document_shows();
    let (answer, facts) =
        read_for_party_and_application(&mut engine, &env, READER, READER_SIGN_IN, Read::Task { task: WAITING });
    let Answer::Document(document) = answer else { panic!("a visible waiting task") };
    let Document::Task(row) = *document else { panic!("a task document") };
    let Some(ApplicationFacts::Task(facts)) = facts.as_deref() else { panic!("in-process task facts") };
    assert_eq!(row.dependency_facts.len(), VISIBLE_DEPENDENCIES);
    assert_eq!(facts.pending.as_ref(), &WAITING_ON);
}

#[test]
fn a_task_read_does_not_disclose_a_hidden_tasks_waiting_on_numbers() {
    let (mut engine, env) = task_waiting_for_more_than_the_document_shows();
    let (answer, facts) =
        read_for_party_and_application(&mut engine, &env, OUTSIDER, OUTSIDER_SIGN_IN, Read::Task { task: WAITING });
    assert_eq!(answer, Answer::None(crate::reads::Why::Unknown));
    assert_eq!(facts, None);
}

const NEED_HOLDER: u64 = 1;
const NEED_ASKER: u64 = 2;
const NEED_QUESTION: u64 = 3;
const NEED_ANSWERED: u64 = 4;

fn inbox_read() -> Read {
    use crate::reads::{Filter, Group};
    Read::Inbox { group: Group::Needs, filter: Filter { project: Some(READ_PROJECT), goal: None }, from: None }
}

fn question_in_needs(role: Option<crate::people::Role>) -> (Engine, Env<Limits>) {
    use jig_domain_people as people;
    let (mut engine, mut env) = retained_fixture();
    // The conversation reserves room to tell its unanswered question's outcome.
    env.limits.tasks.inbox_bytes =
        env.limits.tasks.inbox_bytes.checked_add(u32::try_from(tasks::ANSWER_NOTICE_BYTES).unwrap()).unwrap();
    let mut holder = engine.core.tasks.task(NEED_HOLDER).unwrap().clone();
    let asker = super::new_row(&engine.core, NEED_ASKER, holder.funder, None);
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(READER), Box::new([asker]));
    let mut asker = engine.core.tasks.task(NEED_ASKER).unwrap().clone();
    let first = tasks::QuestionAnswerer::Person(READER);
    let line = tasks::QuestionLine {
        message: NEED_QUESTION,
        line: holder.activity,
        answer: None,
        resolution: None,
        holding: None,
    };
    holder.question_lines = Box::new([
        line.clone(),
        tasks::QuestionLine {
            message: NEED_ANSWERED,
            answer: Some(tasks::AnswerLine { task: NEED_ASKER, position: asker.activity }),
            resolution: Some(tasks::QuestionResolution { by: first, first, holder: None, notice: None }),
            ..line
        },
    ]);
    asker.questions = Box::new([tasks::QuestionCredit {
        number: NEED_QUESTION,
        answerer: tasks::Party::Person(READER),
        asked: tasks::Party::Task(NEED_HOLDER),
        line: asker.activity,
        offer: None,
        passed: None,
    }]);
    fixtures::restore(&mut engine.core, &env.limits, Box::new([holder, asker]));
    read_people(&mut engine, &env, role);
    // Keep an entry for the answered ticket too; the census is not proof that its question is still open.
    let entries = [NEED_QUESTION, NEED_ANSWERED].map(|message| people::Entry {
        task: NEED_HOLDER,
        project: READ_PROJECT,
        whom: people::Whom::Person(READER),
        kind: people::EntryKind::Question { message },
        at: env.wall,
    });
    drop(super::watch_outputs(
        &mut engine.core,
        &env.limits,
        CoreEvent::People(people::Event::Waiting {
            first_questions: 0,
            source: people::NeedSource::Task(NEED_HOLDER),
            entries: Box::new(entries),
        }),
    ));
    (engine, env)
}

#[test]
fn the_projects_needs_carry_the_open_questions_asking_task() {
    use crate::people::EntryKind;
    let (mut engine, env) = question_in_needs(None);
    let (_, facts) = read_for_party_and_application(&mut engine, &env, READER, READER_SIGN_IN, inbox_read());
    let Some(ApplicationFacts::ProjectNeeds(needs)) = facts.as_deref() else { panic!("project needs") };
    let [open, answered] = needs.as_slice() else { panic!("both addressed needs") };
    assert_eq!(
        (open.entry.task, open.entry.kind, open.asker),
        (NEED_HOLDER, EntryKind::Question { message: NEED_QUESTION }, Some(NEED_ASKER))
    );
    assert_eq!(
        (answered.entry.task, answered.entry.kind, answered.asker),
        (NEED_HOLDER, EntryKind::Question { message: NEED_ANSWERED }, None)
    );
}

#[test]
fn the_projects_needs_are_only_for_the_addressed_party() {
    let (mut engine, env) = question_in_needs(Some(crate::people::Role::Observer));
    let (_, facts) = read_for_party_and_application(&mut engine, &env, OUTSIDER, OUTSIDER_SIGN_IN, inbox_read());
    let Some(ApplicationFacts::ProjectNeeds(needs)) = facts.as_deref() else { panic!("member's own project needs") };
    assert!(needs.is_empty());
}

#[test]
fn an_unseen_project_has_no_needs_supplement() {
    let (mut engine, env) = question_in_needs(None);
    let (_, facts) = read_for_party_and_application(&mut engine, &env, OUTSIDER, OUTSIDER_SIGN_IN, inbox_read());
    assert_eq!(facts, None);
}
