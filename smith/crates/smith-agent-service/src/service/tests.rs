use super::down::domain_down;
use super::routing::io_down;
use super::stages::backlog;
use super::up::{component_up, domain_up, lower_events};
use setup::{Input, enter};
use skein_lib::{List, ReplyTo};
mod lifecycles;
mod setup;

pub(crate) use setup::{account_request, account_service, charter, configuration, domain_configuration};
use setup::{
    admit_pending, admitted, assert_cancel, at_watermark, decoded_start, event_service, host_message,
    interrupted_before_admission, preparing_message_run, service, watermark, with_channel_streams, with_input,
    without_channel,
};

use super::request::domain_request;
use super::routing::{record_usage, route_io_event, route_owned_io, route_submission};
use super::teardown::Step;
use super::up::channel_event;
use super::*;
use skein_lib::Duration;
use teardown::{Answer, Close};

#[test]
fn a_child_program_fault_reaches_operator_diagnostics_without_capture() {
    for (seed, activation) in [(1, 2), (1, 3), (2, 2), (2, 3)] {
        let mut agent = diagnostic_parent(seed, activation);
        assert!(agent.stages.events.is_none(), "capture is disabled");
        let (main, _) = diagnostic_prompt(&mut agent);
        let ask = run::Ask::SubAgent {
            brief: b"Inspect the task".as_slice().into(),
            families: run::charter::Families {
                tools: run::charter::Tools { inspect: false, modify: false, shell: false },
                agents: false,
            },
            llm: None,
            share: run::Share::UNASKED,
        };
        diagnostic_answer(&mut agent, main, ask);
        let (child, _) = diagnostic_prompt(&mut agent);
        enter(
            &mut agent,
            Input::Provider(llm::ToDomain::Failed {
                owner: child,
                failure: domain::llm::Failure::Program { exit: Some(73) },
                evidence: domain::llm::Evidence::Unsent,
                detail: b"program stopped\ndistinctive stderr tail".as_slice().into(),
                report: domain::llm::Report::none(),
            }),
        );
        component_up(&mut agent.stages, Some(&mut agent.frame));
        domain_up(&mut agent.stages, &mut agent.frame);
        let (again, prompt) = diagnostic_prompt(&mut agent);
        assert_eq!(again, main);
        let result = prompt.messages.last().expect("parent feedback").content.first().expect("tool result");
        let domain::llm::Block::ToolResult { result: domain::llm::Returned::Text { text, .. }, .. } = result else {
            panic!("child feedback: {result:?}")
        };
        assert!(skein_lib::bytes::find(text, b"unanswered end=fault:program").is_some());
        assert!(
            skein_lib::bytes::find(text, b"distinctive stderr").is_none(),
            "operator detail stays outside model history"
        );
        diagnostic_answer(
            &mut agent,
            main,
            run::Ask::Finish {
                outcome: run::outcome::Declared::Report(run::outcome::Report {
                    text: b"Parent succeeded".as_slice().into(),
                    fields: Box::default(),
                }),
            },
        );
        diagnostic_success(&mut agent);
        assert_child_diagnostic(&mut agent, child);
    }
}

fn assert_child_diagnostic(agent: &mut Service, child: Token) {
    let (owner, fault) = agent.pop_program_diagnostic().expect("child fault has an independent operator diagnostic");
    assert_eq!(owner, child);
    let run::Fault::Program { name, exit, detail } = fault else { panic!("typed program fault") };
    assert_eq!(name.as_ref(), b"claude_code");
    assert_eq!(exit, Some(73));
    assert_eq!(detail.as_ref(), b"program stopped\ndistinctive stderr tail");
    assert!(agent.pop_program_diagnostic().is_none(), "one diagnostic per failure");
}

#[test]
fn program_diagnostics_bound_backlog_and_retain_the_stderr_tail() {
    let mut agent = service();
    let count = agent.stages.limits.queue;
    let mut detail = Box::new([b'x'; 4096]);
    for (target, source) in detail.iter_mut().rev().zip(b"\nlast stderr\x1b[31m".iter().rev()) {
        *target = *source;
    }
    for owner in 0..=count {
        enter(
            &mut agent,
            Input::Provider(llm::ToDomain::Failed {
                owner: Token::new(u64::from(owner)),
                failure: domain::llm::Failure::Program { exit: None },
                evidence: domain::llm::Evidence::Unsent,
                detail: detail.clone(),
                report: domain::llm::Report::none(),
            }),
        );
    }
    for _ in 0_u32..2 {
        component_up(&mut agent.stages, Some(&mut agent.frame));
    }
    assert_eq!(agent.stages.llm_events.len(), 1, "full diagnostics retain the next failure upstream");
    let (_, fault) = agent.pop_program_diagnostic().expect("first failure");
    let run::Fault::Program { exit, detail, .. } = fault else { panic!("typed program fault") };
    assert_eq!(exit, None);
    assert_eq!(detail.len(), smith_events::DETAIL_BYTES, "the operator tail is bounded");
    assert!(detail.ends_with(b"\nlast stderr\x1b[31m"), "stderr suffix is retained");
    component_up(&mut agent.stages, Some(&mut agent.frame));
    assert!(agent.stages.llm_events.is_empty(), "draining resumes upstream delivery");
    let mut remaining = 0;
    while agent.pop_program_diagnostic().is_some() {
        remaining += 1;
    }
    assert_eq!(remaining, count, "every admitted failure drains once");
}

fn diagnostic_parent(seed: u64, activation: u64) -> Service {
    let mut charter = charter(&smith_agent_world::Settings::calm(1));
    charter.conventions = None;
    charter.models = Box::default();
    charter.llm.account = None;
    charter.grants.tools = run::charter::Tools { inspect: false, modify: false, shell: false };
    charter.outcome = run::outcome::OutcomeSpec {
        change: None,
        verdicts: Box::default(),
        failure: None,
        report: Some(run::outcome::TextSpec { max: 1024, fields: Box::default() }),
    };
    let mut config = configuration();
    config.domain = domain_configuration(&charter);
    config.limits.domain.configured_endpoint_bytes =
        config.limits.domain.configured_endpoint_bytes.checked_add(128).expect("room for program declaration");
    config.domain.programs =
        Box::new([domain::Program { endpoint: charter.llm.endpoint, name: b"claude_code".as_slice().into() }]);
    let mut agent = Service::new(config, seed).expect("diagnostic service");
    enter(
        &mut agent,
        Input::Domain(domain::Event::Start(domain::Start {
            parts: Box::default(),
            tell_parts: false,
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            activation,
            identity: None,
            charter,
            workspace: None,
            grants: Box::default(),
            transcript: None,
            answered: Box::default(),
            messages: Box::default(),
            window: domain::Window { turns: u32::MAX, bytes: u64::MAX },
        })),
    );
    domain_up(&mut agent.stages, &mut agent.frame);
    agent
}

fn diagnostic_prompt(agent: &mut Service) -> (Token, domain::llm::Prompt) {
    for _ in 0_u32..16 {
        while let Some(request) = agent.stages.domain_requests.pop() {
            if let domain::Request::Lower(domain::Lower::Complete { owner, prompt, .. }) = request {
                return (owner, prompt);
            }
        }
        agent.frame.domain.reclaim();
        domain_up(&mut agent.stages, &mut agent.frame);
    }
    panic!("script must reach its next provider prompt");
}

fn diagnostic_answer(agent: &mut Service, owner: Token, ask: run::Ask) {
    enter(
        agent,
        Input::Provider(llm::ToDomain::Completed {
            owner,
            completion: domain::llm::Completion {
                served: smith_domain::llm::ServedSpeed::Unreported,
                reasoning_dropped: Box::default(),
                display_replay: Box::default(),
                stop: domain::llm::Stop::ToolUse,
                usage: domain::llm::Usage::ZERO,
                content: Box::new([domain::llm::Said::ToolCall {
                    id: b"call".as_slice().into(),
                    name: b"served".as_slice().into(),
                    input: b"{}".as_slice().into(),
                    call: domain::llm::Decoded::Served { ask },
                    replay: None,
                }]),
            },
        }),
    );
    component_up(&mut agent.stages, Some(&mut agent.frame));
    domain_up(&mut agent.stages, &mut agent.frame);
}

fn diagnostic_success(agent: &mut Service) {
    for _ in 0_u32..16 {
        while let Some(request) = agent.stages.domain_requests.pop() {
            if let domain::Request::Answer { answer, .. } = request {
                let run::Answer::Accepted { .. } = answer else { panic!("parent succeeds: {answer:?}") };
                return;
            }
        }
        agent.frame.domain.reclaim();
        domain_up(&mut agent.stages, &mut agent.frame);
    }
    panic!("parent must answer");
}

#[test]
fn a_colocated_host_gets_typed_machine_terminals_without_an_agent_channel() {
    let mut effects = Effects::new(configuration(), 1).expect("bounded effects");
    effects.request(smith_domain::Lower::ProbeHooks {
        owner: Token::new(17),
        at: run::Place { root: Token::new(19), path: Box::from(b"checks".as_slice()) },
        deadline: Time::from_nanos(50),
    });
    effects.iterate(Time::ZERO, Wall::EPOCH);
    effects.iterate(Time::ZERO, Wall::EPOCH);
    let Some(smith_domain::Below::HooksProbed { owner, hooks: Some(run::Hooks::UNREADABLE) }) = effects.event() else {
        panic!("typed machine terminal")
    };
    assert_eq!(owner, Token::new(17));
    assert!(effects.event().is_none());
    assert!(effects.submissions().is_empty());
    let grant = domain::Grant {
        renewable: true,
        name: domain::GrantName { account: 0, generation: 1 },
        valid: Duration::from_secs(60),
    };
    let value = smith_protocol_translate::GrantValue::Bearer(Box::from(&b"token"[..]));
    effects.grant(grant, &value, Time::ZERO).expect("first grant");
    effects.grant(grant, &value, Time::from_nanos(1)).expect("same saved generation on another activation");
    effects.close();
    for _ in 0..3_u32 {
        effects.iterate(Time::ZERO, Wall::EPOCH);
    }
    assert!(effects.closed());
}

#[test]
fn each_grant_value_installs_its_scheme() {
    use skein_llm::Scheme;
    use smith_protocol_translate::GrantValue;
    let rows = [
        (GrantValue::Bearer(Box::from(&b"value"[..])), Scheme::Bearer),
        (GrantValue::Key(Box::from(&b"value"[..])), Scheme::Key),
    ];
    for (index, (input, scheme)) in rows.into_iter().enumerate() {
        let installed = credential(&input).expect("installable form");
        assert_eq!(installed.scheme, scheme, "row {index}");
    }
}

#[test]
fn io_routes_preserve_component_owner_and_retire_on_close() {
    let (mut service, route) = setup::llm_route(Token::new(42));
    route_owned_io(&mut service.stages, io::Event::Closed { owner: route });
    assert_eq!(service.stages.owners.len(), 1);
    service.stages.owners.reclaim();
    assert!(service.stages.owners.is_empty());
}

#[test]
fn machine_terminal_and_channel_message_keep_their_domain_names() {
    let mut service = service();
    let owner = Token::new(42);
    enter(&mut service, Input::Machine(machine::ToDomain::HooksProbed { owner, hooks: Some(run::Hooks::UNREADABLE) }));
    component_up(&mut service.stages, Some(&mut service.frame));
    match service.stages.domain_events.pop().expect("terminal") {
        domain::Event::Below(smith_domain::Below::HooksProbed { owner: observed, hooks }) => {
            assert_eq!(observed, owner);
            assert_eq!(hooks, Some(run::Hooks::UNREADABLE));
        }
        other => panic!("unexpected terminal: {other:?}"),
    }
    channel_event(
        &mut service.stages,
        &mut service.frame,
        channel::Heard::Message {
            finish_requested: true,
            name: owner,
            label: Box::from(&b"host"[..]),
            text: Box::from(&b"hello"[..]),
        },
    );
    assert_eq!(service.stages.pending_messages.len(), 1);
    assert!(service.stages.domain_events.is_empty());
    let mut service = admit_pending(service, 9);
    domain_down(&mut service.stages, Some(&mut service.frame));
    match service.stages.domain_events.pop().expect("message") {
        domain::Event::Message { finish_requested: true, run, name, label, text } => {
            assert_eq!(label.as_ref(), b"host");
            assert_eq!(run, Token::new(9));
            assert_eq!(name, owner);
            assert_eq!(&*text, b"hello");
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn llm_and_host_terminals_reach_the_domain_with_their_owners() {
    let mut service = service();
    let owner = Token::new(73);
    enter(&mut service, Input::Provider(llm::ToDomain::Cancelled { owner }));
    component_up(&mut service.stages, Some(&mut service.frame));
    match service.stages.domain_events.pop().expect("LLM terminal") {
        domain::Event::Below(smith_domain::Below::Cancelled { owner: observed }) => assert_eq!(observed, owner),
        other => panic!("unexpected LLM terminal: {other:?}"),
    }
    let relay = run::RelayName { owner: Token::new(5), attempt: 1 };
    channel_event(
        &mut service.stages,
        &mut service.frame,
        channel::Heard::Event {
            event: Box::new(smith_domain::Event::HostReturned {
                relay,
                reply: run::HostReply::Unanswered(run::Unanswered::Lost),
            }),
        },
    );
    match service.stages.domain_events.pop().expect("host terminal") {
        domain::Event::HostReturned { relay: observed, reply } => {
            assert_eq!(observed, relay);
            assert_eq!(reply, run::HostReply::Unanswered(run::Unanswered::Lost));
        }
        other => panic!("unexpected host terminal: {other:?}"),
    }
}

#[test]
fn kernel_cancel_targets_the_right_layer_operation() {
    let mut service = service();
    assert_eq!(service.stages.submitted, 1, "the file layer's initial seed");
    for submit in [
        kernel::Submit { op: Token::new(11), kind: kernel::Op::Close { fd: kernel::Fd::new(3) } },
        kernel::Submit { op: Token::new(file_layer::LANE | 0x0b), kind: kernel::Op::Close { fd: kernel::Fd::new(4) } },
        kernel::Submit {
            op: Token::new(file_layer::LANE | 0x0c),
            kind: kernel::Op::Cancel { target: Token::new(file_layer::LANE | 0x0b) },
        },
    ] {
        let submitted = service.stages.submitted;
        route_submission(&mut service.stages, submit);
        assert_eq!(service.stages.submitted, submitted + 1, "every routed submission advances the file seed");
    }
    let io = service.stages.submissions.pop().expect("io close");
    let file = service.stages.submissions.pop().expect("file close");
    let cancel = service.stages.submissions.pop().expect("file cancel");
    assert_ne!(io.op, file.op);
    assert_eq!(cancel.kind, kernel::Op::Cancel { target: file.op });
}

#[test]
fn termination_signal_leaves_the_admitted_run_to_its_host() {
    let mut service = admitted(91);
    for _ in 0_u32..2 {
        route_io_event(
            &mut service.stages,
            Some(&mut service.frame),
            io::Event::Shutdown { signal: kernel::ServiceSignal::Terminate, from: Some(Token::new(17)) },
        );
        assert!(service.stages.domain_events.is_empty(), "the signal is not a cancel");
    }
    let notice = service.stages.pending_signal.as_ref().expect("signal retained for the channel");
    assert_eq!(notice.signal, smith_channel::Signal::Terminate);
    assert_eq!(notice.from, Some(17));
    channel_event(&mut service.stages, &mut service.frame, channel::Heard::Cancel);
    assert_cancel(&mut service.stages.domain_events, Token::new(91));
    assert!(service.stages.pending_signal.is_none(), "the host has decided");
    route_io_event(
        &mut service.stages,
        Some(&mut service.frame),
        io::Event::Shutdown { signal: kernel::ServiceSignal::Terminate, from: None },
    );
    assert_cancel(&mut service.stages.domain_events, Token::new(91));
}

#[test]
fn signal_during_opening_waits_to_tell_the_admitted_host() {
    let service = interrupted_before_admission(19);
    assert!(service.stages.domain_events.is_empty(), "admission owes no cancel");
    assert_eq!(service.stages.admission.run(), Some(Token::new(19)));
    let notice = service.stages.pending_signal.as_ref().expect("tell the host after admission");
    assert_eq!(notice.signal, smith_channel::Signal::Interrupt);
    assert_eq!(notice.from, None);
}

#[test]
fn a_failed_write_after_a_signal_cancels_the_live_run() {
    let mut service = admitted(19);
    route_io_event(
        &mut service.stages,
        Some(&mut service.frame),
        io::Event::Shutdown { signal: kernel::ServiceSignal::Terminate, from: None },
    );
    assert!(service.stages.domain_events.is_empty());
    channel_event(&mut service.stages, &mut service.frame, channel::Heard::WriteFailed);
    let Some(domain::Event::Disconnected { run }) = service.stages.domain_events.pop() else {
        panic!("failed output abandons durable credit")
    };
    assert_eq!(run, Token::new(19));
}

#[test]
fn channel_loss_releases_an_admitted_runs_durable_credit_without_a_signal() {
    let mut service = admitted(19);
    channel_event(
        &mut service.stages,
        &mut service.frame,
        channel::Heard::Ended { why: skein_channel::Closed::Stream },
    );
    let Some(domain::Event::Disconnected { run }) = service.stages.domain_events.pop() else {
        panic!("lost input abandons durable credit")
    };
    assert_eq!(run, Token::new(19));
    assert_eq!(failure(&service), Some(Failure::ChannelEnded));
}

#[test]
fn channel_loss_before_answer_keeps_a_concrete_failure_reason() {
    let mut service = service();
    channel_event(
        &mut service.stages,
        &mut service.frame,
        channel::Heard::Ended { why: skein_channel::Closed::Truncated },
    );
    assert_eq!(failure(&service), Some(Failure::ChannelEnded));
    assert_eq!(
        service.stages.teardown,
        Teardown::Answered { at: Time::ZERO, answer: Answer::Unsent(Failure::ChannelEnded), close: Close::Graceful }
    );
}

#[test]
fn the_answer_requests_every_close_in_one_pass() {
    let mut service = with_channel_streams(Some(Token::new(13)));
    service.stages.mark_failed(Failure::Send);
    teardown::answered(&mut service.stages);
    assert!(!service.stages.llm.closed());
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert!(service.stages.llm.closed(), "an empty pool reports its close immediately");
    for expected in [11, 12] {
        match service.stages.io_requests.pop() {
            Some(io::Request::Close { entity }) => assert_eq!(entity, Token::new(expected)),
            unexpected => panic!("one close per descriptor: {unexpected:?}"),
        }
    }
    assert_eq!(
        service.stages.teardown,
        Teardown::Closing {
            at: Time::ZERO,
            answer: Answer::Unsent(Failure::Send),
            close: Close::Graceful,
            step: Step::Components,
        }
    );
}

#[test]
fn a_sent_answer_keeps_its_channel_output_right_until_finish() {
    let mut service = with_channel_streams(None);
    teardown::answered(&mut service.stages);
    teardown::follow(&mut service.stages, Some(&service.frame));
    match service.stages.io_requests.pop() {
        Some(io::Request::Close { entity }) => assert_eq!(entity, Token::new(11)),
        unexpected => panic!("input close: {unexpected:?}"),
    }
    assert!(service.stages.io_requests.is_empty(), "the channel owns its queued frames and output finish");
}

#[test]
fn an_answer_requests_its_close_at_once() {
    let mut service = with_input();
    for _ in 0..service.stages.limits.queue {
        enter(&mut service, Input::IoRequest(io::Request::Usage { owner: Token::new(1) }));
    }
    teardown::answered(&mut service.stages);
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert_eq!(
        service.stages.teardown,
        Teardown::Closing { at: Time::ZERO, answer: Answer::Sent, close: Close::Graceful, step: Step::Components }
    );
    assert!(service.stages.llm.closed());
    for _ in 0..service.stages.limits.queue {
        let Some(io::Request::Usage { .. }) = service.stages.io_requests.pop() else {
            panic!("the existing IO requests keep their order")
        };
    }
    let Some(io::Request::Close { entity }) = service.stages.io_requests.pop() else {
        panic!("the input close is requested immediately")
    };
    assert_eq!(entity, Token::new(11));
    assert_eq!(done(&service), None);
}

#[test]
fn done_is_some_only_when_closed() {
    let mut service = without_channel();
    assert_eq!(done(&service), None);
    teardown::answered(&mut service.stages);
    assert_eq!(done(&service), None);
    teardown::follow(&mut service.stages, Some(&service.frame));
    enter(&mut service, Input::OperationSubmitted);
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert_eq!(done(&service), None);
    enter(&mut service, Input::OperationCompleted);
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert_eq!(
        service.stages.teardown,
        Teardown::Closing { at: Time::ZERO, answer: Answer::Sent, close: Close::Graceful, step: Step::Stream }
    );
    assert_eq!(done(&service), None);
    assert!(work_pending(&service, Time::ZERO), "the last close wakes the phase after reclaim");
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert_eq!(done(&service), Some(true));
}

#[test]
fn a_deferred_io_completion_keeps_the_service_awake_and_unsettled() {
    let mut service = without_channel();
    teardown::answered(&mut service.stages);
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert!(teardown::components_closed(&service.stages, Some(&service.frame)));
    let owner = Token::new(41);
    service.stages.io_requests.push(io::Request::Usage { owner });
    service.stages.io_requests.push(io::Request::Window { owner, stream: Token::new(42) });
    io_down(&mut service.stages, Some(&mut service.frame));
    let submitted = service.stages.submissions.pop().expect("usage reaches the kernel");
    service.stages.completions.push(kernel::Complete {
        op: submitted.op,
        kind: submitted.kind,
        result: Ok(kernel::Done::Usage(kernel::Usage::ZERO)),
    });
    // Hold ready work first, then let it drain without room for a completion.
    service.stages.io_submissions = Queue::with_capacity(0);
    up::io_up(&mut service.stages, Some(&mut service.frame));
    assert!(service.frame.io.is_ready());
    assert!(service.stages.completions.is_empty());
    assert_eq!(service.stages.in_flight, 0);
    assert_eq!(service.stages.io_completions.len(), 1);
    service.stages.io_submissions = Queue::with_capacity(1);
    up::io_up(&mut service.stages, Some(&mut service.frame));
    assert!(!service.frame.io.is_ready());
    assert_eq!(service.stages.io_completions.len(), 1);
    assert_eq!(service.stages.io_events.pop(), Some(io::Event::Window { owner, window: io::Window::Gone }));
    assert!(service.stages.io_events.is_empty());
    assert!(!teardown::components_closed(&service.stages, Some(&service.frame)), "the completion still owes its event");
    assert!(work_pending(&service, Time::ZERO), "the retained completion must prevent sleep");
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert_eq!(
        service.stages.teardown,
        Teardown::Closing { at: Time::ZERO, answer: Answer::Sent, close: Close::Graceful, step: Step::Components }
    );
    service.stages.io_submissions = Queue::uncapped();
    up::io_up(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.io_completions.is_empty());
    assert_eq!(
        service.stages.io_events.pop(),
        Some(io::Event::Usage { owner, usage: io::Measured::Read(kernel::Usage::ZERO) })
    );
    service.frame.io.reclaim();
    assert!(teardown::components_closed(&service.stages, Some(&service.frame)));
}

#[test]
fn a_settled_event_producer_is_runnable_before_its_usage_request() {
    let mut service = event_service();
    teardown::answered(&mut service.stages);
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert!(work_pending(&service, Time::ZERO), "usage must be requested before the kernel waits");
    teardown::follow(&mut service.stages, Some(&service.frame));
    match service.stages.io_requests.pop() {
        Some(io::Request::Usage { owner }) => assert_eq!(owner, USAGE_OWNER),
        unexpected => panic!("usage request: {unexpected:?}"),
    }
    assert_eq!(done(&service), None);
    assert!(!teardown::work_pending(&service.stages, Some(&service.frame)), "the usage terminal is owed exactly once");
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert!(service.stages.io_requests.is_empty());
}

#[test]
fn usage_writes_the_session_end_before_the_stream_closes() {
    let mut service = event_service();
    teardown::answered(&mut service.stages);
    teardown::follow(&mut service.stages, Some(&service.frame));
    teardown::follow(&mut service.stages, Some(&service.frame));
    service.stages.io_requests.pop().expect("usage request");
    record_usage(&mut service.stages, Some(&service.frame), io::Measured::Unread);
    assert!(service.pop_usage_unread());
    assert_eq!(
        service.stages.teardown,
        Teardown::Closing { at: Time::ZERO, answer: Answer::Sent, close: Close::Graceful, step: Step::Stream }
    );
    assert_eq!(done(&service), None);
    teardown::follow(&mut service.stages, Some(&service.frame));
    assert_eq!(done(&service), Some(true));
}

#[test]
fn effects_report_their_handoffs_backlog() {
    let mut effects = Effects::new(configuration(), 1).expect("bounded effects");
    let owner = Token::new(17);
    assert_eq!(effects.backlog(), 0);
    effects.request(smith_domain::Lower::Cancel { owner });
    assert_eq!(effects.backlog(), 1, "one domain request waits for the lower stages");
    effects.io_event(io::Event::Resized);
    assert_eq!(effects.backlog(), 2, "one IO event waits for routing");
    effects.io_requests().push(io::Request::Close { entity: owner });
    assert_eq!(effects.backlog(), 3, "one IO request waits for the colocated owner");
    effects.io_requests().pop().expect("the colocated owner takes its request");
    assert_eq!(effects.backlog(), 2);
}

#[test]
fn a_message_waits_at_the_watermark_and_is_taken_once_the_backlog_falls() {
    let mut service = at_watermark();
    enter(&mut service, Input::Host(host_message(31)));
    enter(&mut service, Input::Host(host_message(32)));
    iterate(&mut service, Time::ZERO, Wall::EPOCH);
    assert_eq!(service.stages.channel_events.len(), 2, "neither message entered the domain");
    assert!(service.stages.domain_events.is_empty());
    assert_eq!(backlog(&service.stages), u64::from(service.stages.limits.queue));
    for _ in 0_u32..2 {
        service.stages.submissions.pop().expect("shell takes two submissions");
    }
    io_down(&mut service.stages, Some(&mut service.frame));
    assert_eq!(service.stages.io_submissions.len(), service.stages.limits.queue - 2);
    // Inspect this iteration's domain-facing boundary before domain_up consumes it.
    component_up(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.channel_events.is_empty());
    for expected in [31, 32] {
        let Some(domain::Event::Message { run, name, .. }) = service.stages.domain_events.pop() else {
            panic!("message reaches the domain in host order")
        };
        assert_eq!(run, Token::new(9));
        assert_eq!(name, Token::new(expected));
    }
}

#[test]
fn a_domain_entrance_waits_until_the_previous_entrances_facts_reach_the_sinks() {
    const FIRST: u64 = 31;
    const SECOND: u64 = 32;
    const TRACE: Token = Token::new(400);
    // One message fact from each of the two queued entrances.
    const FACTS: u32 = 2;
    let (mut service, run) = preparing_message_run();
    let sinks = service.stages.events.as_mut().unwrap().sinks();
    sinks
        .add(smith_protocol_events::sinks::Destination::Trace, TRACE, smith_protocol_events::sinks::Delivery::Complete)
        .unwrap();
    // As in the slow complete-destination fixture, withhold its IO credit
    // and fill ordinary lines until the sink stops accepting observations.
    for _ in 0..service.stages.limits.queue {
        if !sinks.takes() {
            break;
        }
        sinks.record(&smith_events::Record {
            t_ms: 0,
            event: smith_events::Event::MessageUnread(smith_events::MessageUnread { run: 1, name: 0 }),
        });
    }
    for name in [FIRST, SECOND] {
        enter(
            &mut service,
            Input::Domain(domain::Event::Message {
                finish_requested: false,
                run,
                name: Token::new(name),
                label: Box::from(b"host".as_slice()),
                text: Box::from(b"hello".as_slice()),
            }),
        );
    }
    domain_up(&mut service.stages, &mut service.frame);
    assert!(!service.stages.events.as_ref().unwrap().takes(), "the complete sink is stalled");
    assert!(service.stages.domain_requests.is_empty(), "effects do not hold the next entrance");
    assert!(&service.frame.domain.has_facts(), "the first entrance awaits its sink");
    assert_eq!(service.stages.domain_events.len(), 1, "the second entrance has not run");
    domain_up(&mut service.stages, &mut service.frame);
    assert_eq!(service.stages.domain_events.len(), 1, "waiting again cannot advance the second entrance");
    smith_protocol_events_fixtures::sinks::drain_ready(service.stages.events.as_mut().unwrap().sinks(), TRACE);
    let mut names = List::with_capacity(FACTS);
    for _ in [FIRST, SECOND] {
        domain_up(&mut service.stages, &mut service.frame);
        for record in
            smith_protocol_events_fixtures::sinks::drain_ready(service.stages.events.as_mut().unwrap().sinks(), TRACE)
        {
            match record.event {
                smith_events::Event::MessageReceived(message) => {
                    names.push(message.name).expect("one fact per entrance");
                }
                unexpected => panic!("each entrance emits its message fact: {unexpected:?}"),
            }
        }
    }
    assert_eq!(&*names.into_boxed(), &[FIRST, SECOND], "all first-entrance facts reach the sink before the second's");
    assert!(service.stages.domain_events.is_empty());
    assert!(!&service.frame.domain.has_facts());
}

#[test]
fn an_answer_is_taken_past_the_watermark() {
    let mut service = at_watermark();
    // These advance admitted work and can increase the backlog.
    let relay = run::RelayName { owner: Token::new(5), attempt: 1 };
    enter(
        &mut service,
        Input::Host(channel::Heard::Event {
            event: Box::new(smith_domain::Event::HostReturned {
                relay,
                reply: run::HostReply::Unanswered(run::Unanswered::Lost),
            }),
        }),
    );
    enter(&mut service, Input::Host(channel::Heard::Acknowledged { turn: 1 }));
    enter(&mut service, Input::Host(channel::Heard::Cancel));
    enter(&mut service, Input::Provider(llm::ToDomain::Cancelled { owner: Token::new(73) }));
    component_up(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.channel_events.is_empty());
    assert!(service.stages.llm_events.is_empty());
    assert!(backlog(&service.stages) > u64::from(service.stages.limits.queue));
    let Some(domain::Event::HostReturned { relay: observed, .. }) = service.stages.domain_events.pop() else {
        panic!("host answer advances")
    };
    assert_eq!(observed, relay);
    let Some(domain::Event::Acknowledge { turn, .. }) = service.stages.domain_events.pop() else {
        panic!("acknowledgement advances")
    };
    assert_eq!(turn, 1);
    let Some(domain::Event::Cancel { .. }) = service.stages.domain_events.pop() else {
        panic!("cancellation advances")
    };
    let Some(domain::Event::Below(smith_domain::Below::Cancelled { owner })) = service.stages.domain_events.pop()
    else {
        panic!("provider terminal advances")
    };
    assert_eq!(owner, Token::new(73));
}

#[test]
fn pending_messages_wait_at_the_watermark() {
    let mut service = at_watermark();
    enter(
        &mut service,
        Input::PendingMessage(PendingMessage {
            finish_requested: false,
            name: Token::new(31),
            label: Box::from(b"host".as_slice()),
            text: Box::from(b"hello".as_slice()),
        }),
    );
    domain_down(&mut service.stages, Some(&mut service.frame));
    assert_eq!(service.stages.pending_messages.len(), 1);
    assert!(service.stages.domain_events.is_empty());
    service.stages.submissions.pop().expect("shell takes one submission");
    io_down(&mut service.stages, Some(&mut service.frame));
    domain_down(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.pending_messages.is_empty());
    let Some(domain::Event::Message { name, .. }) = service.stages.domain_events.pop() else {
        panic!("retained message reaches the domain")
    };
    assert_eq!(name, Token::new(31));
}

#[test]
fn a_one_entry_watermark_keeps_the_host_edge_capped_and_effects_progressing() {
    let mut config = configuration();
    config.limits.queue = 1;
    let service = Service::new(config, 1).expect("one-entry watermark builds");
    assert_eq!(service.stages.channel_below.capacity(), 1, "host edge stays capped");
    // Effects exercises the same constructors and stages without the channel's
    // retained six-cell edge reservation, which a one-cell frame queue cannot meet.
    let mut config = configuration();
    config.limits.queue = 1;
    let mut effects = Effects::new(config, 1).expect("one-entry effects builds");
    effects.request(smith_domain::Lower::ProbeHooks {
        owner: Token::new(17),
        at: run::Place { root: Token::new(19), path: Box::from(b"checks".as_slice()) },
        deadline: Time::from_nanos(50),
    });
    effects.iterate(Time::ZERO, Wall::EPOCH);
    effects.iterate(Time::ZERO, Wall::EPOCH);
    let Some(smith_domain::Below::HooksProbed { owner, hooks: Some(run::Hooks::UNREADABLE) }) = effects.event() else {
        panic!("one-entry effects reaches its typed terminal")
    };
    assert_eq!(owner, Token::new(17));
    assert!(effects.event().is_none());
    effects.close();
    for _ in 0_u32..3 {
        effects.iterate(Time::ZERO, Wall::EPOCH);
    }
    assert!(effects.closed());
}

#[test]
fn a_start_waits_at_the_watermark_before_attaching_its_roots() {
    let mut service = watermark(None);
    enter(
        &mut service,
        Input::Host(channel::Heard::Start {
            start: decoded_start(Box::new([smith_protocol_translate::Mount {
                results: None,
                hooks: None,
                name: Box::from(b"work".as_slice()),
                path: Box::from(b"/work".as_slice()),
                writable: false,
                git: false,
                conflicts: Box::default(),
            }])),
        }),
    );
    iterate(&mut service, Time::ZERO, Wall::EPOCH);
    assert_eq!(service.stages.channel_events.len(), 1);
    assert!(service.root_to_open().is_none());
    service.stages.submissions.pop().expect("shell takes one submission");
    io_down(&mut service.stages, Some(&mut service.frame));
    iterate(&mut service, Time::ZERO, Wall::EPOCH);
    assert!(service.stages.channel_events.is_empty());
    assert_eq!(service.root_to_open(), Some(b"/work".as_slice()));
}

#[test]
fn an_uncapped_drain_stops_at_the_iterations_work_bound() {
    let mut service = at_watermark();
    for _ in 0..=service.stages.limits.queue {
        enter(&mut service, Input::Io(io::Event::Resized));
    }
    lower_events(&mut service.stages, Some(&mut service.frame));
    assert_eq!(service.stages.io_events.len(), 1, "one iteration drains only queue entries");
}

#[test]
fn kernel_submission_credit_holds_both_lower_routes() {
    let mut config = configuration();
    config.limits.queue = 1;
    let mut service = Service::new(config, 1).expect("one kernel-edge cell");
    enter(
        &mut service,
        Input::KernelSubmission(kernel::Submit {
            op: Token::new(1),
            kind: kernel::Op::Close { fd: kernel::Fd::new(90) },
        }),
    );
    enter(
        &mut service,
        Input::IoSubmission(kernel::Submit { op: Token::new(2), kind: kernel::Op::Close { fd: kernel::Fd::new(91) } }),
    );
    enter(
        &mut service,
        Input::FileSubmission(kernel::Submit {
            op: Token::new(3),
            kind: kernel::Op::Close { fd: kernel::Fd::new(92) },
        }),
    );
    io_down(&mut service.stages, Some(&mut service.frame));
    assert_eq!(service.stages.io_submissions.len(), 1);
    assert_eq!(service.stages.file_submissions.len(), 1);
    assert_eq!(service.stages.in_flight, 0, "neither internal route crossed the full edge");
    service.stages.submissions.pop().expect("shell takes its first submission");
    io_down(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.io_submissions.is_empty(), "IO keeps priority at the edge");
    assert_eq!(service.stages.file_submissions.len(), 1);
    service.stages.submissions.pop().expect("shell takes the IO submission");
    io_down(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.file_submissions.is_empty());
    let submit = service.stages.submissions.pop().expect("file submission now crosses the edge");
    assert_eq!(submit.kind, kernel::Op::Close { fd: kernel::Fd::new(92) });
    assert_eq!(backlog(&service.stages), 0);
}

#[test]
fn work_pending_waits_on_the_kernel_for_a_message_at_the_watermark() {
    let mut service = at_watermark();
    enter(&mut service, Input::Host(host_message(31)));
    assert!(!work_pending(&service, Time::ZERO), "the kernel holds the only runnable route");
    assert!(!channel_event_ready(&service.stages));
    service.stages.submissions.pop().expect("kernel takes one submission");
    assert!(work_pending(&service, Time::ZERO), "IO can now leave the backlog");
    io_down(&mut service.stages, Some(&mut service.frame));
    assert!(channel_event_ready(&service.stages), "the message now fits admission");
    component_up(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.channel_events.is_empty());
}

#[test]
fn work_pending_waits_on_the_kernel_for_a_pending_message_at_the_watermark() {
    let mut service = at_watermark();
    enter(
        &mut service,
        Input::PendingMessage(PendingMessage {
            finish_requested: false,
            name: Token::new(31),
            label: Box::from(b"host".as_slice()),
            text: Box::from(b"hello".as_slice()),
        }),
    );
    assert!(!work_pending(&service, Time::ZERO));
    service.stages.submissions.pop().expect("kernel takes one submission");
    assert!(work_pending(&service, Time::ZERO));
    io_down(&mut service.stages, Some(&mut service.frame));
    domain_down(&mut service.stages, Some(&mut service.frame));
    assert!(service.stages.pending_messages.is_empty());
}

mod validity {
    #![expect(
        clippy::disallowed_macros,
        reason = "programming-model.md, section 10.2: deterministic refusal cases use ordinary Rust"
    )]

    use super::*;

    #[test]
    fn component_routes_fit_the_token_namespace() {
        for routes in [1 << 28_u32, (1 << 28_u32) + 1] {
            for framed in [false, true] {
                let mut config = configuration();
                config.limits.routes = routes;
                let refused = if framed { Service::new(config, 1).err() } else { Effects::new(config, 1).err() };
                match refused {
                    None => assert_eq!(routes, 1 << 28_u32, "routes must fit the component tag"),
                    Some(ConfigError::Queue) => assert!(routes > 1 << 28_u32, "the last representable slot fits"),
                    Some(error) => panic!("unexpected route refusal: {error:?}"),
                }
            }
        }
    }

    mod effects {
        use super::*;

        #[test]
        fn invalid_limits_are_refused() {
            let config = configuration();
            let base = config.limits;
            assert!(effects_valid(&base, &config.llm_endpoints));
            let mut cases = vec![
                Limits { file_slots: 0, ..base },
                Limits { file_read: 0, ..base },
                Limits { file_entries: 0, ..base },
                Limits { file_bytes: 0, ..base },
                Limits { file_timeout: Duration::ZERO, ..base },
            ];
            let mut limits = base;
            limits.machine.processes = u32::MAX;
            cases.push(limits);
            let mut limits = base;
            limits.llm.accounts = 0;
            cases.push(limits);
            let mut limits = base;
            limits.events = Some(smith_protocol_events::EventLimits {
                sinks: smith_protocol_events_fixtures::sinks::limits(1),
                capture: smith_protocol_events::sinks::Capture::None,
                ..smith_protocol_events_fixtures::event_limits()
            });
            limits.events.as_mut().unwrap().sinks.output = 0;
            cases.push(limits);
            for limits in cases {
                assert!(!effects_valid(&limits, &config.llm_endpoints));
            }
            // Effects has no root, framed channel or native IO owner.
            let mut limits = base;
            limits.domain.run.conversations = u32::MAX;
            limits.channel.start_bytes = 0;
            limits.io.sockets = 0;
            assert!(effects_valid(&limits, &config.llm_endpoints));
            let mut config = configuration();
            config.limits.file_read = 0;
            match Effects::new(config, 1) {
                Err(ConfigError::Limits) => {}
                other => panic!("expected invalid limits, got {other:?}"),
            }
        }
    }

    #[test]
    fn invalid_limits_are_refused() {
        let config = configuration();
        assert!(valid(&config.limits, &config.llm_endpoints));
        for domain_mismatch in [false, true] {
            let mut config = configuration();
            if domain_mismatch {
                config.limits.domain.run.conversations = config.limits.domain.session.sessions + 1;
            } else {
                config.limits.io.receive += 1;
            }
            assert!(!valid(&config.limits, &config.llm_endpoints));
            match Service::new(config, 1) {
                Err(ConfigError::Limits) => {}
                other => panic!("expected invalid limits, got {other:?}"),
            }
        }
        let mut config = configuration();
        config.limits.channel.start_bytes = 0;
        assert!(!valid(&config.limits, &config.llm_endpoints));
        match Service::new(config, 1) {
            Err(ConfigError::Limits) => {}
            other => panic!("expected invalid limits, got {other:?}"),
        }
    }
}
