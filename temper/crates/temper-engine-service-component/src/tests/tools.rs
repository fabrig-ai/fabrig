use super::fixtures;
use jig_domain_core as core;
use jig_domain_host as host;
use skein_lib::Token;
use smith_channel::Record;
use temper_engine_domain as root;
fn call(run: &root::Assignment, activation: u64, tool: &[u8], input: &[u8]) -> host::LinkUp {
    let name = smith_channel::CallName { activation, completion: 2, position: 1 };
    let name = name.encode(&smith_channel::CEILINGS).expect("fixed call name");
    host::LinkUp::Call {
        contract: 1,
        run: Token::new(run.task),
        attempt: Token::new(run.attempt),
        call: name,
        tool: tool.into(),
        input: input.into(),
        writes: false,
        deadline: skein_lib::Duration::from_secs(1),
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test formats the current contract-version diagnostic")]
fn a_workers_call_carries_its_contract_to_application_decoding() {
    let (mut service, run) = fixtures::claimed_chat();
    let engine = service.engine.as_mut().expect("engine");
    let mut up = call(&run, run.attempt, b"release", br#"{"target":5,"revision":1}"#);
    let host::LinkUp::Call { contract, writes, .. } = &mut up else { unreachable!("fixture call") };
    let version = temper_engine_smith::wire::VERSION.checked_add(1).expect("unsupported version");
    *contract = version;
    *writes = true;
    let event = arrival(engine, up);
    let root::Event::Worker(root::WorkerInput::Call { call, .. }) = event else { panic!("the record arrives decoded") };
    let root::CallInput::Answered(answer) = call.decoded else { panic!("version error") };
    let expected = format!(
        "this run's host tools are version {version}; this engine answers {}..{}",
        temper_engine_smith::wire::FLOOR,
        temper_engine_smith::wire::VERSION
    );
    assert_eq!(answer, core::SettledAnswer::Host { error: true, body: expected.as_bytes().into() });
}

fn arrival(engine: &crate::Engine, up: host::LinkUp) -> root::Event {
    engine.worker_arrival(root::Event::Worker(root::WorkerInput::Link {
        channel: Token::new(7),
        link: root::Link::Up { up, parts: root::Parts::none() },
    }))
}

fn answered_at_decode(service: &mut crate::Service, up: host::LinkUp) -> Option<host::Relayed> {
    let engine = service.engine.as_mut().expect("engine");
    let host::LinkUp::Call { call: name, .. } = &up else { unreachable!("fixture call") };
    let expected = name.clone();
    engine.step(arrival(engine, up));
    let mut delivered = skein_lib::Queue::with_capacity(32);
    fixtures::settle_root(service, &mut delivered);
    let mut answer = None;
    for _ in 0..delivered.len() {
        let root::Delivery::Link { down: host::LinkDown::Relayed { call: name, answer: relayed, .. }, .. } =
            delivered.pop().unwrap()
        else {
            continue;
        };
        assert_eq!(name, expected);
        assert!(answer.replace(relayed).is_none(), "one answer");
    }
    answer
}

#[test]
fn a_mismatched_activation_is_malformed_without_a_commit() {
    let (mut service, run) = fixtures::claimed_chat();
    let commits = service.engine.as_ref().expect("engine").domain.deployment().commits;
    let call = call(&run, run.attempt + 1, b"release", br#"{"target":5,"revision":1}"#);
    let answer = answered_at_decode(&mut service, call);
    assert_eq!(answer, Some(host::Relayed::Answer { error: true, text: b"malformed host call".as_slice().into() }));
    assert_eq!(service.engine.as_ref().expect("engine").domain.deployment().commits, commits);
    assert_eq!(service.end(), None);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test formats expected contract-version diagnostics")]
fn unsupported_host_contracts_are_relayed_as_errors_without_a_commit() {
    for version in [0, temper_engine_smith::wire::VERSION.checked_add(1).unwrap()] {
        let (mut service, run) = fixtures::claimed_chat();
        let commits = service.engine.as_ref().expect("engine").domain.deployment().commits;
        let mut call = call(&run, run.attempt, b"read_docs", br#"{"search":"WireGuard"}"#);
        let host::LinkUp::Call { contract, .. } = &mut call else { unreachable!("fixture call") };
        *contract = version;
        let answer = answered_at_decode(&mut service, call);
        let expected = format!(
            "this run's host tools are version {version}; this engine answers {}..{}",
            temper_engine_smith::wire::FLOOR,
            temper_engine_smith::wire::VERSION
        );
        assert_eq!(answer, Some(host::Relayed::Answer { error: true, text: expected.as_bytes().into() }));
        assert_eq!(service.engine.as_ref().expect("engine").domain.deployment().commits, commits);
        assert_eq!(service.end(), None);
    }
}

#[test]
fn an_unknown_tool_is_answered_an_error_with_no_commit() {
    let (mut service, run) = fixtures::claimed_chat();
    let commits = service.engine.as_mut().expect("engine").domain.deployment().commits;
    let call = call(&run, run.attempt, b"no_such_tool", b"{}");
    let answer = answered_at_decode(&mut service, call);
    assert_eq!(answer, Some(host::Relayed::Answer { error: true, text: b"unknown tool".as_slice().into() }));
    assert_eq!(service.engine.as_ref().expect("engine").domain.deployment().commits, commits);
    assert_eq!(service.end(), None);
}

#[test]
fn a_documentation_read_is_answered_at_decode_with_no_commit() {
    let (mut service, run) = fixtures::claimed_chat();
    let commits = service.engine.as_mut().expect("engine").domain.deployment().commits;
    let call = call(&run, run.attempt, b"read_docs", br#"{"search":"WireGuard"}"#);
    let answer = answered_at_decode(&mut service, call);
    let Some(host::Relayed::Answer { error, text }) = answer else { panic!("documentation answer") };
    assert!(!error);
    assert!(text.starts_with(b"server@"));
    assert_eq!(service.engine.as_ref().expect("engine").domain.deployment().commits, commits);
    assert_eq!(service.end(), None);
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "unexpected test outputs fail immediately")]
fn owned_capacity_refusal_preserves_the_opaque_address_without_a_tool_effect() {
    let (mut service, run) = fixtures::claimed_chat();
    let engine = service.engine.as_mut().expect("engine");
    let commits = engine.domain.deployment().commits;
    let mut taken_up = 0_u32;
    let mut busy = 0_u32;
    for (channel, name, completion) in
        [(7, b"first".as_slice(), 1), (7, b"second", 2), (8, b"foreign", 3), (7, b"opaque capacity name", 4)]
    {
        engine.step(root::Event::Worker(root::WorkerInput::Call {
            channel: Token::new(channel),
            call: Box::new(root::IncomingCall {
                start_contract: false,
                run: Token::new(run.task),
                attempt: Token::new(run.attempt),
                name: name.into(),
                tool: b"settings".as_slice().into(),
                input: Box::new([]),
                writes: false,
                deadline: skein_lib::Duration::from_secs(1),
                decoded: root::CallInput::Tool(root::Call {
                    completion,
                    position: 0,
                    tool: root::Tool::Settings { read: core::SettingsRead::Inventory, from: 0 },
                }),
            }),
        }));
        assert!(engine.pending.is_none(), "inputs enter only after the preceding route settles");
        let mut observed = false;
        for _ in 0_u32..256 {
            root::release(&mut engine.domain, &engine.env, &mut engine.requests);
            if engine.requests.is_empty() {
                engine.step(root::Event::Resume);
                root::release(&mut engine.domain, &engine.env, &mut engine.requests);
            }
            while let Some(request) = engine.requests.pop() {
                if let root::Request::Worker(worker) = request {
                    observed = true;
                    match worker {
                        root::WorkerRequest::Deliver(root::Delivery::Host(delivery)) => {
                            let (root::HostDelivery::Settings { .. } | root::HostDelivery::Render { .. }) = *delivery
                            else {
                                panic!("settings renderer: {delivery:?}")
                            };
                            taken_up += 1; // Leave the admitted call waiting for its renderer.
                        }
                        root::WorkerRequest::Deliver(root::Delivery::Link {
                            channel: addressed_channel,
                            down: host::LinkDown::Relayed { run: task, attempt, call, answer },
                        }) => {
                            assert_eq!(
                                (addressed_channel, task, attempt, call.as_ref()),
                                (Token::new(channel), Token::new(run.task), Token::new(run.attempt), name)
                            );
                            assert_eq!(channel, 7, "the link still ignores a foreign attempt");
                            assert_eq!(call.as_ref(), b"opaque capacity name");
                            assert_eq!(answer, host::Relayed::Busy);
                            busy += 1;
                        }
                        _ => panic!("unexpected worker output: {worker:?}"),
                    }
                }
            }
            if observed {
                break;
            }
        }
        assert_eq!(observed, channel == 7, "only the live link can take a route output");
    }
    assert_eq!((taken_up, busy), (2, 1), "the fleet takes only its live calls within room");
    assert_eq!(engine.domain.deployment().commits, commits, "no effect or commit from refusal");
}
