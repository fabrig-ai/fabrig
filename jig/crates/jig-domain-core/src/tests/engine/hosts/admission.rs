//! The host's recorded-call fence and the typed checks ahead of connector take-up.
use super::{
    CONNECTOR, FIRST, OWNER, RUN, admit_staged, assert_refused, assign, assigned, call, call_key, claim, host,
    retain_part, staged, step, terminal,
};
use crate::engine::{
    Engine, Event, Peer, Request,
    host::{AdmissionDetail, AdmissionRefusal, Assemble, Assembled, CallCheck, Decoded, Down, Hosting},
};
use crate::test_access;
use crate::tests::{self, fixtures::CurrentFixtures};
use crate::{CallPart, Core, CoreRecord, Limits, Record, ToolFamilies, ToolFamily, ToolKind, Write};
use jig_domain_authority as authority;
use jig_domain_contract::{
    Ask,
    ops::{self, notes},
    requests,
};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, ReplyTo, Token, Wall};

#[test]
fn a_current_fleet_attempt_without_its_proof_drops_the_call() {
    let (mut engine, env, attempt) = assigned();
    assert!(test_access::core(&engine).fleet.owns_attempt(FIRST.0, RUN, attempt));
    assert!(engine.core.runs.take_proof(RUN.raw()).is_some());
    assert_refused(&mut engine, &env, attempt, b"n1", Some(terminal(true, b"invalid call")));
}

#[test]
fn a_staged_call_with_fleet_room_but_no_record_room_is_busy() {
    let (mut engine, env, attempt) = assigned();
    let key = call_key(attempt);
    for index in 0..engine.core.calls.decisions().capacity() {
        engine.core.calls.seed_decision(crate::CallKey { position: index + 1, ..key }, CallPart::Unavailable);
    }
    assert_eq!(test_access::core(&engine).fleet.calls(), 0);
    let name = b"n1";
    let out = host(&mut engine, &env, FIRST, staged(attempt, name)).into_boxed();
    let [
        Request::Now(Peer::Hosting(Assemble::CallRoomRefused { key: refused, tool })),
        Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer: None, .. })),
        Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER })),
    ] = out.as_ref()
    else {
        panic!("the record-room notice accompanies the existing busy relay and drop: {out:?}");
    };
    assert_eq!((*refused, tool.as_ref()), (key, b"message".as_slice()));
    assert_eq!((*actual, call.as_ref()), (attempt, name.as_slice()));
}

#[test]
fn a_settled_call_is_replayed_from_its_record_without_take_up() {
    let (mut engine, env, attempt) = assigned();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"n1");
    let to = retain_part(&mut engine, &env, to, key);
    let mut first = step(
        &mut engine,
        &env,
        Event::Hosting(Hosting::Rendered { to, key, call: terminal(false, b"first rendered bytes") }),
    );
    let Some(Request::Write(Write::Save(Record::Core(CoreRecord::Call(row))))) = first.pop() else {
        panic!("a single write keeps the first rendering");
    };
    let Some(Request::Held(Peer::Resume(original))) = first.pop() else { panic!("the first delivery is held") };
    assert!(first.is_empty());

    let out = step(&mut engine, &env, Event::Resume(original)).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { answer, .. }))] = out.as_ref() else {
        panic!("the first call relays once");
    };
    assert_eq!(*answer, row.settled);
    crate::engine::reclaim(&mut engine);
    let mut second = host(&mut engine, &env, FIRST, staged(attempt, b"n1"));
    let Some(Request::Held(Peer::Resume(replay))) = second.pop() else { panic!("a replay waits for the prior write") };
    let Some(Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER }))) = second.pop() else {
        panic!("the replay drops rather than taking up the staged request");
    };
    assert!(second.is_empty());
    let out = step(&mut engine, &env, Event::Resume(replay)).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: at, call, answer, .. }))] = out.as_ref()
    else {
        panic!("the original bytes are the only relay: {out:?}");
    };
    assert_eq!((*at, call.as_ref(), answer), (attempt, b"n1".as_slice(), &row.settled));
}

#[test]
fn take_up_of_a_kept_effect_names_its_unrendered_part() {
    let (mut engine, env, attempt) = assigned();
    let deadline = Wall::from_nanos(200);
    let key = call_key(attempt);
    let outcome = Some(jig_domain_contract::effects::OutboxOutcome::Uncertain);
    engine.core.calls.seed_decision(key, CallPart::Effect { connector: CONNECTOR.0, entry: 19, deadline, outcome });
    let out = host(&mut engine, &env, FIRST, staged(attempt, b"n1")).into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { disposition, .. }))] = out.as_ref() else {
        panic!("the connector can continue its retained effect: {out:?}");
    };
    assert_eq!(*disposition, requests::Disposition::Effect { connector: CONNECTOR.0, entry: 19, deadline, outcome });
}

fn refuse(engine: &mut Engine, env: &Env<Limits>, attempt: Token, check: CallCheck) -> Box<AdmissionRefusal> {
    refuse_checks(engine, env, attempt, Box::new([check]))
}

fn refuse_checks(
    engine: &mut Engine,
    env: &Env<Limits>,
    attempt: Token,
    checks: Box<[CallCheck]>,
) -> Box<AdmissionRefusal> {
    let input = call(
        attempt,
        b"n1",
        false,
        Decoded::Staged {
            completion: 1,
            position: 0,
            connector: CONNECTOR,
            owner: OWNER,
            recorded: false,
            checks,
            named_tasks: Box::new([]),
            answers: None,
        },
    );
    let mut out = host(engine, env, FIRST, input);
    let Some(Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER }))) = out.pop() else {
        panic!("a refusal disposes of the staged request without taking it up: {out:?}");
    };
    let Some(Request::Now(Peer::Hosting(Assemble::Refused { key, name, admission: Some(refusal), .. }))) = out.pop()
    else {
        panic!("the host gets a refusal with the check's facts: {out:?}");
    };
    assert_eq!(key, call_key(attempt));
    assert_eq!(name.as_ref(), b"n1");
    assert!(out.is_empty());
    refusal
}

#[test]
fn a_tool_outside_the_grant_is_refused_before_take_up() {
    let (mut engine, env, attempt) = assigned();
    engine.core.settings.configured_mut().tools.message = authority::Tools(1_u64 << 63);
    let why = refuse(&mut engine, &env, attempt, CallCheck::Tool(ToolKind::MarkRead));
    assert_eq!(why.detail, AdmissionDetail::Tool(ToolFamily::Message));
    let ops::Why::Denied { answer, findings } = why.refused.why else { panic!("authority's tool refusal") };
    assert_ne!(answer, authority::Answer::Allow);
    assert!(findings.contains(&authority::Finding::Tool), "{findings:?}");
}

const PROJECT: u32 = 1;
const GOAL: u64 = 1;
const REQUESTER: u64 = 1;

fn assigned_below_goal(mut core: Core, limits: &Limits, authority: tasks::Authority) -> (Engine, Env<Limits>, Token) {
    let goal = tests::new_row(&core, GOAL, tasks::Funder::Period { project: PROJECT, period: 1 }, Some(1));
    let mut run = tests::new_row(&core, RUN.raw(), tasks::Funder::Task(GOAL), None);
    run.authority = authority;
    tests::fixtures::make_batch(&mut core, limits, tasks::Party::Person(REQUESTER), Box::new([goal]));
    tests::fixtures::make_batch(&mut core, limits, tasks::Party::Task(GOAL), Box::new([run]));
    let (engine, env, claimed) = claim(core, limits, 0);
    let crate::ClaimedRun::Agent { assignment, kinds, version, .. } = claimed.run else { panic!("agent claim") };
    assign(engine, env, Assembled::Run { assignment, workstream: RUN.raw(), kinds, version })
}

#[test]
fn a_staged_tool_refusal_names_the_first_ungranted_family() {
    for (tools, refused) in [(ToolFamilies::JIG.recall.0, ToolFamily::Note), (0, ToolFamily::Recall)] {
        let (mut core, limits) = tests::admission::goal_of::notes_tree();
        let mut authority = tests::new_row(&core, RUN.raw(), tasks::Funder::Task(GOAL), None).authority;
        core.settings.current_mut().test_charter_mut(1).policy.tools = tasks::Tools(tools);
        authority.tools = tasks::Tools(tools);
        let (mut engine, env, attempt) = assigned_below_goal(core, &limits, authority);
        let scope = notes::Scope::Goal { project: PROJECT, goal: GOAL };
        let mut scopes = List::with_capacity(1);
        scopes.push(scope.clone()).unwrap();
        let by = jig_domain_notes::Recall::Search { scopes, query: Box::new([]) };
        let checks = Box::new([CallCheck::Tool(ToolKind::Recall { by }), CallCheck::Tool(ToolKind::Note { scope })]);
        let why = refuse_checks(&mut engine, &env, attempt, checks);
        assert_eq!(why.detail, AdmissionDetail::Tool(refused));
        assert_eq!(
            why.refused.why,
            ops::Why::Denied { answer: authority::Answer::Propose, findings: Box::new([authority::Finding::Tool]) },
        );
    }
}

#[test]
fn an_out_of_scope_note_is_refused_before_take_up() {
    let (mut engine, env, attempt) = assigned();
    let project = test_access::core(&engine).tasks.task(RUN.raw()).unwrap().project;
    let scope = notes::Scope::Project { project: project + 1 };
    let why = refuse(&mut engine, &env, attempt, CallCheck::Note(scope.clone()));
    assert_eq!(why.detail, AdmissionDetail::Note(scope));
    assert_eq!(
        why.refused.why,
        ops::Why::Denied {
            answer: authority::Answer::Refuse,
            findings: Box::new([authority::Finding::Scope { source: authority::Source::Task }]),
        }
    );
}

fn effect() -> authority::Effect {
    authority::Effect {
        connector: CONNECTOR.0,
        kind: 1,
        name: authority::Name { segments: Box::new([b"ungranted".as_slice().into()]) },
        state: [0; 32],
        price: None,
        access: authority::EffectAccess::Context,
        additional: Box::new([]),
        guards: Box::new([]),
    }
}

#[test]
fn an_ungranted_connector_read_is_refused_with_its_findings() {
    let (mut engine, env, attempt) = assigned();
    let why = refuse(&mut engine, &env, attempt, CallCheck::Read(Box::new(effect())));
    assert_eq!(why.detail, AdmissionDetail::Read);
    let ops::Why::Denied { answer, findings } = why.refused.why else { panic!("authority's read refusal") };
    assert_ne!(answer, authority::Answer::Allow);
    assert!(findings.contains(&authority::Finding::Grant { source: authority::Source::Task }), "{findings:?}");
}

#[test]
fn a_staged_read_refusal_names_the_first_denied_check_position() {
    const ALLOWED: &[u8] = b"allowed";
    for position in [0, 1] {
        let (mut core, limits) = tests::tree_core();
        let grant = authority::Grant {
            connector: CONNECTOR.0,
            kind: effect().kind,
            pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Exact(ALLOWED.into()) },
        };
        let mut rules = core.authority.rules().clone();
        let mut policy = core.authority.policy(PROJECT).unwrap().clone();
        rules.ceiling.grants = Box::new([grant.clone()]);
        policy.ceiling.grants = Box::new([grant.clone()]);
        policy.roles[0].authority.grants = Box::new([grant]);
        core.authority = authority::Domain::new(rules, limits.authority).unwrap();
        let mut facts = skein_lib::Queue::uncapped();
        authority::step(&mut core.authority, authority::Event::Policy { project: PROJECT, policy }, &mut facts);
        assert_eq!(facts.pop(), Some(authority::PolicyFact::Added { project: PROJECT }));
        let authority = tests::new_row(&core, RUN.raw(), tasks::Funder::Task(GOAL), None).authority;
        let (mut engine, env, attempt) = assigned_below_goal(core, &limits, authority);

        let denied = CallCheck::Read(Box::new(effect()));
        let allowed = CallCheck::Read(Box::new(authority::Effect {
            name: authority::Name { segments: Box::new([ALLOWED.into()]) },
            ..effect()
        }));
        let checks = Box::new(if position == 0 { [denied, allowed] } else { [allowed, denied] });
        let refusal = refuse_checks(&mut engine, &env, attempt, checks);
        assert_eq!((refusal.check_position, refusal.detail), (position, AdmissionDetail::Read));
    }
}

#[test]
fn a_run_write_to_a_context_resource_is_refused_with_its_findings() {
    let (mut engine, env, attempt) = assigned();
    let why = refuse(&mut engine, &env, attempt, CallCheck::RunWrite(Box::new(effect())));
    assert_eq!(why.detail, AdmissionDetail::RunWrite);
    let ops::Why::Denied { answer, findings } = why.refused.why else { panic!("authority's write refusal") };
    assert_ne!(answer, authority::Answer::Allow);
    assert!(findings.contains(&authority::Finding::ResourceAccess), "{findings:?}");
}

#[test]
fn an_unsupported_llm_choice_names_its_charter_and_fault() {
    let (mut engine, env, attempt) = assigned();
    let charter = 42;
    let model = 63;
    let check = CallCheck::Choice {
        charter,
        choice: ops::LlmChoice {
            main: Some(ops::ModelEffort { model, effort: None, speed: None }),
            subagents: Some(Box::new([])),
            later: None,
            account: None,
        },
    };
    let why = refuse(&mut engine, &env, attempt, check);
    assert_eq!(why.detail, AdmissionDetail::Choice { charter, speed: None });
    assert_eq!(
        why.refused.why,
        ops::Why::Problem(ops::Problem::new(
            Some(RUN.raw()),
            ops::Refusal::Llm { model, why: ops::LlmFault::Unconfigured },
        ))
    );
}

#[test]
fn a_delegation_refusal_names_the_role_and_its_ceiling() {
    let (mut engine, env, attempt) = assigned();
    let role = authority::Executor::Role(u32::MAX);
    let context = test_access::core(&engine).tasks.delegation(RUN.raw()).unwrap();
    let member = authority::Delegate {
        executor: role,
        authority: crate::translate::tasks_authority(&context.authority),
        symbolic: Box::new([]),
    };
    let why = refuse(&mut engine, &env, attempt, CallCheck::Delegate(Box::new([member])));
    let AdmissionDetail::Delegation(names) = why.detail else {
        panic!("the refusal names rejected delegation kinds");
    };
    let ops::Why::Denied { answer, findings } = why.refused.why else { panic!("authority's delegation refusal") };
    assert_eq!(answer, authority::Answer::Refuse);
    for source in [authority::Source::Task, authority::Source::Project, authority::Source::Deployment] {
        assert!(
            findings.contains(&authority::Finding::Executor { source, executor: Some(role.contract()) }),
            "{findings:?}"
        );
        assert!(names.contains(&authority::ExecutorFinding { member: 0, executor: role, source }), "{names:?}");
    }
}

fn delegate(executor: tasks::Executor, contract: tasks::Contract, authority: tasks::Authority) -> crate::Delegate {
    crate::Delegate {
        wake_mark: false,
        charter: None,
        recipe: None,
        recipes: None,
        executor,
        charter_scope: tasks::CharterScope::Project,
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"Deliver the change".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract,
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: crate::people::Budget::Named,
    }
}

#[test]
fn a_fresh_delegation_denial_names_executors_without_recording_them() {
    let (mut core, mut limits) = tests::tree_core();
    limits.authority.batch = 2;
    let rules = core.authority.rules().clone();
    let policy = core.authority.policy(PROJECT).unwrap().clone();
    core.authority = authority::Domain::new(rules, limits.authority).unwrap();
    let mut policies = skein_lib::Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: PROJECT, policy }, &mut policies);
    assert_eq!(policies.pop(), Some(authority::PolicyFact::Added { project: PROJECT }));
    let mut creator = tests::new_row(&core, RUN.raw(), tasks::Funder::Task(GOAL), None).authority;
    creator.delegation.kinds = Box::new([]);
    let mut offered = creator.clone();
    offered.delegation.tasks = 0;
    offered.delegation.depth = 0;
    offered.budget.spend = 0; // The check is about executor ceilings, not the active run's held spend.
    let (mut engine, env, attempt) = assigned_below_goal(core, &limits, creator);
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"change");
    let reply = to.into_token();
    let charter = 1;
    let role = u32::MAX;
    let op = ops::Op::Create {
        batch: ops::Batch::Tasks(Box::new([
            delegate(
                tasks::Executor::Agent { charter },
                tasks::Contract::Change { connector: CONNECTOR.0, kind: 1, words: 32, choices: Box::new([]) },
                offered.clone(),
            ),
            delegate(
                tasks::Executor::Person(tasks::PersonAddress::Role(role)),
                tasks::Contract::Report { words: 32 },
                offered,
            ),
        ])),
    };
    let act = test_access::core(&engine).run_act(key, ReplyTo::new(reply), op, None).unwrap();
    let mut out = step(&mut engine, &env, Event::Hosting(act));
    let Some(Request::Write(Write::Save(Record::Core(CoreRecord::Call(row))))) = out.pop() else {
        panic!("save the decision before its render request: {out:?}");
    };
    let Some(Request::Held(Peer::Hosting(Assemble::Answer { to, key: answered, part, executors }))) = out.pop() else {
        panic!("the root gets the fresh refusal: {out:?}");
    };
    assert!(out.is_empty());
    assert_eq!((answered, to.into_token()), (key, reply));
    assert_eq!(
        executors.as_ref(),
        &[
            authority::ExecutorFinding {
                member: 0,
                executor: authority::Executor::Charter(charter),
                source: authority::Source::Task
            },
            authority::ExecutorFinding {
                member: 1,
                executor: authority::Executor::Role(role),
                source: authority::Source::Task
            },
            authority::ExecutorFinding {
                member: 1,
                executor: authority::Executor::Role(role),
                source: authority::Source::Project
            },
            authority::ExecutorFinding {
                member: 1,
                executor: authority::Executor::Role(role),
                source: authority::Source::Deployment
            },
        ],
    );
    let expected = CallPart::DelegationDenied {
        answer: authority::Answer::Refuse,
        findings: Box::new([
            authority::Finding::Executor {
                source: authority::Source::Task,
                executor: Some(authority::Executor::Charter(charter).contract()),
            },
            authority::Finding::Executor {
                source: authority::Source::Task,
                executor: Some(authority::Executor::Role(role).contract()),
            },
            authority::Finding::Executor {
                source: authority::Source::Project,
                executor: Some(authority::Executor::Role(role).contract()),
            },
            authority::Finding::Executor {
                source: authority::Source::Deployment,
                executor: Some(authority::Executor::Role(role).contract()),
            },
        ]),
    };
    assert_eq!(part, expected);
    assert_eq!((row.key, row.part, row.settled), (key, expected, None));
    assert_settled_delegation_replays(&mut engine, &env, attempt, ReplyTo::new(reply));
}

fn assert_settled_delegation_replays(engine: &mut Engine, env: &Env<Limits>, attempt: Token, to: ReplyTo) {
    let mut rendered = step(
        engine,
        env,
        Event::Hosting(Hosting::Rendered { to, key: call_key(attempt), call: terminal(true, b"denied") }),
    );
    let Some(Request::Write(Write::Save(Record::Core(CoreRecord::Call(row))))) = rendered.pop() else {
        panic!("the rendered refusal is kept: {rendered:?}");
    };
    let Some(Request::Held(Peer::Resume(first))) = rendered.pop() else { panic!("held first delivery") };
    assert!(rendered.is_empty());
    let out = step(engine, env, Event::Resume(first)).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { .. }))] = out.as_ref() else {
        panic!("the first rendered refusal is relayed: {out:?}");
    };
    crate::engine::reclaim(engine);

    let mut replay = host(engine, env, FIRST, staged(attempt, b"change"));
    let Some(Request::Held(Peer::Resume(again))) = replay.pop() else { panic!("held replay") };
    let Some(Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER }))) = replay.pop() else {
        panic!("a settled replay drops the staged request: {replay:?}");
    };
    assert!(replay.is_empty(), "replay does not ask the root to render again");
    let out = step(engine, env, Event::Resume(again)).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { answer, .. }))] = out.as_ref() else {
        panic!("only the relayed answer leaves on replay: {out:?}");
    };
    assert_eq!(*answer, row.settled);
}
