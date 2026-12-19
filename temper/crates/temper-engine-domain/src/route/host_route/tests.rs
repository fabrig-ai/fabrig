use super::*;
use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
use jig_domain_authority::{Answer, Executor, ExecutorFinding, Source};
use jig_domain_core::{self as core, CallPart, test_access};
use jig_domain_fleet as fleet;
use skein_lib::Queue;

#[test]
fn a_staged_read_refusal_names_the_call_before_rendering() {
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let staged = Staged {
        start_contract: false,
        task,
        attempt: ATTEMPT,
        name: b"one read".as_slice().into(),
        tool: b"read_forge".as_slice().into(),
        body: Call {
            completion: key.completion,
            position: key.position,
            tool: crate::Tool::ReadForge {
                repository: skein_forge::api::Repository { forge: 1, repository: 1 },
                read: skein_forge::api::Read::Settings,
            },
        },
        reply_bound: None,
        first_read_check: 0,
    };
    let finding = jig_domain_authority::Finding::Grant { source: Source::Task };
    let refusal = host::AdmissionRefusal {
        check_position: 0,
        refused: ops::Refused {
            at: None,
            why: ops::Why::Denied { answer: Answer::Refuse, findings: Box::new([finding]) },
        },
        detail: host::AdmissionDetail::Read,
    };
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    admission_refused(&mut domain, &env, &mut decision, ReplyTo::new(Token::new(1)), key, staged, refusal);
    assert_eq!(
        domain.facts.pop(),
        Some(crate::Fact::ReadRefused {
            task,
            attempt: ATTEMPT,
            tool: b"read_forge".as_slice().into(),
            layer: "authority",
            reason: "connector read denied",
            findings: Box::new([finding]),
            error: None,
            job: None,
        }),
    );
}

#[test]
fn a_change_refusal_keeps_the_named_producer_words() {
    const PRODUCER: u32 = 12;
    const NAME: &[u8] = b"one change";
    const TOOL: &[u8] = b"change";
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let run = Token::new(task);
    let attempt = Token::new(ATTEMPT);
    let state = test_access::core_mut(&mut domain.engine);
    let right = fleet::admit_call(&mut state.fleet, &env.limits.fleet, CHANNEL, (run, attempt), NAME, true, true)
        .expect("a pending change call")
        .into_token();
    let part = CallPart::DelegationDenied { answer: Answer::Refuse, findings: Box::new([]) };
    state.calls.seed_decision(key, part.clone());
    let context = ChangeChoice { named: None, project: 1, producers: Box::new([PRODUCER]), ignored: Box::new([]) };
    let flight = Flight::new(key, NAME.into(), TOOL.into(), FlightRender::Change(Box::new(context)));
    domain.host_calls.begin_render(right, flight).unwrap();
    let mut requests = Queue::with_capacity(1);
    requests.push(core::Request::Held(Peer::Hosting(host::Assemble::Answer {
        to: ReplyTo::new(right),
        key,
        part,
        executors: Box::new([ExecutorFinding {
            member: 0,
            executor: Executor::Charter(PRODUCER),
            source: Source::Task,
        }]),
    })));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, requests);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    let _render = crate::tests::host_ports::next(&mut domain, &env);
    let rendered = crate::WorkerInput::RenderedHostCall {
        to: ReplyTo::new(right),
        answer: SettledAnswer::Host { error: true, body: b"denied".as_slice().into() },
    };
    crate::try_step(&mut domain, &env, crate::Event::Worker(rendered)).unwrap();
    assert_eq!(
        crate::tests::host_ports::next(&mut domain, &env),
        Request::Worker(crate::WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Answer {
            channel: CHANNEL,
            task,
            attempt: ATTEMPT,
            name: NAME.into(),
            call: SettledCall {
                serial: 1,
                tool: TOOL.into(),
                answer: SettledAnswer::Host {
                    error: true,
                    body: b"Change member 1: producer charter 12; denied".as_slice().into(),
                },
            },
        }))))
    );
}

#[test]
fn a_denied_branch_file_read_renders_the_phase_that_was_denied() {
    use skein_forge::api::Read;
    // The branch phase is the first read check; the file phase the next. Neither forge read has been made.
    for (check_position, tool, read) in [
        (0, b"read_branch".as_slice(), Some(Read::Branch { branch: b"other".as_slice().into() })),
        (1, b"read_file", None),
    ] {
        let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
        let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 1 };
        let staged = Staged {
            start_contract: false,
            task,
            attempt: ATTEMPT,
            name: b"one read".as_slice().into(),
            tool: b"read_forge".as_slice().into(),
            body: Call {
                completion: key.completion,
                position: key.position,
                tool: crate::Tool::ReadBranchFile {
                    repository: None,
                    branch: b"other".as_slice().into(),
                    path: b"file".as_slice().into(),
                    max_bytes: 0,
                },
            },
            reply_bound: None,
            first_read_check: 0,
        };
        let finding = jig_domain_authority::Finding::Grant { source: Source::Task };
        let refusal = host::AdmissionRefusal {
            check_position,
            refused: ops::Refused {
                at: None,
                why: ops::Why::Denied { answer: Answer::Refuse, findings: Box::new([finding]) },
            },
            detail: host::AdmissionDetail::Read,
        };
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        admission_refused(&mut domain, &env, &mut decision, ReplyTo::new(Token::new(1)), key, staged, refusal);
        let flight = domain.host_calls.render(&Token::new(1)).expect("the denied call's flight");
        assert_eq!(flight.tool.as_ref(), tool, "check {check_position}");
        let read = match read {
            Some(read) => Some(Box::new(read)),
            None => None,
        };
        assert_eq!(flight.render.read(), read, "check {check_position}");
    }
}
