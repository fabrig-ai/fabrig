//! A durable answer's report is part of its attempt's terminal decision
//! (temper/docs/design/domain/agent/project-charters.md, 6).

use super::projection_settled::live_task;
use crate::{Domain, Event, Limits, Parts, Request, StoreRequest, WorkerInput, Write};
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_fleet as fleet;
use jig_domain_host as host;

use jig_domain_link as link;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Queue, ReplyTo, Token};

// Start at the result decoder's boundary: the fleet has already fenced and
// handed out this answer, so the root holds it until the decoder returns.
pub(crate) const ATTEMPT: u64 = 7;
pub(crate) const CHANNEL: Token = Token::new(8);

fn claimed() -> (Domain, Env<Limits>, u64) {
    claimed_in(link::Phase::Answered)
}

pub(crate) fn claimed_in(phase: link::Phase) -> (Domain, Env<Limits>, u64) {
    place_claim(phase, live_task(None, tasks::Executor::Agent { charter: 1 }))
}

pub(super) fn place_claim(
    phase: link::Phase,
    (mut root, env, task): (Domain, Env<Limits>, u64),
) -> (Domain, Env<Limits>, u64) {
    let mut tasks_out = Queue::uncapped();
    for event in [
        tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(task)), task },
        tasks::Event::Claim {
            sources: Some(tasks::ClaimSources {
                build: "test".into(),
                settings: 1,
                source: Box::new([]),
                guide_limit: 1,
            }),
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons: tasks::Reasons::FIRST,
            account: None,
            reply_to: ReplyTo::new(Token::new(task)),
            task,
            attempt: ATTEMPT,
            resumed: false,
            budget: 1,
            writes: Box::new([]),
        },
    ] {
        tasks::step(
            &mut test_access::core_mut(&mut root.engine).tasks,
            &env.with(env.limits.tasks),
            event,
            &mut tasks_out,
        );
    }
    let open = test_access::core(&root.engine).tasks.task(task).unwrap().open_attempt().expect("an open attempt");
    assert_eq!(open.sources.as_ref().unwrap().guides, None);
    crate::tests::place_run_proof(&mut root, task, Some(0), ATTEMPT, CHANNEL);
    let run = Token::new(task);
    let attempt = Token::new(ATTEMPT);
    let mut out = Queue::uncapped();
    for event in [
        fleet::Event::Adopt {
            reply_to: ReplyTo::new(Token::new(task)),
            run,
            attempt,
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            job: None,
            kept_output: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: Box::new([]),
        },
        fleet::Event::Hello {
            channel: CHANNEL,
            worker: 0,
            hello: link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([link::Hosting { run, attempt, phase }]),
            },
        },
    ] {
        fleet::step(&mut test_access::core_mut(&mut root.engine).fleet, &env.with(env.limits.fleet), event, &mut out);
    }
    assert!(
        test_access::core(&root.engine).fleet.owns_attempt(CHANNEL, run, attempt),
        "worker adopted the hosted answer: {out:?}"
    );
    (root, env, task)
}

fn guides() -> Box<[tasks::Guide]> {
    Box::new([tasks::Guide {
        workspace: "acme/shop".into(),
        commit: "9f8e7d6c5b4a39000ff1e2d3c4b5a69788776655".into(),
        path: "AGENTS.md".into(),
        digest: [23; 32],
        bytes: 3201,
        whole: true,
    }])
}

fn result(root: &mut Domain, env: &Env<Limits>, task: u64) -> Option<tasks::AttemptRow> {
    let answer = jig_domain_core::engine::host::Answer::Run(Box::new(host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending: host::Ending::Parked { work: host::Work { left: None, saved: None } },
    }));
    let link = root.decode_answer(Token::new(task), Token::new(ATTEMPT), answer, Parts::none());
    crate::try_step(root, env, Event::Worker(WorkerInput::Link { channel: CHANNEL, link })).unwrap();
    attempt_write(root, env)
}

fn attempt_write(root: &mut Domain, env: &Env<Limits>) -> Option<tasks::AttemptRow> {
    let mut out = Queue::uncapped();
    crate::release(root, env, &mut out);
    let mut recorded = None;
    for request in out.into_boxed() {
        if let Request::Store(StoreRequest::Commit { number, writes }) = request {
            for write in writes {
                if let Write::Save(crate::Record::Core(core::Record::Tasks(tasks::Stored::Attempt(row)))) = write {
                    assert!(recorded.replace(row).is_none(), "the decision writes one row for the attempt");
                }
            }
            crate::try_step(root, env, Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
        }
    }
    recorded
}

fn send_guides(root: &mut Domain, env: &Env<Limits>, task: u64, channel: Token) -> Option<tasks::AttemptRow> {
    crate::try_step(
        root,
        env,
        Event::Worker(WorkerInput::Link {
            channel,
            link: crate::Link::Decoded(core::engine::host::In::Guides {
                run: Token::new(task),
                attempt: Token::new(ATTEMPT),
                guides: guides(),
            }),
        }),
    )
    .unwrap();
    attempt_write(root, env)
}

#[test]
fn a_guides_record_reaches_its_open_attempt_before_the_answer_closes_it() {
    let (mut root, env, task) = claimed();
    assert!(send_guides(&mut root, &env, task, Token::new(9)).is_none(), "a different channel cannot report");
    let row = send_guides(&mut root, &env, task, CHANNEL).expect("report kept on open attempt");
    assert_eq!((row.task, row.attempt), (task, ATTEMPT));
    assert!(row.ended.is_none());
    assert_eq!(row.sources.unwrap().guides, Some(guides()));
    let row = result(&mut root, &env, task).expect("the attempt closed");
    assert!(row.ended.is_some());
    assert_eq!(row.sources.unwrap().guides, Some(guides()));
}

#[test]
fn a_guides_replay_after_the_attempt_closed_is_dropped() {
    let (mut root, env, task) = claimed();
    let row = result(&mut root, &env, task).expect("the first answer closed the attempt");
    assert!(row.ended.is_some());
    assert_eq!(row.sources.unwrap().guides, None);
    // Replay from the fleet's pre-terminal view. The tasks guard must also
    // reject a report that already passed the fleet's fence.
    let (mut before, _, _) = claimed();
    ::core::mem::swap(
        &mut test_access::core_mut(&mut root.engine).fleet,
        &mut test_access::core_mut(&mut before.engine).fleet,
    );
    assert!(test_access::core(&root.engine).fleet.owns_attempt(CHANNEL, Token::new(task), Token::new(ATTEMPT)));
    assert!(send_guides(&mut root, &env, task, CHANNEL).is_none(), "the late report cannot write an attempt row");
}

fn call(task: u64, attempt: u64, completion: u32) -> Event {
    Event::Worker(WorkerInput::Call {
        channel: CHANNEL,
        call: Box::new(crate::IncomingCall {
            start_contract: false,
            run: Token::new(task),
            attempt: Token::new(attempt),
            name: Box::from(completion.to_be_bytes()),
            tool: b"see".as_slice().into(),
            input: Box::new([]),
            writes: false,
            deadline: Duration::from_secs(30),
            decoded: crate::CallInput::Tool(crate::Call {
                completion,
                position: 0,
                tool: crate::Tool::See { line: b"settings".as_slice().into(), from: 0, page: None },
            }),
        }),
    })
}

#[test]
fn a_staged_call_leaves_no_staging_and_only_take_up_makes_a_render_flight() {
    let (mut root, env, task) = claimed_in(link::Phase::Active);
    crate::try_step(&mut root, &env, call(task, ATTEMPT + 1, 1)).expect("stale envelope handled");
    assert!(root.host_calls.staged_empty());
    assert!(root.host_calls.renders_empty(), "a stale call was not taken up");
    crate::try_step(&mut root, &env, call(task, ATTEMPT, 1)).expect("live envelope handled");
    assert!(root.host_calls.staged_empty());
    assert_eq!(root.host_calls.renders_len(), 1, "one render flight");
    let key = crate::CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    assert_eq!(root.host_calls.rendering_for(key).expect("the one render flight").key, Some(key));
    let calls = env.limits.fleet.calls;
    for completion in 2..=calls {
        let _to = fleet::admit_call(
            &mut test_access::core_mut(&mut root.engine).fleet,
            &env.limits.fleet,
            CHANNEL,
            (Token::new(task), Token::new(ATTEMPT)),
            &completion.to_be_bytes(),
            false,
            true,
        )
        .expect("fill remaining call room");
    }
    crate::try_step(&mut root, &env, call(task, ATTEMPT, calls + 1)).expect("busy envelope handled");
    assert!(root.host_calls.staged_empty());
    assert_eq!(root.host_calls.renders_len(), 1, "busy call never became a render flight");
}

#[test]
fn staged_asks_leave_no_payload_after_drop_or_take_up() {
    use crate::wire::{Answer, Ask, Asking};
    use crate::{Delivery, HostDelivery, WorkerRequest};
    let (mut root, env, task) = claimed_in(link::Phase::Active);
    // The synthetic claim already stands for kept rows and their deployment header.
    test_access::core_mut(&mut root.engine).counters = core::Counters::new(root.deployment());
    for (number, attempt) in [(1, ATTEMPT + 1), (2, ATTEMPT)] {
        let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(attempt), number };
        crate::try_step(
            &mut root,
            &env,
            Event::Worker(WorkerInput::Ask { asking, decoded: Some(Box::new(Ask::Reds)) }),
        )
        .expect("ask handled");
        assert!(root.host_calls.asks_empty(), "ask {number} staging is only for the fence");
        let mut out = Queue::uncapped();
        crate::release(&mut root, &env, &mut out);
        crate::release(&mut root, &env, &mut out);
        if attempt == ATTEMPT {
            let Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(delivery)))) = out.pop() else {
                panic!("the admitted ask has an immediate typed answer: {out:?}")
            };
            assert_eq!(
                *delivery,
                HostDelivery::Asked {
                    refused_at_fence: false,
                    asking,
                    answer: Answer::Reds { reds: Box::new([]), watch: Box::new([]) }
                }
            );
            assert!(root.host_calls.asks_empty(), "the answered ask no longer owns a staged payload");
        } else {
            assert_eq!(
                out.pop(),
                Some(Request::Worker(WorkerRequest::Deliver(Delivery::Link {
                    channel: CHANNEL,
                    down: link::LinkDown::Asked {
                        run: asking.run,
                        attempt: asking.attempt,
                        number,
                        answer: link::AskAnswer::Refused
                    },
                })))
            );
        }
        assert!(out.is_empty(), "only the ask's answer: {out:?}");
    }
}

#[test]
fn a_held_jig_call_replay_needs_no_render_context() {
    use crate::{Delivery, WorkerRequest};
    use core::engine::host::{Decoded, Hosting};

    use super::{projection_settled::make_task, resume_fixture as fixture};
    let mut limits = fixture::limits();
    limits.fleet.calls = 2;
    let (mut root, env) = fixture::root_with_config_and_limits(fixture::config(7), &limits);
    fixture::settle_runtime(&mut root, &env);
    let task = make_task(
        &mut root,
        &env,
        None,
        tasks::Executor::Agent { charter: 1 },
        tasks::Party::Deployment { project: 1 },
    );
    let (mut root, env, task) = place_claim(link::Phase::Active, (root, env, task));
    let run = Token::new(task);
    let attempt = Token::new(ATTEMPT);
    let key = core::CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let name = b"one call".as_slice();
    let tool = b"mark_read".as_slice();
    let words = b"the first rendered answer".as_slice();
    let deployment = root.deployment();
    let state = test_access::core_mut(&mut root.engine);
    state.counters = core::Counters::new(deployment);
    state.calls.seed_decision(key, core::CallPart::Unavailable);
    let to =
        fleet::admit_call(&mut state.fleet, &env.limits.fleet, CHANNEL, (run, attempt), name, false, true).unwrap();
    let delivery = Delivery::Hosting(Box::new(Hosting::Rendered {
        to,
        key,
        call: core::SettledCall {
            serial: 0,
            tool: tool.into(),
            answer: core::SettledAnswer::Host { error: false, body: words.into() },
        },
    }));
    let Request::ToChild(released) = temper_engine_domain_boundary::delivery_output(delivery) else {
        panic!("settlement is a child continuation");
    };
    crate::try_step(&mut root, &env, Event::Released(released)).unwrap();

    let arrive = Event::Worker(WorkerInput::Call {
        channel: CHANNEL,
        call: Box::new(crate::IncomingCall {
            start_contract: false,
            run,
            attempt,
            name: name.into(),
            tool: tool.into(),
            input: Box::new([]),
            writes: false,
            deadline: Duration::from_secs(1),
            decoded: crate::CallInput::Jig {
                from: 0,
                decoded: Decoded::Act {
                    completion: 1,
                    position: 0,
                    carrying: None,
                    op: Box::new(jig_domain_contract::ops::Op::MarkRead { messages: Box::new([]) }),
                },
            },
        }),
    });
    crate::try_step(&mut root, &env, arrive).unwrap();
    assert!(root.host_calls.jig_empty(), "replay must not wait for a render that won't be requested");
    assert!(root.host_calls.renders_empty());

    let mut out = Queue::uncapped();
    crate::release(&mut root, &env, &mut out);
    let Some(Request::Store(StoreRequest::Commit { number, .. })) = out.pop() else { panic!("settlement is written") };
    assert!(out.is_empty(), "no reply before the first answer's commit");
    crate::release(&mut root, &env, &mut out);
    assert!(out.is_empty(), "the retry waits for durability too");
    crate::try_step(&mut root, &env, Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
    // A taken event can leave one empty door pass before a held output.
    for _ in 0_u32..2 {
        let Request::ToChild(resume) = release_replay(&mut root, &env) else {
            panic!("each reply has an engine continuation");
        };
        crate::try_step(&mut root, &env, Event::Released(resume)).unwrap();
        assert_eq!(
            release_replay(&mut root, &env),
            Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(crate::HostDelivery::Answer {
                channel: CHANNEL,
                task,
                attempt: ATTEMPT,
                name: name.into(),
                call: core::SettledCall {
                    serial: 1,
                    tool: tool.into(),
                    answer: core::SettledAnswer::Host { error: false, body: words.into() },
                },
            }))))
        );
    }
}

fn release_replay(root: &mut Domain, env: &Env<Limits>) -> Request {
    let mut out = Queue::uncapped();
    for _ in 0_u32..2 {
        crate::release(root, env, &mut out);
        if let Some(request) = out.pop() {
            assert!(out.is_empty(), "release one replay output");
            return request;
        }
    }
    panic!("the replay output is due");
}
