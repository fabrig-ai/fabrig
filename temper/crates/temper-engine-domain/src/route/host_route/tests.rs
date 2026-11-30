use super::*;
use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
use jig_domain_authority::{Answer, Executor, ExecutorFinding, Source};
use jig_domain_core::{self as core, CallPart, test_access};
use jig_domain_fleet as fleet;
use jig_domain_host::{LinkDown, Relayed};
use skein_lib::Queue;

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
    state.call_parts.insert(key, part.clone()).unwrap();
    let context = ChangeChoice { named: None, project: 1, producers: Box::new([PRODUCER]), ignored: Box::new([]) };
    let flight = Flight::new(key, NAME.into(), TOOL.into(), FlightRender::Change(Box::new(context)));
    domain.call_renders.insert(right, flight).unwrap();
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
        Request::Worker(crate::WorkerRequest::Deliver(Delivery::Link {
            channel: CHANNEL,
            down: LinkDown::Relayed {
                run,
                attempt,
                call: NAME.into(),
                answer: Relayed::Answer {
                    error: true,
                    text: b"Change member 1: producer charter 12; denied".as_slice().into()
                },
            },
        }))
    );
}
