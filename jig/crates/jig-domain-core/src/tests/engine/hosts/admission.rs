//! The host's recorded-call fence and the typed checks ahead of connector take-up.
use super::{
    CONNECTOR, FIRST, OWNER, RUN, admit_staged, assert_refused, assigned, call, call_key, host, retain_part, staged,
    step, terminal,
};
use crate::engine::{
    Engine, Event, Peer, Request,
    host::{AdmissionDetail, AdmissionRefusal, Assemble, CallCheck, Decoded, Down, Hosting},
};
use crate::{CallPart, CoreRecord, Limits, Record, ToolKind, Write};
use jig_domain_authority as authority;
use jig_domain_contract::{
    Ask,
    ops::{self, notes},
    requests,
};
use skein_lib::{Env, Token, Wall};

#[test]
fn a_current_fleet_attempt_without_its_proof_drops_the_call() {
    let (mut engine, env, attempt) = assigned();
    assert!(engine.core().fleet.owns_attempt(FIRST.0, RUN, attempt));
    assert!(engine.core.proofs.remove(&RUN.raw()).is_some());
    assert_refused(&mut engine, &env, attempt, b"n1", Some(terminal(true, b"invalid call")));
}

#[test]
fn a_staged_call_with_fleet_room_but_no_record_room_is_busy() {
    let (mut engine, env, attempt) = assigned();
    let key = call_key(attempt);
    for index in 0..engine.core.call_parts.capacity() {
        engine.core.call_parts.insert(crate::CallKey { position: index + 1, ..key }, CallPart::Unavailable).unwrap();
    }
    assert_eq!(engine.core().fleet.calls(), 0);
    assert_refused(&mut engine, &env, attempt, b"n1", None);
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
    engine
        .core
        .call_parts
        .insert(key, CallPart::Effect { connector: CONNECTOR.0, entry: 19, deadline, outcome })
        .unwrap();
    let out = host(&mut engine, &env, FIRST, staged(attempt, b"n1")).into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { disposition, .. }))] = out.as_ref() else {
        panic!("the connector can continue its retained effect: {out:?}");
    };
    assert_eq!(*disposition, requests::Disposition::Effect { connector: CONNECTOR.0, entry: 19, deadline, outcome });
}

fn refuse(engine: &mut Engine, env: &Env<Limits>, attempt: Token, check: CallCheck) -> Box<AdmissionRefusal> {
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
            checks: Box::new([check]),
            named_tasks: Box::new([]),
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
    engine.core.settings.tools.message = authority::Tools(1_u64 << 63);
    let why = refuse(&mut engine, &env, attempt, CallCheck::Tool(ToolKind::MarkRead));
    assert_eq!(why.detail, AdmissionDetail::Tool);
    let ops::Why::Denied { answer, findings } = why.refused.why else { panic!("authority's tool refusal") };
    assert_ne!(answer, authority::Answer::Allow);
    assert!(findings.contains(&authority::Finding::Tool), "{findings:?}");
}

#[test]
fn an_out_of_scope_note_is_refused_before_take_up() {
    let (mut engine, env, attempt) = assigned();
    let project = engine.core().tasks.task(RUN.raw()).unwrap().project;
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
            main: ops::ModelEffort { model, effort: None, speed: None },
            subagents: Box::new([]),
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
    let context = engine.core().tasks.delegation(RUN.raw()).unwrap();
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
        assert!(findings.contains(&authority::Finding::Executor { source }), "{findings:?}");
        assert!(names.contains(&authority::ExecutorFinding { member: 0, executor: role, source }), "{names:?}");
    }
}
