//! Service projection, teardown and profile checks with shared startup fixtures.

#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "test modules are ordinary Rust: programming-model.md 10.2"
)]

mod accounts;
mod line;

use alloc::boxed::Box;
use skein_http::{self as http, Header};
use skein_lib::List;
use skein_llm::openai;
use smith_protocol_llm as llm;

#[test]
fn every_settled_check_exit_preserves_its_kind_and_only_zero_passes() {
    use smith_domain::run;
    use smith_events::CheckExit;
    let cases = [
        (run::Exit::Code { code: 0 }, CheckExit::Code { code: 0 }, true),
        (run::Exit::Code { code: 255 }, CheckExit::Code { code: 255 }, false),
        (run::Exit::Signalled { signal: u32::MAX }, CheckExit::Signal { signal: u64::from(u32::MAX) }, false),
        (run::Exit::TimedOut, CheckExit::TimedOut, false),
        (run::Exit::Unstarted, CheckExit::Unstarted, false),
        (run::Exit::Cancelled, CheckExit::Cancelled, false),
    ];
    for (seen, expected, passed) in cases {
        assert_eq!(smith_protocol_events::check_exit(seen), (expected, passed));
    }
}

pub(crate) use smith_agent_profile_fixtures::declarations;

pub(crate) use smith_protocol_events_fixtures::priced_charter;

#[test]
fn standard_profile_admits_the_priced_shell_run_defaults() {
    use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
    use smith_domain::run;
    let mut profile = crate::profile::standard();
    profile.declared.memory = u64::MAX;
    let limits = crate::profile::derive(&profile, &declarations(0)).expect("standard profile").domain;
    let charter = priced_charter();
    let mut domain = run::Domain::new(&limits.run, true, 0);
    let mut out = Queue::uncapped();
    run::step(
        &mut domain,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.run },
        run::Event::Start {
            messages: Box::default(),
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            identity: None,
            activation: 1,
            window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
            charter,
            workspace: None,
            transcript: None,
            resumed: false,
            tell_parts: false,
        },
        &mut out,
    );
    let Some(run::Request::Admitted { .. }) = out.pop() else { panic!("priced defaults are admitted") };
    let Some(run::Request::Open { .. }) = out.pop() else { panic!("priced main opens") };
    assert!(out.is_empty());
    assert!(limits.session.spend >= 25_000_000);
    assert!(limits.session.budget.turns >= 512);
    assert!(limits.session.budget.time >= Duration::from_secs(3600));
}

fn seen_entrance_answer(
    charter: smith_domain::run::Charter,
    limits: &smith_domain::run::Limits,
) -> smith_domain::run::Answer {
    use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
    use smith_domain::run;
    let mut domain = run::Domain::new(limits, true, 0);
    let mut out = Queue::uncapped();
    run::step(
        &mut domain,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        run::Event::Start {
            messages: Box::default(),
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            identity: None,
            activation: 1,
            window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
            charter,
            workspace: None,
            transcript: None,
            resumed: false,
            tell_parts: false,
        },
        &mut out,
    );
    let Some(run::Request::Answer { answer, read, .. }) = out.pop() else { panic!("the start refuses") };
    assert_eq!(read, None);
    assert!(out.is_empty(), "a refused entrance emits no admission, conversation or provider request");
    answer
}

#[test]
fn seen_reserve_refusals_keep_their_part_through_every_capture() {
    use skein_lib::Duration;
    use smith_domain::run;
    let mut profile = crate::profile::standard();
    profile.declared.memory = u64::MAX;
    let limits = crate::profile::derive(&profile, &declarations(0)).expect("standard profile").domain.run;
    let mut turns = priced_charter();
    turns.budget.turns = 1;
    turns.reserve.turns = 2;
    let mut time = priced_charter();
    time.reserve.time = time.budget.time;
    let mut spend = priced_charter();
    spend.reserve.turns = 2;
    spend.budget.spend = run::reserve_spend(spend.reserve, &spend.llm).expect("representable reserve");
    let mut empty = priced_charter();
    empty.budget.spend = 0;
    for (charter, refusal, which) in [
        (turns, run::BudgetRefusal::Reserve(run::Part::Turns), b"budget_reserve_turns".as_slice()),
        (time, run::BudgetRefusal::Reserve(run::Part::Time), b"budget_reserve_time".as_slice()),
        (spend, run::BudgetRefusal::Reserve(run::Part::Spend), b"budget_reserve_spend".as_slice()),
        (empty, run::BudgetRefusal::Empty(run::Part::Spend), b"budget".as_slice()),
    ] {
        let answer = seen_entrance_answer(charter, &limits);
        assert_eq!(answer, run::Answer::Refused(run::Refusal::Invalid(run::Invalid::Budget(refusal))));
        for (capture, wire_capture) in [
            (smith_protocol_events::sinks::Capture::None, smith_events::Capture::None),
            (smith_protocol_events::sinks::Capture::Calls, smith_events::Capture::Calls),
            (smith_protocol_events::sinks::Capture::Everything, smith_events::Capture::Everything),
        ] {
            let projected = smith_protocol_events::answer_record(
                smith_protocol_events::AnswerMeta {
                    now: skein_lib::Time::ZERO,
                    run: 1,
                    wind_down: false,
                    read: None,
                    unread: 0,
                    elapsed: Duration::ZERO,
                },
                &answer,
                capture,
            );
            assert_eq!(projected.status, smith_events::Status::Refused);
            assert_eq!(
                (projected.turns, projected.spent, projected.read, projected.result.as_ref()),
                (0, 0, None, None)
            );
            let failure = projected.failure.as_ref().expect("invalid refusal");
            assert_eq!(failure.class, smith_events::AnswerClass::Invalid);
            assert_eq!(failure.which.as_deref(), Some(which), "preserve the reserve part");
            assert_eq!(failure.reason, None, "content-free classification, not provider prose");
            let record = smith_events::Record { t_ms: 0, event: smith_events::Event::RunCompleted(projected) };
            let receiving = smith_events::Limits { content: 128, ..smith_events_fixtures::SMALL };
            let wire = smith_events::write_with_ceiling(&record, &wire_capture, &receiving, 4096)
                .expect("bounded wire")
                .expect("authoritative refusal");
            assert_eq!(
                smith_events::read_with_ceiling(&wire, &receiving, 4096).expect("codec").expect("known record"),
                record
            );
        }
    }
}

#[test]
fn standard_profile_builds_a_complete_bounded_service() {
    let limits = crate::profile::derive(
        &{
            let mut profile = crate::profile::standard();
            profile.declared.memory = u64::MAX;
            profile
        },
        &declarations(0),
    )
    .expect("standard profile");
    let configuration = crate::Config {
        program: None,
        limits,
        domain: smith_domain::Config { programs: Box::new([]), endpoints: Box::new([]), limits: Box::new([]) },
        channel_endpoints: smith_protocol_translate::Endpoints::new(List::with_capacity(0)),
        llm_endpoints: smith_protocol_llm::Endpoints::new(Box::new([]), crate::profile::ENDPOINTS)
            .expect("empty endpoints"),
        rg: Some(Box::from(b"/usr/bin/rg".as_slice())),
        environment: smith_protocol_machine::Environment::encode(&[], &limits.machine).expect("empty environment fits"),
        stream_mode: skein_channel::StreamMode::Two,
    };
    let service = crate::Service::new(configuration, 1).expect("service");
    assert!(crate::done(&service).is_none());
}

#[test]
fn an_unrepresentable_render_bound_names_its_layer() {
    let mut profile = crate::profile::standard();
    profile.declared.memory = u64::MAX;
    profile.declared.search_bytes = u32::MAX;
    assert_eq!(
        crate::profile::derive(&profile, &declarations(0)).err(),
        Some(crate::profile::Refusal::Derived {
            limit: crate::profile::LimitName::deployment(crate::profile::Layer::Render, "result"),
        })
    );
}

#[test]
fn every_declared_conversation_can_use_the_same_endpoint() {
    for conversations in [1, 2, 3, 5, 8] {
        let mut profile = crate::profile::standard();
        profile.declared.memory = u64::MAX;
        profile.declared.conversations = conversations;
        let configuration = declarations(0);
        let limits = crate::profile::derive(&profile, &configuration).expect("declared conversations derive");
        assert_eq!(limits.llm.connection.calls, conversations);
        assert_eq!(limits.llm.connection.connections, conversations);
        assert_eq!(limits.llm.connection.per_endpoint, conversations);
    }
}

#[test]
fn scalar_event_projection_preserves_subsecond_child_time_and_absent_requests() {
    use skein_lib::{Duration, Token};
    use smith_domain::run;
    use smith_events::{ChildStop, ShareBound, SharePart, Usage};
    for millis in [750, 1999] {
        let kind = run::facts::Kind::Child {
            parent: Token::new(1),
            call: Token::new(2),
            asked: run::Share::UNASKED,
            granted: run::Granted {
                turns: 3,
                time: Duration::from_millis(millis),
                spend: 100,
                turns_set: run::Set::Pool,
                time_set: run::Set::Deadline,
            },
        };
        let fields = smith_protocol_events::child_share(kind).expect("child role");
        assert_eq!(fields.requested, smith_events::Requested { turns: None, seconds: None });
        assert_eq!(fields.share.time_ms, millis);
        assert_eq!(
            fields.clamped.as_slice(),
            &[smith_events::Clamp { part: SharePart::Time, by: ShareBound::Deadline }]
        );
        let usage = Usage {
            input_tokens: None,
            cache_read_tokens: Some(7),
            cache_write_tokens: None,
            output_tokens: Some(8),
            reasoning_tokens: None,
        };
        let terminal = smith_protocol_events::child_completed(
            2,
            ChildStop::Budget,
            run::facts::Used { turns: 1, time: Duration::from_millis(millis), spend: 3 },
            usage.clone(),
        );
        assert_eq!(terminal.time_ms, millis);
        assert_eq!(terminal.usage, usage, "unknown native counts remain unknown");
    }
    assert!(smith_protocol_events::child_share(run::facts::Kind::Main).is_none());
}

#[test]
fn seen_root_budget_facts_encode_without_content_under_every_capture() {
    use smith_domain::{Fact, run};
    use smith_events::{Capture, Event};
    let mut world = smith_agent_world::World::new(smith_agent_world::Settings::calm(34));
    world.run(1_000_000);
    let mut budget_count = 0_u32;
    let limits = smith_events::Limits { items: 8, ..smith_events_fixtures::SMALL };
    for fact in world.facts() {
        let Fact::Run { fact, opening: _ } = fact else { continue };
        let Some(record) = smith_protocol_events::budget_record(fact, skein_lib::Time::ZERO, 1, None) else { continue };
        budget_count += 1;
        for capture in [Capture::None, Capture::Calls, Capture::Everything] {
            let line = smith_events::write(&record, &capture, &limits)
                .expect("valid bounded event fixture")
                .expect("valid bounded event fixture");
            assert_eq!(smith_events::read(&line, &limits).expect("valid bounded event fixture"), Some(record.clone()));
            let Event::Budget(value) = &record.event else { panic!("budget projection") };
            let run::facts::FactKind::Budget { standing, .. } = fact.kind else { panic!("budget fact") };
            assert_eq!(value.time_ms.used, standing.time.as_millis(), "run time retains its admission origin");
        }
    }
    assert!(budget_count > 0, "real root/session completions produce charges");
}

#[test]
fn a_budget_record_names_the_provider_id_of_its_call() {
    use smith_domain::run;
    use smith_events::{Capture, Event};
    let fact = run::facts::Fact {
        at: skein_lib::Time::from_nanos(2_001_000_000),
        kind: run::facts::FactKind::Budget {
            run: skein_lib::Token::new(3),
            call: Some(skein_lib::Token::new(7)),
            standing: run::facts::Standing {
                stage: run::Stage::Ordinary,
                turns: 1,
                turns_limit: 10,
                spend: 50,
                spend_limit: 10_000,
                time: skein_lib::Duration::from_millis(2_001),
                time_limit: skein_lib::Duration::from_secs(600),
                reserve: run::charter::Reserve { turns: 2, time: skein_lib::Duration::from_secs(60) },
                reserve_spend: 2,
            },
        },
    };
    let record = smith_protocol_events::budget_record(
        &fact,
        skein_lib::Time::ZERO,
        1,
        Some(b"provider-child-7".as_slice().into()),
    )
    .expect("budget fact");
    let Event::Budget(value) = &record.event else { panic!("budget projection") };
    assert_eq!(value.call.as_deref(), Some(b"provider-child-7".as_slice()));
    for capture in [Capture::None, Capture::Calls, Capture::Everything] {
        let limits = smith_events::Limits { items: 8, ..smith_events_fixtures::SMALL };
        let line =
            smith_events::write(&record, &capture, &limits).expect("bounded budget record").expect("budget event");
        assert_eq!(smith_events::read(&line, &limits).expect("bounded budget record"), Some(record.clone()));
    }
}

#[test]
fn the_measured_large_contract_is_admitted_at_the_host_edge_and_refused_one_byte_later() {
    use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
    use smith_domain::run;
    let mut profile = crate::profile::standard();
    profile.declared.memory = u64::MAX;
    let receiving = crate::profile::derive(&profile, &declarations(0)).expect("declared model").domain.run;
    let enter = |bound, instructions: &[u8]| {
        let limits = run::Limits { host_part: bound, ..receiving };
        let mut charter = priced_charter();
        charter.instructions = instructions.into();
        charter.outcome.report = Some(run::outcome::TextSpec {
            max: 32,
            fields: (0_u32..20)
                .map(|index| run::outcome::FieldRule {
                    optional: false,
                    name: format!("long_contract_field_{index:02}").into_bytes().into(),
                    max: 32,
                    line: None,
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        });
        let mut domain = run::Domain::new(&limits, true, 0);
        let mut out = Queue::uncapped();
        run::step(
            &mut domain,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            run::Event::Start {
                messages: Box::default(),
                reply_to: ReplyTo::new(Token::new(1)),
                host_run: Token::new(1),
                identity: None,
                activation: 1,
                window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
                charter,
                workspace: None,
                transcript: None,
                resumed: false,
                tell_parts: false,
            },
            &mut out,
        );
        out.pop().expect("one entrance terminal")
    };
    let mut lower = 0;
    let mut upper = receiving.host_part;
    let run::Request::Admitted { .. } = enter(upper, b"base") else { panic!("upper edge admits") };
    while lower < upper {
        let middle = lower + (upper - lower) / 2;
        match enter(middle, b"base") {
            run::Request::Admitted { .. } => upper = middle,
            run::Request::Answer {
                answer: run::Answer::Refused(run::Refusal::Invalid(run::Invalid::HostPart { .. })),
                ..
            } => lower = middle + 1,
            other @ (run::Request::MessageRefused { .. }
            | run::Request::CompletionReady { .. }
            | run::Request::Waiting { .. }
            | run::Request::Turn { .. }
            | run::Request::HostCall { .. }
            | run::Request::WithdrawHost { .. }
            | run::Request::Answer { .. }
            | run::Request::Open { .. }
            | run::Request::Say { .. }
            | run::Request::CancelJobs { .. }
            | run::Request::Yield { .. }
            | run::Request::Close { .. }
            | run::Request::Read { .. }
            | run::Request::ProbeHooks { .. }
            | run::Request::Check { .. }
            | run::Request::Abort { .. }
            | run::Request::Checking { .. }
            | run::Request::ChecksEnded { .. }
            | run::Request::Save { .. }
            | run::Request::Deliver { .. }
            | run::Request::Return { .. }) => panic!("unexpected entrance: {other:?}"),
        }
    }
    assert!(lower > 2000, "the contract carries substantial rendered schemas and text");
    let run::Request::Admitted { .. } = enter(lower, b"base") else { panic!("exact edge admits") };
    let run::Request::Answer {
        answer: run::Answer::Refused(run::Refusal::Invalid(run::Invalid::HostPart { bound })),
        ..
    } = enter(lower, b"basex")
    else {
        panic!("one byte over refuses host part")
    };
    assert_eq!(bound, lower);
}

#[test]
fn an_admitted_opening_fits_the_derived_request_with_escaped_host_text() {
    use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
    use smith_domain::{llm, run};
    let mut profile = crate::profile::standard();
    profile.declared.memory = u64::MAX;
    let limits = crate::profile::derive(&profile, &declarations(0)).expect("real model");
    let mut selected = priced_charter();
    selected.outcome.report = Some(run::outcome::TextSpec { max: 32, fields: Box::default() });
    let mut domain = run::Domain::new(&limits.domain.run, true, 0);
    let mut out = Queue::uncapped();
    selected.instructions = vec![1; 3500].into();
    run::step(
        &mut domain,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.domain.run },
        run::Event::Start {
            messages: Box::default(),
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            identity: None,
            activation: 1,
            window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
            charter: selected,
            workspace: None,
            transcript: None,
            resumed: false,
            tell_parts: false,
        },
        &mut out,
    );
    let Some(run::Request::Admitted { .. }) = out.pop() else { panic!("opening admitted") };
    let Some(run::Request::Open { opening, .. }) = out.pop() else { panic!("admitted opening") };
    let prompt = llm::Prompt {
        effort: None,
        speed: None,
        purpose: llm::Purpose::Ordinary { guard: None },
        choice: llm::ToolChoice::Auto,
        namespace: smith_domain::tools::Namespace::One,
        affinity: llm::Affinity { key: [0; 16], thread: 0 },
        asker: llm::Asker::Main,
        endpoint: llm::Endpoint(opening.llm.endpoint.0),
        model: opening.llm.model,
        system: opening.system,
        tools: smith_domain::tools::Grants { inspect: false, modify: false, shell: false },
        served: Box::new([llm::Served::Wait, llm::Served::Finish]),
        messages: Box::new([llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::Text { text: opening.prompt, replay: None }]),
        }]),
        max_tokens: opening.llm.output,
    };
    let application = smith_protocol_llm::schemas_for_contract(
        &prompt,
        &limits.llm.translation.stated,
        &run::outcome::OutcomeSpec {
            change: None,
            verdicts: Box::default(),
            failure: None,
            report: Some(run::outcome::TextSpec { max: 32, fields: Box::default() }),
        },
        None,
        limits.llm.translation.client.request,
    )
    .expect("schemas");
    let mut translated =
        smith_protocol_llm_fixtures::prompt(prompt, &application, &limits.llm.translation).expect("translated opening");
    translated.output_ceiling(skein_llm::Provider::OpenAi, 4096).expect("configured model output");
    let prepared = skein_llm::client::Client::prepare(
        skein_llm::Call {
            owner: Token::new(1),
            prompt: translated,
            endpoint: skein_llm::Endpoint::openai(),
            credential: Some(skein_llm::Credential::bearer(b"fake".as_slice().into())),
        },
        &limits.llm.translation.client,
    );
    assert!(prepared.is_ok(), "admitted host bytes must fit the derived request: {:?}", prepared.err());
}

fn standard_limits() -> Result<crate::Limits, crate::profile::Refusal> {
    let mut profile = crate::profile::standard();
    profile.declared.memory = u64::MAX;
    crate::profile::derive(&profile, &declarations(0))
}

#[test]
fn standard_profile_accepts_full_workspace_read_results() {
    let limits = standard_limits().expect("standard limits");
    let read_bytes = limits.domain.session.tools.read_bytes;
    let outcome = smith_domain::tools::Outcome::Read {
        content: vec![0xff; usize::try_from(read_bytes).expect("read bytes fit usize")].into_boxed_slice(),
        first: 1,
        lines: 1,
        total: 1,
        next: smith_domain::tools::Next::End,
        cut: smith_domain::tools::Cut::Whole,
        window: smith_domain::tools::BytesClamp::Within,
    };
    let (rendered, error) =
        llm::render_outcome(&outcome, &smith_domain::tools::Namespace::One, limits.llm.translation.rendered_result)
            .expect("full read fits after escaping and adding line metadata");
    assert!(!error);
    assert!(rendered.len() > 16_384, "escaped bytes and metadata exceed the old string bound");
}

#[test]
fn standard_profile_accepts_conversation_history_with_workspace_results() {
    let limits = standard_limits().expect("standard limits").llm.translation.client.native();
    let mut input = Vec::new();
    for index in 0_u32..12 {
        let call_id = format!("read_{index}").into_bytes().into_boxed_slice();
        input.push(openai::Input::FunctionCall {
            call_id: call_id.clone(),
            item_id: None,
            name: b"read".as_slice().into(),
            arguments: br#"{"path":"README.md"}"#.as_slice().into(),
        });
        input.push(openai::Input::FunctionOutput { call_id, output: vec![b'x'; 1024].into_boxed_slice() });
    }
    let request = openai::Request {
        model: b"provider-model".as_slice().into(),
        instructions: b"Read the workspace and report.".as_slice().into(),
        tools: Box::new([]),
        input: input.into_boxed_slice(),
        effort: None,
        reasoning_summary: true,
        prompt_cache_key: None,
        service_tier: None,
        choice: skein_llm::ToolChoice::Auto,
    };
    let encoded = openai::encode_request(&request, &limits).expect("workspace results fit the request");
    assert!(encoded.len() > 8192, "workspace history exceeds the old request bound");
}

#[test]
fn standard_profile_accepts_provider_heads_with_many_metadata_fields() {
    use skein_lib::stream::{Down, Up};
    use skein_lib::{Env, Queue, Time, Wall};

    let limits = standard_limits().expect("standard limits").llm.translation.client.http;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut client = http::client::Client::new(&limits);
    let mut above = Queue::with_capacity(4);
    let mut below = Queue::with_capacity(4);
    http::client::down(
        &mut client,
        &env,
        http::client::Request::Call(http::client::Call {
            method: http::Method::Get,
            target: b"/".as_slice().into(),
            headers: Box::new([Header { name: b"Host".as_slice().into(), value: b"provider.test".as_slice().into() }]),
            body: http::client::Body::None,
            close: false,
        }),
        &mut above,
        &mut below,
    );
    let Some(Down::Demand { .. }) = below.pop() else { panic!("the client demands response bytes") };
    http::client::up(&mut client, &env, Up::Room, &mut above, &mut below);
    let Some(Down::Send(_)) = below.pop() else { panic!("the client sends its request") };

    let mut lines = vec![b"HTTP/1.1 200 OK\r\n".to_vec()];
    for index in 0_u32..40 {
        lines.push(format!("X-Provider-Metadata-{index}: value\r\n").into_bytes());
    }
    lines.push(b"Content-Type: text/event-stream\r\n".to_vec());
    lines.push(b"Content-Length: 0\r\n".to_vec());
    lines.push(b"\r\n".to_vec());
    for line in lines {
        let Some(Down::Demand { .. }) = below.pop() else { panic!("each head line answers a read demand") };
        http::client::up(&mut client, &env, Up::Bytes(line.into()), &mut above, &mut below);
    }
    let Some(http::client::Event::Response(response)) = above.pop() else {
        panic!("the standard profile accepts the provider's response head");
    };
    assert_eq!(response.status, 200);
    assert_eq!(response.headers.len(), 42);
}

#[test]
fn standard_profile_accepts_provider_events_that_echo_tool_schemas() {
    use skein_lib::stream::{Down, Up};
    use skein_lib::{Env, Queue, Time, Wall};

    let limits = standard_limits().expect("standard limits").llm.translation.client;
    let tools: Vec<_> = (0_u32..32)
        .map(|index| {
            serde_json::json!({
                "type": "function",
                "name": format!("tool_{index}"),
                "description": "x".repeat(300),
                "parameters": { "type": "object", "properties": {} }
            })
        })
        .collect();
    let payload = serde_json::to_vec(&serde_json::json!({
        "type": "response.created",
        "response": { "id": "response", "status": "in_progress", "tools": tools }
    }))
    .expect("provider event JSON");
    assert!(payload.len() > 8192, "echoed schemas exceed the old event and document bounds");
    let mut data = b"data: ".to_vec();
    data.extend_from_slice(&payload);
    data.push(b'\n');

    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.sse };
    let mut reader = http::sse::Reader::new(&limits.sse);
    let mut above = Queue::uncapped();
    let mut below = Queue::uncapped();
    let mut received = Vec::new();
    let mut dispatched = false;
    http::sse::down(&mut reader, &env, http::sse::Request::Next, &mut above, &mut below);
    for line in [b"event: response.created\n".as_slice(), data.as_slice(), b"\n"] {
        for chunk in line.chunks(usize::try_from(limits.sse.chunk).expect("chunk fits usize")) {
            let Some(Down::Demand { .. }) = below.pop() else { panic!("each chunk answers a read demand") };
            http::sse::up(&mut reader, &env, Up::Bytes(chunk.into()), &mut above, &mut below);
            while let Some(event) = above.pop() {
                match event {
                    http::sse::Event::Opened | http::sse::Event::Data(Up::Bytes(_)) => {
                        if let http::sse::Event::Data(Up::Bytes(bytes)) = event {
                            received.extend_from_slice(&bytes);
                        }
                        http::sse::down(
                            &mut reader,
                            &env,
                            http::sse::Request::Data(Down::Demand { read: skein_lib::stream::Read::Fill(1), room: 0 }),
                            &mut above,
                            &mut below,
                        );
                    }
                    http::sse::Event::Data(Up::End) => {}
                    http::sse::Event::Dispatched(dispatch) => {
                        assert_eq!(dispatch.name.as_ref(), b"response.created");
                        dispatched = true;
                    }
                    other @ (http::sse::Event::Data(Up::Room | Up::Failed(_))
                    | http::sse::Event::Ended
                    | http::sse::Event::Failed(_)
                    | http::sse::Event::Closed) => panic!("the standard profile accepts the provider event: {other:?}"),
                }
            }
        }
    }
    assert!(dispatched);
    assert_eq!(received, payload);
    let json = openai::Json::from_bytes(&received, &limits.native().document()).expect("provider event document");
    assert_eq!(openai::decode_event(&json, &limits.native()), Ok(openai::Event::Created { echo: None }));
}

fn stream_limits() -> smith_events::Limits {
    // Reuse the sink fixture's record bounds; codecs need no IO destinations.
    smith_protocol_events_fixtures::sinks::limits(0).records
}

fn assert_stream_record(seen: &smith_events::Record, literal: &[u8]) {
    let limits = stream_limits();
    let expected = smith_events::read(literal, &limits).unwrap().unwrap();
    assert_eq!(*seen, expected);
}

fn window_declarations() -> crate::profile::Configuration {
    use crate::profile::{Configuration, Endpoint, Limits as DeclaredLimits, OversizedReasoning};
    use skein_lib::Duration;
    Configuration {
        role_bound: None,
        environment_bytes: 0,
        endpoints: Box::new([Endpoint {
            number: 7,
            provider: skein_llm::Provider::OpenAi,
            option_bytes: 0,
            connect: Duration::from_secs(2),
            handshake: Duration::from_secs(3),
            limits: DeclaredLimits {
                window: 65_536,
                output: 512,
                reasoning_item: 2048,
                oversized_reasoning: OversizedReasoning::Fail,
                head: Duration::from_secs(5),
                idle: Duration::from_secs(11),
            },
        }]),
    }
}

#[test]
fn a_small_window_lowers_the_guide_bound_and_admits_the_run() {
    use crate::profile::standard;
    use skein_lib::Token;
    use smith_domain::run;
    let mut selected = standard();
    selected.declared.calls_per_response = 1;
    selected.declared.tool_payload = 8192;
    selected.declared.read_window = 8192;
    let mut configuration = window_declarations();
    configuration.endpoints[0].limits.output = 8192;
    let limits = crate::profile::derive(&selected, &configuration).expect("small-window profile").domain.run;
    assert!(u64::from(limits.guide_bytes) <= limits.host_part);
    assert!(limits.guide_bytes < selected.declared.guide);
    let settings =
        smith_agent_world::Settings { job: smith_agent_world::Job::Reporting, ..smith_agent_world::Settings::calm(0) };
    let mut charter = smith_agent_world::scripted_charter(&settings);
    charter.llm.output = 8192;
    charter.models = Box::default();
    let workspace = run::Workspace {
        directories: Box::new([run::Directory {
            results: None,
            hooks: None,
            name: b"work".as_slice().into(),
            host: b"/workspace".as_slice().into(),
            root: Token::new(1),
            writable: true,
            git: false,
            conflicts: Box::default(),
        }]),
    };
    let mut out = start_with_workspace(charter, workspace, &limits);
    let Some(run::Request::Admitted { .. }) = out.pop() else { panic!("charter admitted") };
    let Some(run::Request::Read { max, .. }) = out.pop() else { panic!("guide read") };
    assert!(max <= limits.guide_bytes);
}

fn start_with_workspace(
    charter: smith_domain::run::Charter,
    workspace: smith_domain::run::Workspace,
    limits: &smith_domain::run::Limits,
) -> skein_lib::Queue<smith_domain::run::Request> {
    use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
    use smith_domain::run;
    let mut domain = run::Domain::new(limits, true, 0);
    let mut out = Queue::uncapped();
    run::step(
        &mut domain,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        run::Event::Start {
            messages: Box::default(),
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            identity: None,
            activation: 1,
            window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
            charter,
            workspace: Some(workspace),
            transcript: None,
            resumed: false,
            tell_parts: false,
        },
        &mut out,
    );
    out
}
