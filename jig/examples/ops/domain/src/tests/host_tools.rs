//! A typed host-tool reply shares its mutation's commit barrier.

use super::{CHANNEL, Run, call_name, started_chat, take};
use crate::{Event, Output, Store, step};
use alloc::boxed::Box;
use core::engine::host as port;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, host::Assemble};
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Queue, Token};

#[test]
fn an_answer_from_the_decoder_leaves_under_the_original_address() {
    let (mut domain, env, run) = started_chat();
    let name = call_name(run.attempt.raw(), 1, 0);
    let words = b"decode error for contract 3";
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Host(
            CHANNEL,
            port::In::Call(Box::new(port::Call {
                run: run.run,
                attempt: run.attempt,
                name: name.clone(),
                tool: b"read".as_slice().into(),
                input: Box::new([]),
                writes: false,
                deadline: Duration::from_secs(1),
                decoded: port::Decoded::Answered(core::SettledAnswer::Host {
                    error: true,
                    body: words.as_slice().into(),
                }),
            })),
        )),
    );
    let out = take(&mut domain, &env);
    let [
        Output::Jig(Peer::Host(
            CHANNEL,
            port::Down::Relayed { run: task, attempt, call, answer: Some(core::SettledCall { answer, .. }), .. },
        )),
    ] = out.as_ref()
    else {
        panic!("one reply, no decode hand-out: {out:?}")
    };
    assert_eq!((*task, *attempt, call), (run.run, run.attempt, &name));
    assert_eq!(*answer, core::SettledAnswer::Host { error: true, body: words.as_slice().into() });
}

#[test]
fn a_refused_connector_read_is_answered_without_a_handout() {
    use core::engine::{self, Peer};
    use jig_domain_contract::{Ask, Connector, requests};
    use jig_ops_domain_observability::{Read, Service, Window};

    let (mut domain, env, run) = started_chat();
    let name = call_name(run.attempt.raw(), 1, 0);
    let tool = Box::from(b"logs".as_slice());
    let owner = Token::new(83);
    let connector = Connector(jig_ops_domain_connectors::number(jig_ops_domain_connectors::Connector::Observability));
    let read = Read::Logs {
        service: Service::new(b"prod".as_slice().into(), b"web".as_slice().into()),
        window: Window { from: 0, through: 1 },
        filter: Box::new([]),
        max_bytes: 16,
    };
    let call = port::Call {
        run: run.run,
        attempt: run.attempt,
        name: name.clone(),
        tool: Box::from(b"logs".as_slice()),
        input: Box::new([]),
        writes: false,
        deadline: Duration::from_secs(1),
        decoded: port::Decoded::Staged {
            completion: 1,
            position: 0,
            connector,
            owner,
            recorded: false,
            checks: Box::new([port::CallCheck::Read(Box::new(
                read.description(connector.0, &env.limits.observability.vocabulary),
            ))]),
            named_tasks: Box::new([]),
            answers: None,
        },
    };
    let mut out = Queue::uncapped();
    engine::step(
        &mut domain.engine,
        &env.with(env.limits.engine),
        core::Event::Host(CHANNEL, port::In::Call(Box::new(call))),
        &mut out,
    );
    let Some(core::Request::Ask(source, Ask::Requests(requests::Ask::Drop { owner: dropped }))) = out.pop() else {
        panic!("drop the staged read");
    };
    let Some(core::Request::Now(Peer::Hosting(Assemble::Refused {
        to,
        key,
        name: call,
        tool: named,
        admission: Some(refusal),
    }))) = out.pop()
    else {
        panic!("the engine asks to render the refusal, not take up the call: {out:?}");
    };
    assert!(out.is_empty());
    assert_eq!((source, dropped), (connector, owner));
    assert_eq!((key.task, key.attempt, &call, &named), (run.run.raw(), run.attempt.raw(), &name, &tool));
    assert_eq!(refusal.detail, port::AdmissionDetail::Read);
    let mut out = Queue::uncapped();
    let call = core::SettledCall {
        serial: 0,
        tool,
        answer: core::SettledAnswer::Host { error: true, body: Box::from(b"refused".as_slice()) },
    };
    engine::step(
        &mut domain.engine,
        &env.with(env.limits.engine),
        core::Event::Hosting(port::Hosting::Answered { to, answer: Some(call.clone()) }),
        &mut out,
    );
    let Some(core::Request::Now(Peer::Host(
        CHANNEL,
        port::Down::Relayed {
            run: task,
            attempt,
            call: named,
            answer,
            source: port::RelaySource::Owned { revision: None },
        },
    ))) = out.pop()
    else {
        panic!("the refusal is relayed to its caller");
    };
    assert!(out.is_empty());
    assert_eq!((task, attempt, named, answer), (run.run, run.attempt, name, Some(call)));
    engine::reclaim(&mut domain.engine);
    assert_eq!(test_access::core(&domain.engine).fleet.calls(), 0, "a refusal frees the pending call");
}

fn delegate_writes(mut writes: Queue<crate::Write>) {
    let mut call = false;
    let mut task = false;
    while let Some(write) = writes.pop() {
        match write {
            crate::Write::Save(crate::Record::Core(core::Record::Core(core::CoreRecord::Call(row)))) => {
                let core::CallPart::Delegated(delegates) = row.part else {
                    panic!("expected a delegated task, got {:?}", row.part)
                };
                assert_eq!(delegates.len(), 1);
                assert!(row.settled.is_none(), "the root commits the part before protocol rendering");
                call = true;
            }
            crate::Write::Save(crate::Record::Core(core::Record::Tasks(_))) => task = true,
            crate::Write::DropHistory { .. }
            | crate::Write::Output { .. }
            | crate::Write::DropTranscript { .. }
            | crate::Write::Wires
            | crate::Write::Save(_)
            | crate::Write::Erase(_)
            | crate::Write::CopySettingsRevision(_) => {}
        }
    }
    assert!(call && task, "the same transaction owns the mutation and reply part");
}

fn delegate_answer(outputs: Box<[Output]>, key: core::CallKey) {
    let mut answered = false;
    for output in outputs {
        match output {
            Output::Jig(Peer::Hosting(Assemble::Answer { key: called, part, .. })) => {
                assert_eq!(called, key);
                let core::CallPart::Delegated(delegates) = part else { panic!("a delegated task") };
                assert_eq!(delegates.len(), 1);
                answered = true;
            }
            Output::Commit { .. }
            | Output::Jig(_)
            | Output::Observability(_)
            | Output::Infrastructure(_)
            | Output::ApplicationDocument { .. }
            | Output::Application { .. }
            | Output::ToChild(_)
            | Output::Stop => {}
        }
    }
    assert!(answered, "the typed part leaves after the transaction commits");
}

#[test]
fn a_tool_mutation_and_its_reply_part_share_one_commit() {
    let (mut domain, env, run) = started_chat();
    let mut authority =
        test_access::core(&domain.engine).tasks.task(run.run.raw()).expect("chat task").authority.clone();
    authority.budget.spend = 1;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    authority.tools = tasks::Tools(0);
    let child = core::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        label: 0,
        flags: tasks::Flags::PLAIN,
        tracked: None,
        budget: jig_domain_people::Budget::Named,
        executor: tasks::Executor::Agent { charter: 1 },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: Box::from(b"review the incident".as_slice()),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 128 },
        authority,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
    };
    let key = core::CallKey { task: run.run.raw(), attempt: run.attempt.raw(), completion: 1, position: 0 };
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Host(
            CHANNEL,
            port::In::Call(Box::new(port::Call {
                run: run.run,
                attempt: run.attempt,
                name: call_name(key.attempt, 1, 0),
                tool: b"delegate".as_slice().into(),
                input: Box::new([]),
                writes: true,
                deadline: Duration::from_secs(10),
                decoded: port::Decoded::Act {
                    completion: 1,
                    position: 0,
                    carrying: None,
                    op: Box::new(ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) }),
                },
            })),
        )),
    );
    let mut commit = None;
    for output in take(&mut domain, &env) {
        if let Output::Commit { number, writes } = output {
            assert!(commit.replace(number).is_none(), "one decision makes one commit");
            delegate_writes(writes);
        } else {
            panic!("the reply part waits for its commit");
        }
    }
    step(&mut domain, &env, Event::Store(Store::Committed { number: commit.unwrap(), fill: 0 }));
    delegate_answer(take(&mut domain, &env), key);
}

fn staged(run: &Run, attempt: Token, completion: u32) -> Event {
    Event::StagedCall {
        channel: CHANNEL,
        call: Box::new(crate::StagedCall {
            key: core::CallKey { task: run.run.raw(), attempt: attempt.raw(), completion, position: 0 },
            name: call_name(attempt.raw(), completion, 0),
            tool: b"effect_restart".as_slice().into(),
            input: br#"{"service":"prod/web","operation":1}"#.as_slice().into(),
            deadline: Duration::from_secs(30),
            body: crate::CallBody::Effect {
                effect: jig_ops_domain_infrastructure::Effect::Restart {
                    service: jig_ops_domain_infrastructure::Service::new(
                        b"prod".as_slice().into(),
                        b"web".as_slice().into(),
                    ),
                    operation: 1,
                },
                proposal: None,
            },
        }),
    }
}

#[test]
fn a_staged_effect_is_forgotten_on_each_fence_or_moved_into_its_decision() {
    let (mut domain, env, run) = started_chat();
    step(&mut domain, &env, staged(&run, Token::new(run.attempt.raw() + 1), 1));
    assert!(domain.staged_calls.is_empty(), "stale staging was disposed");
    assert_eq!(test_access::core(&domain.engine).fleet.calls(), 0);
    let out = take(&mut domain, &env);
    let [
        Output::Jig(Peer::Host(
            _,
            port::Down::Relayed {
                answer: Some(core::SettledCall { answer: core::SettledAnswer::Host { error: true, .. }, .. }),
                ..
            },
        )),
    ] = out.as_ref()
    else {
        panic!("one stale-call answer: {out:?}")
    };

    step(&mut domain, &env, staged(&run, run.attempt, 1));
    assert!(domain.staged_calls.is_empty(), "take-up moved the request");
    assert_eq!(test_access::core(&domain.engine).fleet.calls(), 1);
    let key = core::CallKey { task: run.run.raw(), attempt: run.attempt.raw(), completion: 1, position: 0 };
    let core = test_access::core(&domain.engine);
    assert!(
        core.call_pending(key) || core.calls.decision(key).is_some(),
        "the effect entered the usual effect decision"
    );

    let calls = env.limits.engine.fleet.calls;
    for completion in 2..=calls {
        let _to = jig_domain_fleet::admit_call(
            &mut test_access::core_mut(&mut domain.engine).fleet,
            &env.limits.engine.fleet,
            CHANNEL.0,
            (run.run, run.attempt),
            &call_name(run.attempt.raw(), completion, 0),
            true,
            true,
        )
        .expect("fill the remaining fleet room");
    }
    step(&mut domain, &env, staged(&run, run.attempt, calls + 1));
    assert!(domain.staged_calls.is_empty(), "busy staging was disposed");
    assert_eq!(test_access::core(&domain.engine).fleet.calls(), calls);
}
