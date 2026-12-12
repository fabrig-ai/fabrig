//! A preparation's connector port (jig/docs/design/domain/engine/briefs.md, 1.4).

use crate::engine::Peer;
use crate::engine::application;
use crate::engine::host::Assemble;
use crate::engine::{self, Engine, Event, Request};
use crate::routing::{
    flight::Flight,
    run::{briefs::Sections, preparation},
};
use crate::test_access;
use crate::tests::*;
use jig_domain_contract::{Connector, parts};

pub(super) const SERVING: u16 = 1;
const HOME: Token = Token::new(19);
const PULL: Token = Token::new(20);
const TASK: u64 = 2;

pub(super) fn tree_core_with_sections(serving: &[u16], bounds: brief::Limits) -> (Core, Limits) {
    tree_core_with_declarations(Box::new([]), Box::new([]), &[], &[], serving, bounds, |_, _| {})
}

pub(in crate::tests) fn tree_with_sections(serving: &[u16], bounds: brief::Limits) -> (Core, Limits) {
    let (core, limits) = tree_core_with_sections(serving, bounds);
    let mut core = make_tree_in(core, &limits);
    ready_worker(&mut core, &limits);
    (core, limits)
}

pub(super) fn ready_worker(core: &mut Core, limits: &Limits) {
    runs::run_choice::host(core, limits, Token::new(7), &[b"scripted"]);
    runs::run_choice::account(core, limits, accounts::Event::Want);
    runs::run_choice::granted(core, limits, 1);
}

pub(super) fn prepare(core: &mut Core, limits: &Limits, task: u64) {
    send_task(core, limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(task)), task });
    assert_eq!(core.tasks.task(task).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
    core.preparation.keep_context(task, core.tasks.run_context(task).unwrap());
    preparation::begin(core, task).expect("fixture attempt");
    core.begin_transcript(task, 0, None);
}

/// Bare preparation fixtures start at the notes continuation.
pub(super) fn plan_fixture(core: &mut Core, limits: &Limits, task: u64) -> Box<[Output]> {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
    let mut work = Queue::uncapped();
    let mut out = preparation::plan_brief(core, &env, &mut work, task, List::with_capacity(0), 0);
    crate::routing::drain_siblings(core, &env, &mut work, &mut out, limits.routes.checked_sub(1).unwrap(), false);
    watch_decision(out)
}

pub(super) fn section(name: &'static [u8], token: Token, kind: u16, limit: u32) -> parts::Section {
    parts::Section { name, kind, token, size: 0, limit, priority: 10, required: true, document: None }
}

fn pair() -> Box<[parts::Section]> {
    Box::new([section(b"home", HOME, 11, 100), section(b"pull", PULL, 12, 100)])
}

fn agent(serving: &[u16], sections: u32) -> (Engine, Env<Limits>) {
    agent_with_holds(serving, sections, Box::new([]))
}

fn agent_with_holds(serving: &[u16], sections: u32, holdings: Box<[tasks::Holding]>) -> (Engine, Env<Limits>) {
    let bounds = brief::Limits { briefs: 1, sections, ..limits().brief };
    let (core, limits) = tree_core_with_sections(serving, bounds);
    ready_agent(core, &limits, holdings)
}

fn ready_agent(mut core: Core, limits: &Limits, holdings: Box<[tasks::Holding]>) -> (Engine, Env<Limits>) {
    for holding in &holdings {
        let tasks::Holding::Write { resource, .. } = holding else { panic!("writer fixture") };
        send_task(
            &mut core,
            limits,
            tasks::Event::Resource {
                name: resource.clone(),
                hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits },
            },
        );
        send_task(
            &mut core,
            limits,
            tasks::Event::ResourceAccess {
                project: 1,
                name: resource.clone(),
                access: tasks::ResourceAccess::Writable,
            },
        );
    }
    let mut core = make_tree_with_holds(core, limits, holdings);
    ready_worker(&mut core, limits);
    (Engine::from_core(core), Env { now: Time::from_nanos(17), wall: Wall::EPOCH, limits: *limits })
}

fn step(engine: &mut Engine, env: &Env<Limits>, input: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    let mut outputs = List::with_capacity(out.len());
    while let Some(one) = out.pop() {
        outputs.push(one).unwrap();
    }
    outputs.into_boxed()
}

fn answer(engine: &mut Engine, env: &Env<Limits>, connector: u16, up: parts::Up) -> Box<[Request]> {
    step(engine, env, Event::Connector(Connector(connector), contract::Up::Parts(up)))
}

pub(in crate::tests) fn finish_index(engine: &mut Engine, env: &Env<Limits>, task: u64) -> Box<[Request]> {
    prepare(&mut engine.core, &env.limits, task);
    let load = fixture_window(&mut engine.core, task, (1, 1));
    let out = step(
        engine,
        env,
        Event::Store(engine_store::In::Loaded {
            load,
            result: engine_store::Answer::Rows(engine_store::Rows::Turns { turns: Box::new([]), more: false }),
        }),
    );
    empty_index(engine, env, out)
}

fn empty_index(engine: &mut Engine, env: &Env<Limits>, mut out: Box<[Request]>) -> Box<[Request]> {
    for _ in 0..env.limits.notes.scopes {
        let Some(next) = notes_load(&out) else { break };
        assert!(parts_asks(&out).is_empty(), "no ask before the notes index is in");
        out = step(engine, env, Event::Store(point_answer(next, None, false)));
    }
    out
}

fn notes_load(out: &[Request]) -> Option<Token> {
    for request in out {
        if let Request::Held(engine::Peer::Store(engine_store::Out::Load {
            load,
            range: engine_store::Range::Notes(_),
        })) = request
        {
            return Some(*load);
        }
    }
    None
}

fn parts_asks(out: &[Request]) -> List<(u16, &parts::Ask)> {
    let mut asks = List::with_capacity(u32::try_from(out.len()).unwrap());
    for request in out {
        if let Request::Ask(Connector(number), contract::Ask::Parts(ask)) = request {
            asks.push((*number, ask)).unwrap();
        }
    }
    asks
}

fn now(out: &[Request]) -> List<&Request> {
    let mut outputs = List::with_capacity(u32::try_from(out.len()).unwrap());
    for request in out {
        if let Request::Now(engine::Peer::Application(_)) = request {
            outputs.push(request).unwrap();
        }
    }
    outputs
}

pub(super) fn agent_assignment(request: &Output) -> Option<&Assignment> {
    if let Output::Port(Request::Held(held)) = request
        && let Peer::Hosting(Assemble::Claimed(claimed)) = held
        && let ClaimedRun::Agent { assignment, .. } = &claimed.run
    {
        return Some(assignment);
    }
    None
}

fn claimed(out: &[Request]) -> List<&Claimed> {
    let mut runs = List::with_capacity(u32::try_from(out.len()).unwrap());
    for request in out {
        if let Request::Held(engine::Peer::Hosting(Assemble::Claimed(value))) = request {
            runs.push(value.as_ref()).unwrap();
        }
    }
    runs
}

fn brief_assignment(out: &[Request]) -> &Assignment {
    for request in out {
        if let Request::Held(engine::Peer::Hosting(Assemble::Claimed(value))) = request
            && let ClaimedRun::Agent { assignment, .. } = &value.run
        {
            return assignment;
        }
    }
    panic!("held agent assignment: {out:?}");
}

fn prepared(out: &[Request], task: u64) -> u64 {
    assert!(parts_asks(out).is_empty(), "no workspace asks for a workspace-less run");
    let runs = claimed(out);
    let [run] = runs.as_slice() else { panic!("one claimed run in this decision: {out:?}") };
    assert_eq!(run.task, task);
    run.attempt
}

const FIRST_WORKSPACE: Token = Token::new(7);
const SECOND_WORKSPACE: Token = Token::new(9);

fn items(part: Token, size: u32, holds: Box<[tasks::Name]>, credentials: Box<[u32]>) -> parts::Workspace {
    parts::Workspace::Items(parts::Items {
        optional: Box::new([]),
        guide_limit: 0,
        token: part,
        size,
        writes: Box::new([]),
        holds,
        credentials,
    })
}

#[test]
fn the_planned_attempt_and_ordered_workspace_reach_the_agent_claim() {
    let one = tasks::Name { connector: 1, path: Box::new([b"first".as_slice().into()]) };
    let two = tasks::Name { connector: 2, path: Box::new([b"second".as_slice().into()]) };
    let (mut engine, env) = agent_with_holds(
        &[1, 2],
        6,
        Box::new([
            tasks::Holding::Write { resource: one.clone(), kind: 1, idle_bound: None },
            tasks::Holding::Write { resource: two.clone(), kind: 1, idle_bound: None },
        ]),
    );
    let out = finish_index(&mut engine, &env, TASK);
    let [(1, parts::Ask::Plan(first)), (2, parts::Ask::Plan(second))] = parts_asks(&out).as_slice() else {
        panic!("both planners receive the preparation: {out:?}");
    };
    assert_eq!(first, second);
    let context = test_access::core(&engine).tasks.run_context(TASK).unwrap();
    assert_eq!(first.attempt, test_access::core(&engine).preparation.attempt(TASK).unwrap());
    assert!(first.attempt > context.previous_attempt);
    assert_eq!(first.executor, context.executor);
    assert_eq!(first.spec, context.spec);
    assert_eq!(first.saved, context.saved);
    let attempt = first.attempt;
    let second = answer(
        &mut engine,
        &env,
        2,
        parts::Up::Planned {
            task: TASK,
            sections: Box::new([]),
            workspace: items(SECOND_WORKSPACE, 19, Box::new([two.clone()]), Box::new([])),
        },
    );
    assert!(second.is_empty(), "a single answer does not finish planning");
    let first = answer(
        &mut engine,
        &env,
        1,
        parts::Up::Planned {
            task: TASK,
            sections: pair(),
            workspace: items(FIRST_WORKSPACE, 11, Box::new([one.clone()]), Box::new([])),
        },
    );
    assert!(now(&first).is_empty(), "the joined workspace stays with the gathering brief");
    sized(&mut engine, &env, TASK, HOME, 8);
    let out = sized(&mut engine, &env, TASK, PULL, 9);
    let [(1, parts::Ask::Claim { request, .. }), (2, parts::Ask::Claim { request: second, .. })] =
        parts_asks(&out).as_slice()
    else {
        panic!("two workspace claims: {out:?}")
    };
    assert_eq!(request, second);
    let request = *request;
    assert_eq!(
        parts_asks(&out).as_slice(),
        [
            (
                1,
                &parts::Ask::Claim {
                    request,
                    task: TASK,
                    attempt,
                    part: FIRST_WORKSPACE,
                    requester: tasks::Party::Task(1),
                    executor: tasks::Executor::Agent { charter: 1 },
                    optional: Box::new([]),
                }
            ),
            (
                2,
                &parts::Ask::Claim {
                    request,
                    task: TASK,
                    attempt,
                    part: SECOND_WORKSPACE,
                    requester: tasks::Party::Task(1),
                    executor: tasks::Executor::Agent { charter: 1 },
                    optional: Box::new([]),
                }
            ),
        ]
    );
    assert!(claimed(&out).is_empty());
    assert_eq!(
        test_access::core(&engine).tasks.task(TASK).unwrap().phase,
        tasks::Phase::Active(tasks::Active::Preparing)
    );
    let key = CallKey { task: TASK, attempt: attempt.checked_sub(1).unwrap(), completion: 1, position: 0 };
    let call = SettledCall {
        serial: 1,
        tool: b"read".as_slice().into(),
        answer: SettledAnswer::Host { error: false, body: b"earlier answer".as_slice().into() },
    };
    engine.core.calls.seed_decision(key, CallPart::Unavailable);
    engine.core.calls.seed_settled(key, call.clone());
    assert!(judged(&mut engine, &env, 2, request, SECOND_WORKSPACE, true).is_empty(), "all claims must answer");
    let out = judged(&mut engine, &env, 1, request, FIRST_WORKSPACE, true);
    drop(finish_decision(&mut engine.core, &env));
    assert_eq!(
        parts_asks(&out).as_slice(),
        [
            (
                1,
                &parts::Ask::Claimed {
                    task: TASK,
                    attempt,
                    part: FIRST_WORKSPACE,
                    requester: tasks::Party::Task(1),
                    executor: tasks::Executor::Agent { charter: 1 },
                    optional: Box::new([]),
                }
            ),
            (
                2,
                &parts::Ask::Claimed {
                    task: TASK,
                    attempt,
                    part: SECOND_WORKSPACE,
                    requester: tasks::Party::Task(1),
                    executor: tasks::Executor::Agent { charter: 1 },
                    optional: Box::new([]),
                }
            ),
        ]
    );
    let runs = claimed(&out);
    let [run] = runs.as_slice() else { panic!("one held claim: {out:?}") };
    assert_eq!((run.task, run.attempt), (TASK, attempt));
    assert_eq!(
        run.workspace.as_ref(),
        [
            parts::PartRef { connector: 1, part: FIRST_WORKSPACE, size: 11 },
            parts::PartRef { connector: 2, part: SECOND_WORKSPACE, size: 19 },
        ]
    );
    let ClaimedRun::Agent { assignment, kinds, version, .. } = &run.run else { panic!("agent") };
    assert_eq!(*kinds, jig_domain_fleet::Kinds::Workers);
    assert_eq!(*version, test_access::core(&engine).charter_version(TASK).unwrap());
    assert_eq!(assignment.answered.as_ref(), [Settled { key, call }]);
    assert_eq!(assignment.brief.len(), 4);
    let row = test_access::core(&engine).tasks.task(TASK).unwrap();
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
    assert_eq!(row.numbers.reserved, assignment.run.budget);
    for name in [&one, &two] {
        assert_eq!(
            test_access::core(&engine).tasks.writer(name).expect("planned writer").writer,
            tasks::Writer::Run { task: TASK, attempt }
        );
    }
}

fn judged(
    engine: &mut Engine,
    env: &Env<Limits>,
    connector: u16,
    request: Token,
    part: Token,
    taken: bool,
) -> Box<[Request]> {
    answer(engine, env, connector, parts::Up::Claim { request, part, taken })
}

fn awaiting_claim() -> (Engine, Env<Limits>, Token) {
    let (mut engine, env) = agent(&[SERVING, 2], 6);
    let out = finish_index(&mut engine, &env, TASK);
    let [(SERVING, parts::Ask::Plan(context)), (2, parts::Ask::Plan(_))] = parts_asks(&out).as_slice() else {
        panic!("plans")
    };
    let attempt = context.attempt;
    answer(
        &mut engine,
        &env,
        SERVING,
        parts::Up::Planned {
            task: TASK,
            sections: pair(),
            workspace: items(FIRST_WORKSPACE, 7, Box::new([]), Box::new([])),
        },
    );
    answer(
        &mut engine,
        &env,
        2,
        parts::Up::Planned {
            task: TASK,
            sections: Box::new([]),
            workspace: items(SECOND_WORKSPACE, 0, Box::new([]), Box::new([])),
        },
    );
    sized(&mut engine, &env, TASK, HOME, 8);
    let out = sized(&mut engine, &env, TASK, PULL, 9);
    let [
        (SERVING, parts::Ask::Claim { request, attempt: named, part: FIRST_WORKSPACE, .. }),
        (2, parts::Ask::Claim { request: second, part: SECOND_WORKSPACE, .. }),
    ] = parts_asks(&out).as_slice()
    else {
        panic!("workspace claims: {out:?}")
    };
    assert_eq!(request, second);
    assert_eq!(*named, attempt);
    (engine, env, *request)
}

#[test]
fn a_connector_refusal_pauses_without_a_try_and_drops_the_workspace_and_sections() {
    let (mut engine, env, request) = awaiting_claim();
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, false);
    drop(finish_decision(&mut engine.core, &env));
    assert_eq!(
        parts_asks(&out).as_slice(),
        [
            (SERVING, &parts::Ask::Drop { task: TASK, part: FIRST_WORKSPACE }),
            (2, &parts::Ask::Drop { task: TASK, part: SECOND_WORKSPACE }),
            (SERVING, &parts::Ask::Drop { task: TASK, part: HOME }),
            (SERVING, &parts::Ask::Drop { task: TASK, part: PULL }),
        ]
    );
    assert!(claimed(&out).is_empty());
    assert!(now(&out).is_empty());
    let row = test_access::core(&engine).tasks.task(TASK).unwrap();
    let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = row.phase else { panic!("paused preparation") };
    let Some(tasks::RetryNotice::Refused { count: 1, reason: Some(reason) }) = &row.run().unwrap().retry_notice else {
        panic!("the refusal is remembered");
    };
    assert_eq!(reason.as_ref(), b"claim: refused");
    assert_eq!(row.attempt, 0);
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(row.numbers.reserved, 0);
    assert!(test_access::core(&engine).runs.proof(TASK).is_none());
}

#[test]
fn a_workspace_claim_is_outstanding_until_the_connector_answers() {
    use crate::judgements::Subject;

    let (mut engine, env, request) = awaiting_claim();
    assert_eq!(
        test_access::core(&engine).decision.judgements().outstanding(),
        Some((SERVING, Subject::Claim { request, part: FIRST_WORKSPACE }))
    );
    assert!(judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true).is_empty());
    assert_eq!(
        test_access::core(&engine).decision.judgements().outstanding(),
        Some((2, Subject::Claim { request, part: SECOND_WORKSPACE }))
    );
    drop(judged(&mut engine, &env, 2, request, SECOND_WORKSPACE, true));
    assert_eq!(test_access::core(&engine).decision.judgements().outstanding(), None);
}

#[test]
fn a_claim_answer_cannot_resume_a_stale_or_different_flight() {
    use core::hash::{BuildHasher as _, BuildHasherDefault};
    use std::hash::DefaultHasher;

    let hash = BuildHasherDefault::<DefaultHasher>::default();
    for taken in [true, false] {
        let (mut engine, env, request) = awaiting_claim();
        let party = engine.core.flights.fly(Flight::Party { request: Token::new(TASK) });
        let before = hash.hash_one(&engine.core);
        assert!(judged(&mut engine, &env, SERVING, party, FIRST_WORKSPACE, taken).is_empty());
        assert_eq!(hash.hash_one(&engine.core), before, "another kind leaves both flights alone");
        let Some(Flight::Party { .. }) = engine.core.flights.get(skein_lib::Id::from_token(party)) else {
            panic!("the party request remains live");
        };

        if taken {
            assert!(judged(&mut engine, &env, 2, request, SECOND_WORKSPACE, true).is_empty());
        }
        let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, taken);
        assert_eq!(claimed(&out).len(), u32::from(taken));
        assert!(engine.core.flights.get(skein_lib::Id::from_token(request)).is_none());
        let after = hash.hash_one(&engine.core);
        assert!(judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, taken).is_empty());
        assert!(judged(&mut engine, &env, 2, request, SECOND_WORKSPACE, true).is_empty());
        assert_eq!(hash.hash_one(&engine.core), after, "an ended claim cannot resume again");
        drop(finish_decision(&mut engine.core, &env));
    }
}

const WORKSPACE_READ: u16 = 2;
const WORKSPACE_WRITE: u16 = 5;
const SINGLE_WRITE: u32 = 1;
const REQUIRED_AND_OPTIONAL: u32 = 2;
const OWNER_TASK: u64 = 1;
const IN_FLIGHT: u64 = 1;

fn workspace_name(word: &[u8]) -> tasks::Name {
    tasks::Name { connector: SERVING, path: Box::new([word.into()]) }
}

fn workspace_agent(kind: u16, writes: u32, holdings: u32) -> (Engine, Env<Limits>, tasks::Name) {
    let (mut core, mut limits) = tree_core_with_sections(&[SERVING], limits().brief);
    limits.authority.writes = writes;
    limits.authority.grants = REQUIRED_AND_OPTIONAL;
    limits.tasks.holdings = holdings;
    let grant = |kind| authority::Grant {
        connector: SERVING,
        kind,
        pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Open(Box::new([])) },
    };
    let mut rules = core.authority.rules().clone();
    rules.ceiling.grants = Box::new([grant(WORKSPACE_READ), grant(WORKSPACE_WRITE)]);
    let mut policy = core.authority.policy(1).unwrap().clone();
    policy.ceiling.grants = rules.ceiling.grants.clone();
    policy.roles[0].authority.grants = Box::new([grant(kind)]);
    core.authority = authority::Domain::new(rules, limits.authority).unwrap();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut Queue::uncapped());
    let slot = workspace_name(b"writer");
    let (engine, env) = ready_agent(
        core,
        &limits,
        Box::new([tasks::Holding::Write { resource: slot.clone(), kind: 1, idle_bound: None }]),
    );
    (engine, env, slot)
}

fn write_plan(
    engine: &mut Engine,
    env: &Env<Limits>,
    required: Option<authority::Write>,
    holds: Box<[tasks::Name]>,
    optional: Box<[parts::OptionalWrite]>,
) -> Box<[Request]> {
    let writes: Box<[authority::Write]> = match required {
        Some(required) => Box::new([required]),
        None => Box::new([]),
    };
    answer(
        engine,
        env,
        SERVING,
        parts::Up::Planned {
            task: TASK,
            sections: Box::new([]),
            workspace: parts::Workspace::Items(parts::Items {
                token: FIRST_WORKSPACE,
                size: 0,
                guide_limit: 0,
                writes,
                holds,
                optional,
                credentials: Box::new([]),
            }),
        },
    )
}

fn offer_optional(
    engine: &mut Engine,
    env: &Env<Limits>,
    write: &authority::Write,
    slot: &tasks::Name,
) -> Box<[Request]> {
    write_plan(
        engine,
        env,
        None,
        Box::new([]),
        Box::new([parts::OptionalWrite { write: write.clone(), hold: Some(slot.clone()) }]),
    )
}

fn claim_choice(out: &[Request], expected: &[bool]) -> (Token, u64) {
    let asks = parts_asks(out);
    let [(SERVING, parts::Ask::Claim { request, task: TASK, attempt, part: FIRST_WORKSPACE, optional, .. })] =
        asks.as_slice()
    else {
        panic!("the workspace asks for its claim: {out:?}");
    };
    assert_eq!(optional.as_ref(), expected, "the connector is asked to take only the kept writes");
    (*request, *attempt)
}

fn assert_claimed_choice(engine: &Engine, out: &[Request], attempt: u64, expected: &[bool]) {
    let asks = parts_asks(out);
    let [(SERVING, parts::Ask::Claimed { task: TASK, attempt: named, part: FIRST_WORKSPACE, optional, .. })] =
        asks.as_slice()
    else {
        panic!("the workspace is told of its claim: {out:?}");
    };
    assert_eq!((*named, optional.as_ref()), (attempt, expected));
    assert_eq!(claimed(out).len(), 1);
    assert_eq!(
        test_access::core(engine).tasks.task(TASK).unwrap().phase,
        tasks::Phase::Active(tasks::Active::Claimed { attempt })
    );
}

#[test]
fn optional_writes_follow_grants_without_holding_the_run() {
    for (kind, kept) in [(WORKSPACE_READ, false), (WORKSPACE_WRITE, true)] {
        let (mut engine, env, slot) = workspace_agent(kind, SINGLE_WRITE, SINGLE_WRITE);
        finish_index(&mut engine, &env, TASK);
        let write = workspace_write(&workspace_name(b"effect"), WORKSPACE_WRITE);
        let out = offer_optional(&mut engine, &env, &write, &slot);
        let (request, attempt) = claim_choice(&out, &[kept]);
        let expected = if kept { core::slice::from_ref(&write) } else { &[] };
        assert_eq!(test_access::core(&engine).preparation.workspaces().get(&TASK).unwrap().writes.as_ref(), expected);
        let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
        assert_claimed_choice(&engine, &out, attempt, &[kept]);
        let owner = match test_access::core(&engine).tasks.writer(&slot) {
            Some(writer) => Some(writer.writer),
            None => None,
        };
        assert_eq!(owner, kept.then_some(tasks::Writer::Run { task: TASK, attempt }));
    }
}

#[test]
fn a_busy_optional_writer_does_not_wait_the_run() {
    let (mut engine, env, slot) = workspace_agent(WORKSPACE_WRITE, SINGLE_WRITE, SINGLE_WRITE);
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::EffectInFlight {
            task: OWNER_TASK,
            resource: slot.clone(),
            entry: IN_FLIGHT,
            reply_to: ReplyTo::new(Token::new(IN_FLIGHT)),
        },
    );
    finish_index(&mut engine, &env, TASK);
    let out = offer_optional(&mut engine, &env, &workspace_write(&workspace_name(b"effect"), WORKSPACE_WRITE), &slot);
    let (request, attempt) = claim_choice(&out, &[false]);
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
    assert_claimed_choice(&engine, &out, attempt, &[false]);
    assert_eq!(
        test_access::core(&engine).tasks.writer(&slot).unwrap().writer,
        tasks::Writer::Effect { entry: IN_FLIGHT }
    );
}

#[test]
fn a_writer_wait_lands_the_claim_and_restores_the_previous_proof() {
    let (mut engine, env, slot) = workspace_agent(WORKSPACE_WRITE, SINGLE_WRITE, SINGLE_WRITE);
    let previous = fresh(&mut engine.core.counters, Family::Run).expect("previous attempt number");
    let proof = RunProof::claimed(TASK, previous, previous, None, fleet::HostKind::Worker);
    assert!(engine.core.runs.proof(TASK).is_none());
    engine.core.runs.seed_proof(TASK, proof.clone());
    finish_index(&mut engine, &env, TASK);
    let write = workspace_write(&workspace_name(b"effect"), WORKSPACE_WRITE);
    let out = write_plan(&mut engine, &env, Some(write), Box::new([slot.clone()]), Box::new([]));
    let (request, attempt) = claim_choice(&out, &[]);
    assert!(engine.core.current_proof(TASK, attempt));
    assert!(!engine.core.flights.idle());
    assert_ne!(request, Token::new(TASK));

    // The writer is free at plan admission but busy when tasks takes the slot.
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::EffectInFlight {
            task: OWNER_TASK,
            resource: slot.clone(),
            entry: IN_FLIGHT,
            reply_to: ReplyTo::new(Token::new(IN_FLIGHT)),
        },
    );
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
    assert!(claimed(&out).is_empty());
    assert_eq!(drops(&out, TASK).as_slice(), [FIRST_WORKSPACE]);
    let [Request::Now(Peer::Application(application::Out::BriefFailed { task: TASK, failure }))] = now(&out).as_slice()
    else {
        panic!("the writer wait routes as a failed preparation: {out:?}")
    };
    assert_eq!(failure.reason().as_ref(), b"claim: refused");
    assert!(engine.core.flights.get(skein_lib::Id::from_token(request)).is_none());
    assert!(engine.core.flights.idle());
    assert_eq!(engine.core.runs.proof(TASK), Some(&proof));
    assert!(!engine.core.runs.replacement_pending(TASK));
    assert_eq!(engine.core.tasks.writer(&slot).unwrap().writer, tasks::Writer::Effect { entry: IN_FLIGHT });
    let row = engine.core.tasks.task(TASK).unwrap();
    let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = row.phase else { panic!("paused preparation") };
    assert_eq!(row.tries(), tasks::Tries::NONE);
    drop(finish_decision(&mut engine.core, &env));
}

fn activate(engine: &mut Engine, env: &Env<Limits>) -> Box<[Request]> {
    assert_eq!(due(engine, env.now, env.wall, engine::Admit::All), Some(Timer::Activate));
    let mut out = Queue::uncapped();
    engine::fire(engine, env, Timer::Activate, &mut out);
    out.into_boxed()
}

const BLOCKER: Token = Token::new(1);
const BLOCKING_RUN: Token = Token::new(100);

fn fill_worker(engine: &mut Engine, env: &Env<Limits>) -> Token {
    let placement = engine.core.run_choice(TASK).expect("an eligible slot").placement;
    let fleet_env = env.with(env.limits.fleet);
    let mut fleet_out = Queue::uncapped();
    fleet::step(
        &mut engine.core.fleet,
        &fleet_env,
        fleet::Event::Start {
            reply_to: ReplyTo::new(BLOCKER),
            run: BLOCKER,
            attempt: BLOCKING_RUN,
            workstream: BLOCKER.raw(),
            kinds: fleet::Kinds::Workers,
            version: fleet::Version { charter: 1, revision: 1 },
            placement: Some(placement),
            assignment: fleet::Assignment { turns: BLOCKER, answered: BLOCKER },
            grants: Box::new([]),
        },
        &mut fleet_out,
    );
    fleet::resume(&mut engine.core.fleet, &fleet_env, true, &mut fleet_out);
    assert!(!engine.core.fleet.placement_available(placement));
    placement.channel
}

fn free_worker(engine: &mut Engine, env: &Env<Limits>, channel: Token) {
    let fleet_env = env.with(env.limits.fleet);
    let mut fleet_out = Queue::uncapped();
    for event in [
        fleet::Event::Answer {
            channel,
            run: BLOCKER,
            attempt: BLOCKING_RUN,
            answer: fleet::Answer::Ended,
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
        },
        fleet::Event::Acknowledge { run: BLOCKER, attempt: BLOCKING_RUN },
    ] {
        fleet::step(&mut engine.core.fleet, &fleet_env, event, &mut fleet_out);
    }
}

#[test]
fn a_full_worker_returns_preparation_to_due_before_planning() {
    let (mut engine, env) = agent(&[SERVING], 6);
    engine.core.lifecycle.set_opened_for_test(true);
    crate::routing::children::remember_due(&mut engine.core, TASK, false);
    let out = activate(&mut engine, &env);
    assert!(notes_load(&out).is_some(), "activation is waiting on the index");
    let abandoned = prepared_attempt(&engine);
    let channel = fill_worker(&mut engine, &env);

    let out = empty_index(&mut engine, &env, out);
    assert!(parts_asks(&out).is_empty(), "readiness never reaches a connector");
    assert!(claimed(&out).is_empty());
    assert_no_claim(&engine.core, TASK);
    let row = engine.core.tasks.task(TASK).unwrap();
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(row.retry_notice().is_none());
    assert!(engine.core.preparation.attempt(TASK).is_none());
    assert!(!engine.core.due_ready(env.now, env.wall));
    assert_ne!(due(&engine, env.now, env.wall, engine::Admit::All), Some(Timer::Activate));

    free_worker(&mut engine, &env, channel);
    let out = activate(&mut engine, &env);
    let out = empty_index(&mut engine, &env, out);
    let asks = parts_asks(&out);
    let [(SERVING, parts::Ask::Plan(plan))] = asks.as_slice() else { panic!("one fresh plan: {asks:?}") };
    assert_eq!(plan.task, TASK);
    assert_ne!(plan.attempt, abandoned);
    assert_eq!(plan.write_verdict, contract::effects::Answer::Allow);
    let out = planned(&mut engine, &env, TASK, Box::new([]));
    assert_eq!(prepared(&out, TASK), plan.attempt);
}

#[test]
fn a_run_waiting_for_worker_room_offers_all_pending_words_when_it_prepares_again() {
    let (mut engine, env) = agent(&[SERVING], 6);
    engine.core.lifecycle.set_opened_for_test(true);
    pending_words(&mut engine, &env, 1, b"Go ahead.");
    crate::routing::children::remember_due(&mut engine.core, TASK, false);
    let out = activate(&mut engine, &env);
    let channel = fill_worker(&mut engine, &env);
    let out = empty_index(&mut engine, &env, out);
    assert_eq!(engine.core.tasks.task(TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
    assert!(parts_asks(&out).is_empty());

    pending_words(&mut engine, &env, 2, b"The work is done.");
    free_worker(&mut engine, &env, channel);
    let out = activate(&mut engine, &env);
    let out = empty_index(&mut engine, &env, out);
    let asks = parts_asks(&out);
    let [(SERVING, parts::Ask::Plan(plan))] = asks.as_slice() else { panic!("one fresh plan: {asks:?}") };
    let out = planned(&mut engine, &env, TASK, Box::new([]));
    let assignment = brief_assignment(&out);
    assert_eq!(assignment.attempt, plan.attempt);
    let mut offered = List::with_capacity(env.limits.tasks.run_inbox);
    for word in &assignment.messages {
        offered.push(word.words.as_ref()).expect("bounded run inbox");
    }
    assert_eq!(offered.as_slice(), [b"Go ahead.".as_slice(), b"The work is done.".as_slice()]);
}

fn pending_words(engine: &mut Engine, env: &Env<Limits>, number: u64, words: &[u8]) {
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::Message {
            reply_to: ReplyTo::new(Token::new(number)),
            project: 1,
            operation: tasks::Message {
                task: TASK,
                word: tasks::Word {
                    forced: false,
                    number,
                    from: tasks::Party::Task(OWNER_TASK),
                    kind: tasks::MessageKind::Words,
                    words: words.into(),
                    at: env.wall,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                },
            },
        },
    );
}

fn prepared_attempt(engine: &Engine) -> u64 {
    assert_eq!(engine.core.tasks.task(TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
    engine.core.preparation.attempt(TASK).expect("an in-flight preparation")
}

#[test]
fn a_required_write_refusal_still_holds_the_task() {
    let (mut engine, env, slot) = workspace_agent(WORKSPACE_READ, REQUIRED_AND_OPTIONAL, SINGLE_WRITE);
    finish_index(&mut engine, &env, TASK);
    let out = write_plan(
        &mut engine,
        &env,
        Some(workspace_write(&workspace_name(b"required"), WORKSPACE_WRITE)),
        Box::new([]),
        Box::new([parts::OptionalWrite {
            write: workspace_write(&workspace_name(b"optional"), WORKSPACE_READ),
            hold: Some(slot),
        }]),
    );
    assert_eq!(parts_asks(&out).as_slice(), [(SERVING, &parts::Ask::Drop { task: TASK, part: FIRST_WORKSPACE })]);
    assert_effects_hold(&engine);
}

const JOB_TASK: u64 = 1;
const JOB_REQUESTER: u64 = 2;
const SIBLING_HOLDER: u64 = 3;
const JOB_TREE_TASKS: u32 = 3;
const JOB_DELEGATES: u32 = 2;
// The requester receives lifecycle and hold notices for two delegates.
const JOB_REQUESTER_MESSAGES: u32 = 16;
const JOB_REQUESTER_INBOX_BYTES: u32 = 2_048;

fn sibling_holds_a_job_write() -> (Engine, Env<Limits>, tasks::Name) {
    let mut limits = limits();
    limits.tasks.tasks = JOB_TREE_TASKS;
    limits.tasks.project_tasks = JOB_TREE_TASKS;
    limits.tasks.tree_tasks = JOB_TREE_TASKS;
    limits.tasks.delegates = JOB_DELEGATES;
    limits.tasks.inbox_messages = JOB_REQUESTER_MESSAGES;
    limits.tasks.inbox_bytes = JOB_REQUESTER_INBOX_BYTES;
    let resource = workspace_name(b"writer");
    let (mut core, limits) = jobs::ready_job(Box::new([resource.clone()]), &limits);
    let mut sibling = new_row(&core, SIBLING_HOLDER, tasks::Funder::Task(JOB_REQUESTER), None);
    sibling.holdings = core.tasks.task(JOB_REQUESTER).unwrap().holdings.clone();
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(JOB_REQUESTER), Box::new([sibling]));
    crate::routing::children::remember_due(&mut core, JOB_TASK, false);
    (Engine::from_core(core), Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, resource)
}

fn required_job_plan(engine: &mut Engine, env: &Env<Limits>, resource: &tasks::Name) -> Box<[Request]> {
    answer(
        engine,
        env,
        SERVING,
        parts::Up::Planned {
            task: JOB_TASK,
            sections: Box::new([]),
            workspace: items(FIRST_WORKSPACE, 0, Box::new([resource.clone()]), Box::new([])),
        },
    )
}

fn previous_proof(engine: &mut Engine, task: u64) -> RunProof {
    let previous = fresh(&mut engine.core.counters, Family::Run).expect("previous attempt number");
    let proof = RunProof::claimed(task, previous, previous, None, fleet::HostKind::Worker);
    engine.core.runs.seed_proof(task, proof.clone());
    proof
}

#[test]
fn a_siblings_required_writer_holds_the_job_before_claim() {
    const BACKOFF_WINDOWS: u64 = 3;
    let (mut engine, mut env, resource) = sibling_holds_a_job_write();
    let proof = previous_proof(&mut engine, JOB_TASK);
    activate(&mut engine, &env);
    let out = required_job_plan(&mut engine, &env, &resource);
    assert_eq!(parts_asks(&out).as_slice(), [(SERVING, &parts::Ask::Drop { task: JOB_TASK, part: FIRST_WORKSPACE })]);
    assert!(claimed(&out).is_empty());
    assert_preparation_hold(
        &engine,
        JOB_TASK,
        b"Required write is not held by this task or an ancestor; held by task 3: connector 1/writer",
    );
    assert_eq!(engine.core.runs.proof(JOB_TASK), Some(&proof));
    assert!(!engine.core.runs.replacement_pending(JOB_TASK));
    assert!(engine.core.tasks.writer(&resource).is_none());

    let elapsed = env.limits.tasks.retries.transient.max.as_nanos().checked_mul(BACKOFF_WINDOWS).unwrap();
    env.now = env.now.saturating_add(Duration::from_nanos(elapsed));
    env.wall = Wall::from_nanos(env.wall.as_nanos().checked_add(elapsed).unwrap());
    let mut out = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Tasks, &mut out);
    assert!(parts_asks(&out.into_boxed()).is_empty());
    assert_ne!(due(&engine, env.now, env.wall, engine::Admit::All), Some(Timer::Activate));
    assert_effects_hold_for(&engine.core, JOB_TASK);
}

#[test]
fn releasing_the_jobs_hold_prepares_with_its_new_holder() {
    let (mut engine, env, resource) = sibling_holds_a_job_write();
    activate(&mut engine, &env);
    let abandoned = engine.core.preparation.attempt(JOB_TASK).unwrap();
    required_job_plan(&mut engine, &env, &resource);
    let holding = engine.core.tasks.task(SIBLING_HOLDER).unwrap().holdings.first().unwrap().clone();
    // The failed sibling hands the resource back to the tree's root, above the job.
    for event in [
        tasks::Event::Fail {
            reply_to: ReplyTo::new(Token::new(SIBLING_HOLDER)),
            by: tasks::Party::Deployment { project: 1 },
            operation: tasks::Fail { task: SIBLING_HOLDER, reason: b"Sibling failed".as_slice().into() },
        },
        tasks::Event::EffectsSettled { task: SIBLING_HOLDER },
        tasks::Event::Retained { task: SIBLING_HOLDER, root: JOB_REQUESTER, holding },
    ] {
        send_task(&mut engine.core, &env.limits, event);
    }
    let mut out = Queue::uncapped();
    step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Tasks(tasks::Event::Release {
            reply_to: ReplyTo::new(Token::new(JOB_TASK)),
            by: tasks::Party::Task(JOB_REQUESTER),
            operation: tasks::Release { task: JOB_TASK, revision: None, again: None, message: None },
        }),
        &mut out,
    );
    let out = activate(&mut engine, &env);
    let [(SERVING, parts::Ask::Plan(plan))] = parts_asks(&out).as_slice() else { panic!("a fresh job plan: {out:?}") };
    assert_eq!(plan.task, JOB_TASK);
    assert!(plan.attempt > abandoned);
    let out = required_job_plan(&mut engine, &env, &resource);
    let [(SERVING, parts::Ask::Claim { request, attempt, task: JOB_TASK, part: FIRST_WORKSPACE, .. })] =
        parts_asks(&out).as_slice()
    else {
        panic!("the fresh plan can claim: {out:?}");
    };
    assert_eq!(*attempt, plan.attempt);
    let out = judged(&mut engine, &env, SERVING, *request, FIRST_WORKSPACE, true);
    assert_eq!(claimed(&out).len(), 1);
    let row = engine.core.tasks.task(JOB_TASK).unwrap();
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt: *attempt }));
    assert_eq!(
        engine.core.tasks.writer(&resource).unwrap().writer,
        tasks::Writer::Run { task: JOB_TASK, attempt: *attempt }
    );
}

#[test]
fn an_unheld_required_writer_holds_the_agent_before_claim() {
    let (mut engine, env) = agent(&[SERVING], 6);
    let resource = workspace_name(b"unheld");
    finish_index(&mut engine, &env, TASK);
    let out = answer(
        &mut engine,
        &env,
        SERVING,
        parts::Up::Planned {
            task: TASK,
            sections: pair(),
            workspace: items(FIRST_WORKSPACE, 0, Box::new([resource.clone()]), Box::new([])),
        },
    );
    assert!(drops(&out, TASK).is_empty());
    sized(&mut engine, &env, TASK, HOME, 8);
    let out = sized(&mut engine, &env, TASK, PULL, 9);
    assert_eq!(drops(&out, TASK).as_slice(), [FIRST_WORKSPACE, HOME, PULL]);
    assert_eq!(parts_asks(&out).len(), 3, "only the workspace and sections are dropped");
    assert!(claimed(&out).is_empty());
    assert_preparation_hold(
        &engine,
        TASK,
        b"Required write is not held by this task or an ancestor; no task holds it: connector 1/unheld",
    );
    assert!(engine.core.tasks.writer(&resource).is_none());
    assert!(engine.core.runs.proof(TASK).is_none());
}

#[test]
fn a_tasks_child_write_refusal_holds_instead_of_pausing() {
    let (mut engine, env, slot) = workspace_agent(WORKSPACE_WRITE, SINGLE_WRITE, SINGLE_WRITE);
    let proof = previous_proof(&mut engine, TASK);
    finish_index(&mut engine, &env, TASK);
    let out = write_plan(&mut engine, &env, None, Box::new([slot.clone()]), Box::new([]));
    let (request, _) = claim_choice(&out, &[]);

    // Access to the writer changes after the connector is asked, without changing
    // the run's other admission facts. Only the tasks child's final check sees it.
    send_task(
        &mut engine.core,
        &env.limits,
        tasks::Event::ResourceAccess { project: 1, name: slot.clone(), access: tasks::ResourceAccess::Context },
    );
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
    assert_eq!(parts_asks(&out).as_slice(), [(SERVING, &parts::Ask::Drop { task: TASK, part: FIRST_WORKSPACE })]);
    assert!(claimed(&out).is_empty());
    assert!(now(&out).is_empty(), "the refusal is a hold, not a preparation pause");
    assert_preparation_hold(&engine, TASK, b"The claim's writes were refused");
    assert!(engine.core.flights.get(skein_lib::Id::from_token(request)).is_none());
    assert_eq!(engine.core.runs.proof(TASK), Some(&proof));
    assert!(!engine.core.runs.replacement_pending(TASK));
    assert!(engine.core.tasks.writer(&slot).is_none());
    drop(finish_decision(&mut engine.core, &env));
}

fn required_and_optional_plan(writes: u32, holds: u32) -> (Engine, Env<Limits>, Box<[Request]>) {
    let (mut engine, env, slot) = workspace_agent(WORKSPACE_WRITE, writes, holds);
    finish_index(&mut engine, &env, TASK);
    let out = write_plan(
        &mut engine,
        &env,
        Some(workspace_write(&workspace_name(b"required"), WORKSPACE_WRITE)),
        Box::new([slot.clone()]),
        Box::new([parts::OptionalWrite {
            write: workspace_write(&workspace_name(b"optional"), WORKSPACE_WRITE),
            hold: Some(slot),
        }]),
    );
    (engine, env, out)
}

#[test]
fn required_and_optional_writes_fit_at_both_bounds() {
    let (mut engine, env, out) = required_and_optional_plan(REQUIRED_AND_OPTIONAL, REQUIRED_AND_OPTIONAL);
    let (request, attempt) = claim_choice(&out, &[true]);
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
    assert_claimed_choice(&engine, &out, attempt, &[true]);
}

#[test]
fn optional_writes_and_holds_count_towards_planned_bounds() {
    for (writes, holds) in [(SINGLE_WRITE, REQUIRED_AND_OPTIONAL), (REQUIRED_AND_OPTIONAL, SINGLE_WRITE)] {
        let (engine, _, out) = required_and_optional_plan(writes, holds);
        assert_eq!(parts_asks(&out).as_slice(), [(SERVING, &parts::Ask::Drop { task: TASK, part: FIRST_WORKSPACE })]);
        assert_effects_hold(&engine);
    }
}

#[test]
fn claim_rechecks_kept_optional_writes_before_taking_slots() {
    let (mut engine, env, slot) = workspace_agent(WORKSPACE_WRITE, SINGLE_WRITE, SINGLE_WRITE);
    finish_index(&mut engine, &env, TASK);
    let checked = workspace_name(b"effect");
    let write = workspace_write(&checked, WORKSPACE_WRITE);
    let out = offer_optional(&mut engine, &env, &write, &slot);
    let (request, attempt) = claim_choice(&out, &[true]);
    crate::effects::resources::role(&mut engine.core, &env.limits, 1, checked, connector::ResourceRole::Context);
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
    drop(finish_decision(&mut engine.core, &env));
    assert_eq!(parts_asks(&out).as_slice(), [(SERVING, &parts::Ask::Drop { task: TASK, part: FIRST_WORKSPACE })]);
    assert!(claimed(&out).is_empty());
    assert!(test_access::core(&engine).tasks.writer(&slot).is_none());
    let row = test_access::core(&engine).tasks.task(TASK).unwrap();
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), tasks::Tries::NONE);

    let out = finish_index(&mut engine, &env, TASK);
    let [(SERVING, parts::Ask::Plan(fresh))] = parts_asks(&out).as_slice() else { panic!("new plan: {out:?}") };
    assert!(fresh.attempt > attempt);
    let out = offer_optional(&mut engine, &env, &write, &slot);
    let (request, fresh) = claim_choice(&out, &[false]);
    let out = judged(&mut engine, &env, SERVING, request, FIRST_WORKSPACE, true);
    assert_claimed_choice(&engine, &out, fresh, &[false]);
}

#[test]
fn excessive_joined_credentials_hold_the_task_and_drop_each_workspace() {
    let (mut engine, mut env) = agent(&[1, 2], 6);
    env.limits.accounts.credentials = 1;
    finish_index(&mut engine, &env, TASK);
    let waiting = answer(
        &mut engine,
        &env,
        2,
        parts::Up::Planned {
            task: TASK,
            sections: Box::new([]),
            workspace: items(SECOND_WORKSPACE, 1, Box::new([]), Box::new([8])),
        },
    );
    assert!(waiting.is_empty(), "each plan fits alone");
    let out = answer(
        &mut engine,
        &env,
        1,
        parts::Up::Planned {
            task: TASK,
            sections: Box::new([]),
            workspace: items(FIRST_WORKSPACE, 1, Box::new([]), Box::new([7])),
        },
    );
    assert_eq!(
        parts_asks(&out).as_slice(),
        [
            (1, &parts::Ask::Drop { task: TASK, part: FIRST_WORKSPACE }),
            (2, &parts::Ask::Drop { task: TASK, part: SECOND_WORKSPACE }),
        ]
    );
    assert_effects_hold(&engine);
}

#[test]
fn a_plan_with_duplicate_part_tokens_holds_for_effects_and_drops_both_occurrences() {
    let (mut engine, env) = agent(&[SERVING], 6);
    finish_index(&mut engine, &env, TASK);
    let out = answer(
        &mut engine,
        &env,
        SERVING,
        parts::Up::Planned { task: TASK, sections: pair(), workspace: items(HOME, 1, Box::new([]), Box::new([])) },
    );
    assert_eq!(drops(&out, TASK).as_slice(), [HOME, PULL, HOME]);
    assert_effects_hold(&engine);
}

fn assert_effects_hold(engine: &Engine) {
    assert_effects_hold_for(&engine.core, TASK);
}

fn assert_effects_hold_for(core: &Core, task: u64) {
    let tasks::Phase::Held { why: tasks::Hold::Effects, .. } = core.tasks.task(task).unwrap().phase else {
        panic!("an unprepared workspace holds the task for its effects");
    };
    assert!(core.preparation.sections().is_empty());
    assert!(core.preparation.workspaces().is_empty());
    assert_no_claim(core, task);
}

fn assert_preparation_hold(engine: &Engine, task: u64, expected: &[u8]) {
    let core = &engine.core;
    assert_effects_hold_for(core, task);
    let row = core.tasks.task(task).unwrap();
    let tasks::Phase::Held { source: Some(source), .. } = &row.phase else { panic!("retained preparation cause") };
    let tasks::HoldSource::Preparation { words } = source.as_ref() else { panic!("a preparation source") };
    assert_eq!(words.as_ref(), expected);
    let public = tasks::hold_words(Some(&core.tasks), row).expect("a held task's public words");
    assert!(public.bytes.starts_with(expected));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(row.retry_notice().is_none());
    assert_eq!((row.attempt, row.numbers.reserved), (0, 0));
    assert!(core.preparation.attempt(task).is_none());
}

pub(super) fn assert_no_claim(core: &Core, task: u64) {
    for (_, flight) in core.flights.iter() {
        if let Flight::Claim(claim) = flight {
            assert_ne!(claim.task, task, "the task has no claim flight");
        }
    }
}

fn sized(engine: &mut Engine, env: &Env<Limits>, task: u64, section: Token, size: u32) -> Box<[Request]> {
    answer(engine, env, SERVING, parts::Up::Sized { task, section, size })
}

fn planned(engine: &mut Engine, env: &Env<Limits>, task: u64, sections: Box<[parts::Section]>) -> Box<[Request]> {
    answer(engine, env, SERVING, parts::Up::Planned { task, sections, workspace: parts::Workspace::None })
}

fn drops(out: &[Request], task: u64) -> List<Token> {
    let mut dropped = List::with_capacity(u32::try_from(out.len()).unwrap());
    for &(connector, ask) in &parts_asks(out) {
        if let parts::Ask::Drop { task: gone, part: section } = ask {
            assert_eq!((connector, *gone), (SERVING, task));
            dropped.push(*section).unwrap();
        }
    }
    dropped
}

fn complete_pair(engine: &mut Engine, env: &Env<Limits>, task: u64) -> u64 {
    finish_index(engine, env, task);
    planned(engine, env, task, pair());
    sized(engine, env, task, HOME, 8);
    prepared(&sized(engine, env, task, PULL, 9), task)
}

#[test]
fn only_a_section_declarer_plans_after_the_notes_index() {
    let (mut engine, env) = agent(&[SERVING], 6);
    let out = finish_index(&mut engine, &env, TASK);
    let [(SERVING, parts::Ask::Plan(plan))] = parts_asks(&out).as_slice() else { panic!("one plan: {out:?}") };
    assert_eq!((plan.task, plan.project, plan.requester, plan.root), (TASK, 1, tasks::Party::Task(1), 1));
    let task = read_brief_part(
        test_access::core(&engine),
        BriefTextLimits {
            parts: env.limits.brief_parts,
            read_bytes: env.limits.brief.read_bytes,
            brief_bytes: env.limits.brief.brief_bytes,
        },
        TASK,
        BriefPart::Spec,
    )
    .unwrap();
    let notes = note_index_text(&List::with_capacity(0), 0, env.limits.brief_core_budgets.notes);
    assert_eq!(
        plan.core.as_ref(),
        [
            parts::Claim {
                size: u32::try_from(task.len()).unwrap(),
                limit: env.limits.brief_core_budgets.task,
                priority: 0,
                required: true
            },
            parts::Claim {
                size: u32::try_from(notes.len()).unwrap(),
                limit: env.limits.brief_core_budgets.notes,
                priority: 4,
                required: false
            },
        ]
    );
    assert_eq!((plan.slots, plan.budget), (4, env.limits.brief.brief_bytes));
    assert!(plan.documents.is_empty());
    assert!(test_access::core(&engine).preparation.workspaces().is_empty());
}

#[test]
fn with_no_planner_the_notes_answer_prepares_the_run() {
    let (mut engine, env) = agent(&[], 6);
    let out = finish_index(&mut engine, &env, TASK);
    assert!(parts_asks(&out).is_empty());
    prepared(&out, TASK);
}

#[test]
fn a_replacement_claim_keeps_a_call_decision_without_a_rendered_answer() {
    let (mut engine, env) = agent(&[], 6);
    let core = &mut engine.core;
    let previous = fresh(&mut core.counters, Family::Run).unwrap();
    let key = CallKey { task: TASK, attempt: previous, completion: 2, position: 1 };
    let part = CallPart::Effect { connector: SERVING, entry: 1, deadline: Wall::EPOCH, outcome: None };
    core.calls.seed_decision(key, part.clone());

    let out = finish_index(&mut engine, &env, TASK);
    let runs = claimed(&out);
    let [run] = runs.as_slice() else { panic!("one held claim: {out:?}") };
    assert!(run.attempt > previous);
    let ClaimedRun::Agent { assignment, unrendered, .. } = &run.run else { panic!("agent") };
    assert!(assignment.answered.is_empty(), "no host-rendered answer is durable yet");
    assert_eq!(unrendered.as_ref(), [(key, part)], "the original call can be answered without making it again");
}

#[test]
fn a_replacement_claim_pairs_settled_answers_with_their_call_parts() {
    let (mut engine, env) = agent(&[], 6);
    let core = &mut engine.core;
    let previous = fresh(&mut core.counters, Family::Run).unwrap();
    let key = CallKey { task: TASK, attempt: previous, completion: 2, position: 1 };
    let unsettled = CallKey { position: 2, ..key };
    let part = CallPart::Sent { message: 19, deferred: false, passed: None, subject: None };
    let pending = CallPart::Effect { connector: SERVING, entry: 1, deadline: Wall::EPOCH, outcome: None };
    core.calls.seed_decision(key, part.clone());
    core.calls.seed_decision(unsettled, pending.clone());
    let call = SettledCall {
        serial: 0,
        tool: b"message".as_slice().into(),
        answer: SettledAnswer::Host { error: false, body: b"sent".as_slice().into() },
    };
    let (call, record) = core.calls.settle(&mut core.counters, &env.limits, key, call).unwrap();
    let record = record.expect("first rendering is kept");
    assert_eq!(record.part, part);

    let out = finish_index(&mut engine, &env, TASK);
    let runs = claimed(&out);
    let [run] = runs.as_slice() else { panic!("one held claim: {out:?}") };
    assert!(run.attempt > previous);
    let ClaimedRun::Agent { assignment, settled_parts, unrendered, .. } = &run.run else { panic!("agent") };
    assert_eq!(assignment.answered.as_ref(), [Settled { key, call }]);
    assert_eq!(settled_parts.as_ref(), [(key, record.part)]);
    assert_eq!(unrendered.as_ref(), [(unsettled, pending)]);
}

#[test]
fn a_replacement_claim_drops_the_previous_attempts_proof_once() {
    let (mut engine, env) = agent(&[], 6);
    let core = &mut engine.core;
    let previous = fresh(&mut core.counters, Family::Run).expect("previous attempt number");
    let proof = RunProof::claimed(TASK, previous, previous, None, fleet::HostKind::Worker);
    assert!(core.runs.proof(TASK).is_none());
    core.runs.seed_proof(TASK, proof);

    let out = finish_index(&mut engine, &env, TASK);
    let mut dropped = None;
    for request in &out {
        if let Request::Now(Peer::Hosting(Assemble::ProofDropped { task, attempt })) = request {
            assert!(dropped.replace((*task, *attempt)).is_none(), "one drop notice");
        }
    }
    assert_eq!(dropped, Some((TASK, previous)));
    let runs = claimed(&out);
    let [run] = runs.as_slice() else { panic!("one held replacement claim") };
    assert!(test_access::core(&engine).current_proof(TASK, run.attempt));
    assert!(!test_access::core(&engine).current_proof(TASK, previous));
}

#[test]
fn the_last_size_prepares_the_run_with_the_placed_order() {
    let (mut engine, env) = agent(&[SERVING], 6);
    finish_index(&mut engine, &env, TASK);
    let out = planned(&mut engine, &env, TASK, pair());
    let deadline = env.now.saturating_add(env.limits.brief.gather);
    assert_eq!(
        parts_asks(&out).as_slice(),
        [
            (SERVING, &parts::Ask::Gather { task: TASK, section: HOME, budget: env.limits.brief.read_bytes, deadline }),
            (SERVING, &parts::Ask::Gather { task: TASK, section: PULL, budget: env.limits.brief.read_bytes, deadline }),
        ]
    );
    // Answers can land out of placed order.
    assert!(sized(&mut engine, &env, TASK, PULL, 9).is_empty());
    let out = sized(&mut engine, &env, TASK, HOME, 8);
    let brief = &brief_assignment(&out).brief;
    let [task, notes, home, pull] = brief.as_ref() else { panic!("four placed sections: {brief:?}") };
    let brief::GatherPlaced::Core { kind: brief::Core::Task, .. } = task else { panic!("task section first") };
    let brief::GatherPlaced::Core { kind: brief::Core::NotesIndex, .. } = notes else { panic!("notes second") };
    assert_eq!(*home, brief::GatherPlaced::Connector { connector: SERVING, kind: 11, token: HOME, size: 8 });
    assert_eq!(*pull, brief::GatherPlaced::Connector { connector: SERVING, kind: 12, token: PULL, size: 9 });
}

#[test]
fn a_cut_is_an_operation_and_its_size_finishes_the_brief() {
    let (mut engine, env) = agent(&[SERVING], 6);
    finish_index(&mut engine, &env, TASK);
    planned(&mut engine, &env, TASK, Box::new([section(b"home", HOME, 11, 4)]));
    let out = sized(&mut engine, &env, TASK, HOME, 8);
    assert_eq!(parts_asks(&out).as_slice(), [(SERVING, &parts::Ask::Cut { task: TASK, section: HOME, size: 4 })]);
    assert!(now(&out).is_empty());
    let out = sized(&mut engine, &env, TASK, HOME, 3);
    let order = &brief_assignment(&out).brief;
    assert_eq!(
        order.last(),
        Some(&brief::GatherPlaced::Connector { connector: SERVING, kind: 11, token: HOME, size: 3 })
    );
}

#[test]
fn a_required_plan_with_too_few_slots_fails_permanently_and_drops_all_sections() {
    let (mut engine, env) = agent(&[SERVING], 2);
    finish_index(&mut engine, &env, TASK);
    let out = planned(&mut engine, &env, TASK, pair());
    assert_eq!(drops(&out, TASK).as_slice(), [HOME, PULL]);
    let [Request::Now(engine::Peer::Application(application::Out::BriefFailed { task: TASK, failure }))] =
        now(&out).as_slice()
    else {
        panic!("permanent failure: {out:?}")
    };
    assert_eq!(failure.fate, parts::Fate::Permanent);
    assert_eq!(failure.reason().as_ref(), b"brief: no room for its required sections");
    assert_eq!(test_access::core(&engine).tasks.task(TASK).unwrap().tries().permanent, 1);
}

#[test]
fn a_waiting_plan_does_not_use_the_only_gathering_slot() {
    let (mut engine, env) = agent(&[SERVING], 6);
    finish_index(&mut engine, &env, TASK);
    assert_eq!(
        test_access::core(&engine).tasks.task(TASK).unwrap().phase,
        tasks::Phase::Active(tasks::Active::Preparing)
    );
    assert!(test_access::core(&engine).brief.is_idle());
    complete_pair(&mut engine, &env, 4);
    planned(&mut engine, &env, TASK, pair());
    sized(&mut engine, &env, TASK, HOME, 8);
    prepared(&sized(&mut engine, &env, TASK, PULL, 9), TASK);
}

#[test]
fn a_child_refusal_drops_sections_not_admitted_to_gathering() {
    let (mut engine, env) = agent(&[SERVING], 6);
    finish_index(&mut engine, &env, TASK);
    planned(&mut engine, &env, TASK, pair());
    finish_index(&mut engine, &env, 4);
    let out = planned(&mut engine, &env, 4, pair());
    assert_eq!(drops(&out, 4).as_slice(), [HOME, PULL]);
    let notes = now(&out);
    let [Request::Now(engine::Peer::Application(application::Out::BriefFailed { task: 4, failure }))] =
        notes.as_slice()
    else {
        panic!("capacity failure: {out:?}")
    };
    assert_eq!(failure.fate, parts::Fate::Capacity);
    assert_eq!(failure.reason().as_ref(), b"brief: no brief slot is free");
    sized(&mut engine, &env, TASK, HOME, 8);
    prepared(&sized(&mut engine, &env, TASK, PULL, 9), TASK);
}

#[test]
fn a_notes_index_from_an_abandoned_preparation_cannot_plan_the_replacement_brief() {
    let (mut engine, env) = agent(&[SERVING], 6);
    engine.core.lifecycle.set_opened_for_test(true);
    crate::routing::children::remember_due(&mut engine.core, TASK, false);
    let mut batch = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Activate, &mut batch);
    let mut out = batch.into_boxed();
    assert!(notes_load(&out).is_some(), "the first preparation has a cold index in flight: {out:?}");

    step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Tasks(tasks::Event::PreparationWaiting { task: TASK }),
        &mut Queue::uncapped(),
    );
    assert_eq!(test_access::core(&engine).tasks.task(TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
    let mut replacement = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Activate, &mut replacement);
    let replacement = replacement.into_boxed();
    assert!(notes_load(&replacement).is_none(), "the replacement waits for notes to become idle");
    assert!(parts_asks(&replacement).is_empty());
    assert_eq!(
        test_access::core(&engine).tasks.task(TASK).unwrap().phase,
        tasks::Phase::Active(tasks::Active::Preparing)
    );

    for _ in 0..env.limits.notes.scopes {
        let Some(load) = notes_load(&out) else { break };
        assert!(parts_asks(&out).is_empty(), "no connector plans before the notes index is ready");
        out = step(&mut engine, &env, Event::Store(point_answer(load, None, false)));
    }
    let [(SERVING, parts::Ask::Plan(plan))] = parts_asks(&out).as_slice() else {
        panic!("one plan for the replacement: {out:?}")
    };
    assert_eq!(plan.task, TASK);
    planned(&mut engine, &env, TASK, pair());
    sized(&mut engine, &env, TASK, HOME, 8);
    let out = sized(&mut engine, &env, TASK, PULL, 9);
    prepared(&out, TASK);
}

#[test]
fn stale_preparation_abandons_a_plan_or_drops_each_held_part() {
    for advances in 0_u32..4 {
        let mut serving = List::with_capacity(2);
        serving.push(SERVING).unwrap();
        if advances == 1 {
            serving.push(2).unwrap();
        }
        let (mut engine, env) = agent(serving.as_slice(), 6);
        finish_index(&mut engine, &env, TASK);
        if advances > 0 {
            let out = answer(
                &mut engine,
                &env,
                SERVING,
                parts::Up::Planned {
                    task: TASK,
                    sections: pair(),
                    workspace: items(FIRST_WORKSPACE, 5, Box::new([]), Box::new([])),
                },
            );
            if advances == 1 {
                assert!(parts_asks(&out).is_empty(), "one declarer has not answered");
            }
        }
        if advances == 3 {
            engine.core.lifecycle.set_settling_for_test(true);
            sized(&mut engine, &env, TASK, HOME, 8);
            sized(&mut engine, &env, TASK, PULL, 9);
            engine.core.lifecycle.set_settling_for_test(false);
        }
        let mut out = Queue::uncapped();
        step_core_for_test(
            &mut engine,
            &env,
            CoreEvent::Tasks(tasks::Event::HoldTask { task: TASK, why: tasks::Hold::Budget }),
            &mut out,
        );
        let out = out.into_boxed();
        let asks = parts_asks(&out);
        if advances == 0 {
            assert_eq!(asks.as_slice(), [(SERVING, &parts::Ask::Abandon { task: TASK })]);
        } else {
            let expected = if advances == 1 { [HOME, PULL, FIRST_WORKSPACE] } else { [FIRST_WORKSPACE, HOME, PULL] };
            assert_eq!(drops(&out, TASK).as_slice(), expected);
            if advances == 1 {
                assert_eq!(asks.as_slice().last(), Some(&(2, &parts::Ask::Abandon { task: TASK })));
            }
        }
        assert!(test_access::core(&engine).brief.is_idle());
    }
}

#[test]
fn an_unprepared_workspace_holds_the_task_after_its_brief_and_drops_the_sections() {
    let (mut engine, env) = agent(&[SERVING], 6);
    finish_index(&mut engine, &env, TASK);
    let out = answer(
        &mut engine,
        &env,
        SERVING,
        parts::Up::Planned { task: TASK, sections: pair(), workspace: parts::Workspace::Unprepared },
    );
    assert!(now(&out).is_empty(), "the workspace is checked after the brief");
    sized(&mut engine, &env, TASK, HOME, 8);
    let out = sized(&mut engine, &env, TASK, PULL, 9);
    assert_eq!(drops(&out, TASK).as_slice(), [HOME, PULL]);
    assert_effects_hold(&engine);
    let row = engine.core.tasks.task(TASK).unwrap();
    let tasks::Phase::Held { source: Some(source), .. } = &row.phase else { panic!("retained workspace cause") };
    let tasks::HoldSource::Preparation { words } = source.as_ref() else { panic!("a preparation source") };
    assert!(!words.is_empty());
    let words = tasks::hold_words(Some(&engine.core.tasks), row).expect("a held task's public words");
    assert!(words.bytes.starts_with(b"The run's required workspace could not be prepared."));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(claimed(&out).is_empty());
}

#[test]
fn unawaited_plans_are_dropped_and_unawaited_sizes_are_ignored() {
    let (mut engine, env) = agent(&[SERVING], 6);
    let out = answer(
        &mut engine,
        &env,
        SERVING,
        parts::Up::Planned {
            task: TASK,
            sections: pair(),
            workspace: items(FIRST_WORKSPACE, 5, Box::new([]), Box::new([])),
        },
    );
    assert_eq!(drops(&out, TASK).as_slice(), [HOME, PULL, FIRST_WORKSPACE]);
    assert!(sized(&mut engine, &env, TASK, HOME, 8).is_empty());
    finish_index(&mut engine, &env, TASK);
    let out = answer(
        &mut engine,
        &env,
        2,
        parts::Up::Planned { task: TASK, sections: pair(), workspace: parts::Workspace::None },
    );
    assert_eq!(
        parts_asks(&out).as_slice(),
        [(2, &parts::Ask::Drop { task: TASK, part: HOME }), (2, &parts::Ask::Drop { task: TASK, part: PULL }),]
    );
    planned(&mut engine, &env, TASK, pair());
    assert!(sized(&mut engine, &env, TASK, Token::new(99), 8).is_empty());
    assert!(sized(&mut engine, &env, TASK, HOME, 8).is_empty());
    prepared(&sized(&mut engine, &env, TASK, PULL, 9), TASK);
}

#[test]
fn stopping_and_settling_let_the_brief_complete_but_do_not_prepare_the_run() {
    for event in [CoreEvent::Application(application::In::Stopping), CoreEvent::Application(application::In::Settling)]
    {
        let (mut engine, env) = agent(&[SERVING], 6);
        finish_index(&mut engine, &env, TASK);
        planned(&mut engine, &env, TASK, pair());
        sized(&mut engine, &env, TASK, HOME, 8);
        step_core_for_test(&mut engine, &env, event, &mut Queue::uncapped());
        let out = sized(&mut engine, &env, TASK, PULL, 9);
        assert!(now(&out).is_empty(), "no next preparation step: {out:?}");
        assert_no_claim(test_access::core(&engine), TASK);
        assert!(test_access::core(&engine).brief.is_idle());
        let Some(Sections::Complete { .. }) = test_access::core(&engine).preparation.sections().get(&TASK) else {
            panic!("brief stayed complete")
        };
    }
}
