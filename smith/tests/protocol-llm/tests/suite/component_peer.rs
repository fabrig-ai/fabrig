//! Smith's LLM component routes io and TLS to skein's fake byte peer in both dialects.
//! Contract: protocol/llm.md, sections 6 and 10.

use core::net::Ipv4Addr;
use std::collections::VecDeque;

use skein_fake_llm_domain::{self as fake, api};
use skein_fake_llm_protocol::{documents, provider};
use skein_io::kernel::Addr;
use skein_io::{Event as IoEvent, Request as IoRequest};
use skein_lib::stream::{Down, Read, Up};
use skein_lib::{Duration, Env, Intake, Queue, Rng, Time, Token};
use skein_llm::{Credential, Provider};
use skein_tls_kit::{drive::Wire, pki, server::Server};
use smith_domain::{GrantName, llm, run, tools};
use smith_protocol_llm_world::codec::{
    Component, ComponentLimits, ConfiguredEndpoint, Endpoints, FromDomain, ToDomain,
};

fn limits() -> ComponentLimits {
    let mut fixture_limits = smith_protocol_llm_world::fixture::component();
    fixture_limits.connection.calls = 1;
    fixture_limits.connection.connections = 1;
    fixture_limits.connection.per_endpoint = 1;
    fixture_limits.connection.io.sockets = 1;
    fixture_limits.connection.io.backlog = 1;
    fixture_limits
}

// Three later owner entrances wait through each seeded sink hold.
const LATER_ENTRANCES: u32 = 3;
const ORDER_SEED: u64 = 0x504f_0102;
const TRACE_SINK: Token = Token::new(400);
// The Sinks unit fixture's record limits cover its fixed event vocabulary.
const SINK_RECORDS: smith_events::Limits = smith_events::Limits { items: 19, ..smith_events_fixtures::SMALL };
// Four authoritative/teardown slots and a two-record fact handoff (Sinks::LINE_SLOTS).
const SINK_LINES: u32 = 6;
// The Sinks unit fixture's destination write deadline; virtual time stays at zero.
const SINK_WRITE_DEADLINE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Held,
    Prompt,
    Content,
    Transport,
    Drained,
    Entrance,
    Recorded,
    Dispatched,
    Terminal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressure {
    None,
    Complete,
}

enum Entrance {
    Io(IoEvent),
    Yield,
    Fire,
}

struct Story {
    request: Vec<u8>,
    order: Vec<Order>,
    holds: u32,
    connects: u32,
}

struct Recorder {
    sink: smith_protocol_events::sinks::Sinks,
    pending: VecDeque<Entrance>,
    order: Vec<Order>,
    captured: Vec<smith_protocol_llm::Measure>,
    trace: Vec<u8>,
    rng: Rng,
    pressure: Pressure,
    hold: Option<u32>,
    holds: u32,
}

impl Recorder {
    fn new(pressure: Pressure, seed: u64) -> Self {
        use smith_protocol_events::sinks::{Capture, Delivery, Destination, SinkLimits, Sinks};
        let records = SINK_RECORDS;
        let mut bounds = SinkLimits {
            output: 0,
            records,
            answer_bytes: records.content,
            metadata_string: records.string,
            metadata_items: records.items,
            scalar_content: records.content,
            observation_line: 0,
            ..smith_protocol_events_fixtures::sinks::small()
        };
        bounds.output =
            bounds.line_ceiling(Capture::None).expect("marker line").checked_mul(SINK_LINES).expect("sink output");
        let mut sink = Sinks::new(&bounds, Capture::None, bounds.output, SINK_WRITE_DEADLINE);
        sink.add(Destination::Trace, TRACE_SINK, Delivery::Complete).expect("one complete sink");
        Self {
            sink,
            pending: VecDeque::new(),
            order: Vec::new(),
            captured: Vec::new(),
            trace: Vec::new(),
            rng: Rng::new(seed),
            pressure,
            hold: None,
            holds: 0,
        }
    }

    fn release_sink(&mut self) {
        let mut output = Queue::uncapped();
        loop {
            self.sink.down(Time::ZERO, &mut output);
            match output.pop() {
                Some(IoRequest::Stream { down: Down::Demand { .. }, .. }) => {
                    self.sink.up(Time::ZERO, IoEvent::Stream { owner: TRACE_SINK, up: Up::Room });
                }
                Some(IoRequest::Stream { down: Down::Send(bytes), .. }) => self.trace.extend_from_slice(&bytes),
                None => break,
                Some(other) => panic!("unexpected sink operation: {other:?}"),
            }
        }
        assert!(self.sink.takes());
        assert!(self.sink.pop_given_up().is_none(), "complete delivery never abandons the sink");
    }

    // The owner retains its upper terminals and entrances until its observation sink has credit.
    fn drain(
        &mut self,
        component: &mut Component,
        env: &Env<ComponentLimits>,
        up: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) -> bool {
        if self.pressure == Pressure::Complete && !component.measures_drained() {
            let remaining = match self.hold {
                None => {
                    while self.sink.takes() {
                        self.sink.record(&smith_events::Record {
                            t_ms: 0,
                            event: smith_events::Event::MessageUnread(smith_events::MessageUnread { run: 1, name: 0 }),
                        });
                    }
                    self.order.push(Order::Held);
                    self.holds += 1;
                    for _ in 0..LATER_ENTRANCES {
                        self.pending.push_back(Entrance::Yield);
                    }
                    LATER_ENTRANCES
                        + u32::try_from(self.rng.next_u64() % u64::from(LATER_ENTRANCES)).expect("seeded hold")
                }
                Some(remaining) => remaining,
            };
            if remaining > 0 {
                assert!(!self.sink.takes(), "the complete sink stays full across offered entrances");
                self.hold = Some(remaining - 1);
                return false;
            }
            self.release_sink();
            self.hold = None;
        }
        while let Some(measure) = component.pop_measure() {
            let prompt = match &measure {
                smith_protocol_llm::Measure::Prompt { owner, .. } => {
                    self.order.push(Order::Prompt);
                    Some(*owner)
                }
                smith_protocol_llm::Measure::Terminal { .. } => {
                    self.order.push(Order::Transport);
                    None
                }
                smith_protocol_llm::Measure::Completion { .. }
                | smith_protocol_llm::Measure::Call { .. }
                | smith_protocol_llm::Measure::Arguments { .. }
                | smith_protocol_llm::Measure::Delta { .. }
                | smith_protocol_llm::Measure::Retried { .. }
                | smith_protocol_llm::Measure::SummaryUnsupported { .. } => {
                    self.order.push(Order::Content);
                    None
                }
            };
            self.captured.push(measure);
            if let Some(owner) = prompt {
                self.order.push(Order::Recorded);
                component.prompt_recorded(env, owner, up, io);
                self.order.push(Order::Dispatched);
            }
        }
        assert!(component.measures_drained());
        self.order.push(Order::Drained);
        true
    }
}

fn run(dialect: Provider, calls: bool, observed: bool, owner_close: bool) {
    run_story(dialect, calls, observed, owner_close, Pressure::None, ORDER_SEED);
}

#[expect(clippy::too_many_lines, reason = "the protocol story drives the component, io and fake peer")]
fn run_story(
    dialect: Provider,
    calls: bool,
    observed: bool,
    owner_close: bool,
    pressure: Pressure,
    seed: u64,
) -> Story {
    let mut call = skein_llm_kit::public_call(7);
    match dialect {
        Provider::OpenAi => {}
        Provider::Anthropic => {
            call.endpoint = skein_llm::Endpoint::anthropic();
            call.credential = Some(Credential::key(b"fake-token".as_slice().into()));
            call.prompt.affinity = None;
        }
    }
    call.prompt.output_ceiling(dialect, 4096).expect("provider output ceiling");
    call.prompt.instructions = b"connection-world".as_slice().into();
    let credential = call.credential.as_ref().expect("fixture credential");
    let peer_credential = match credential.scheme {
        skein_llm::Scheme::Bearer => Credential::bearer(credential.value.clone()),
        skein_llm::Scheme::Key => Credential::key(credential.value.clone()),
    };
    let peer_limits = skein_llm_kit::fake::limits(&skein_llm_kit::limits());
    let provider_kind = match dialect {
        Provider::OpenAi => documents::Provider::OpenAi,
        Provider::Anthropic => documents::Provider::Anthropic,
    };
    let mut service = provider::Service::new(
        provider::Config {
            list: None,
            list_status: None,
            echo: skein_llm::openai::Echo::NONE,
            usage_fields: documents::UsageFields::ALL,
            provider: provider_kind,
            path: call.endpoint.target.clone(),
            headers: Box::new([]),
            without_credential: false,
        },
        &peer_limits,
    )
    .expect("fake service");
    let mut peer = provider::Server::new(Token::new(2), &peer_limits).expect("fake server");
    let fake_limits = skein_llm_kit::fake::config();
    let lines = if calls {
        Box::new([api::Line::Call {
            name: b"read".as_slice().into(),
            arguments: br#"{"path":"README.md"}"#.as_slice().into(),
        }])
    } else {
        Box::new([api::Line::Text { text: b"scripted answer".as_slice().into() }])
    };
    let scripts = Box::new([api::Script {
        pace: None,
        cue: b"connection-world".as_slice().into(),
        turns: Box::new([api::Turn {
            lines,
            finish: if calls { api::Finish::ToolCalls } else { api::Finish::Stop },
            tokens: 2,
        }]),
    }]);
    let mut domain = fake::Domain::try_scripted(&fake_limits, 3, scripts).expect("scripted domain");
    let endpoints = Endpoints::new(
        Box::new([ConfiguredEndpoint {
            connect: skein_lib::Duration::from_secs(1),
            handshake: skein_lib::Duration::from_secs(1),
            name: llm::Endpoint(1),
            destination: skein_llm_connection::Endpoint {
                limits: limits().translation.client,
                credential: skein_llm::client::CredentialLimits { value: limits().grant_value_bytes },
                address: Addr::from((Ipv4Addr::LOCALHOST, 443)),
                transport: skein_llm_connection::Transport::Tls {
                    server_name: skein_tls::Name::new("skein.test").expect("test name"),
                    trust: pki::client(&[]),
                },
                llm: call.endpoint,
            },
            oversized_reasoning: smith_protocol_llm::OversizedReasoning::Fail,
        }]),
        1,
    )
    .expect("one endpoint");
    let mut component = Component::new(&limits(), endpoints).expect("component");
    component
        .grant(
            GrantName { account: 0, generation: 1 },
            call.credential.expect("fixture credential"),
            Time::from_nanos(10_000_000_000),
        )
        .expect("grant");
    let env = Env { now: Time::ZERO, wall: pki::VALID, limits: limits() };
    let peer_env = Env { now: Time::ZERO, wall: pki::VALID, limits: peer_limits };
    let fake_env = Env { now: Time::ZERO, wall: pki::VALID, limits: fake_limits };
    let mut up = Queue::uncapped();
    let mut io = Queue::uncapped();
    let mut peer_up = Queue::uncapped();
    let mut peer_down = Queue::uncapped();
    let mut replies = Queue::uncapped();
    let mut to_peer = Intake::with_capacity(32768);
    let mut peer_demand: Option<(Read, u32)> = None;
    let mut grant: Option<u32> = None;
    let mut wire = Wire::new(Server::new(pki::Server::plain().config()));
    let mut received = 0_usize;
    let mut owner = None;
    let mut closing = false;
    let mut close_terminals = 0;
    let mut completed = 0_u32;
    let mut recorder = Recorder::new(pressure, seed);
    let mut connects = 0;
    provider::start(
        &mut peer,
        &mut service,
        core::slice::from_ref(&peer_credential),
        &peer_env,
        &mut peer_up,
        &mut peer_down,
    );
    component.from_domain(
        &env,
        FromDomain::Complete {
            owner: Token::new(7),
            grant: Some(GrantName { account: 0, generation: 1 }),
            prompt: llm::Prompt {
                effort: None,
                speed: None,
                purpose: llm::Purpose::Ordinary { guard: None },
                choice: smith_domain::llm::ToolChoice::Auto,
                namespace: smith_domain::tools::Namespace::One,
                affinity: smith_domain::llm::Affinity { key: [0; 16], thread: 0 },
                asker: llm::Asker::Main,
                endpoint: llm::Endpoint(1),
                model: call.prompt.model,
                system: b"connection-world".as_slice().into(),
                tools: tools::Grants { inspect: calls, modify: false, shell: false },
                served: Box::new([]),
                messages: Box::new([llm::Message {
                    role: llm::Role::User,
                    content: Box::new([llm::Block::Text { text: b"hi".as_slice().into(), replay: None }]),
                }]),
                max_tokens: 4096,
            },
            deadlines: smith_domain::session::Deadlines {
                head: Duration::from_secs(2),
                idle: Duration::from_secs(3),
                whole: Time::from_nanos(10_000_000_000),
            },
            bounds: limits().receiving,
            outcome: run::outcome::OutcomeSpec { change: None, verdicts: Box::new([]), report: None, failure: None },
            deliver: None,
            deltas: smith_protocol_llm::Deltas { text: observed, input: false },
            observation: observed.then_some(smith_protocol_llm::Observation { first: true, messages: 0 }),
        },
        &mut up,
        &mut io,
    );
    if observed {
        assert!(io.is_empty(), "the observed prompt is recorded before the request reaches the connection");
        assert!(up.is_empty(), "a provider terminal cannot precede its recorded prompt");
        assert!(!component.measures_drained(), "the held handoff owes its observed prompt observation");
    }
    for _ in 0_u32..40_000 {
        if !recorder.drain(&mut component, &env, &mut up, &mut io) {
            continue;
        }
        // One entrance per owner pass; newly produced measures wait for the next drain.
        if let Some(entrance) = recorder.pending.pop_front() {
            recorder.order.push(Order::Entrance);
            match entrance {
                Entrance::Io(event) => component.from_below(&env, event, &mut up, &mut io),
                Entrance::Yield => {
                    component.from_domain(&env, FromDomain::Yield { owner: Token::new(7) }, &mut up, &mut io);
                }
                Entrance::Fire => component.fire(&env, &mut up, &mut io),
            }
        }
        if component.measures_drained()
            && let Some(event) = up.pop()
        {
            match event {
                ToDomain::Usage { .. }
                | ToDomain::BuiltinResult { .. }
                | ToDomain::ProgramBackgroundEnded { .. }
                | ToDomain::ReadVersion { .. } => {
                    panic!("a direct backend emits no program result")
                }
                ToDomain::Text { owner, bytes } => {
                    assert_eq!(owner, Token::new(7));
                    assert!(bytes > 0);
                }
                ToDomain::Completed { owner, completion } => {
                    assert_eq!(owner, Token::new(7));
                    assert!(!completion.content.is_empty());
                    if calls {
                        assert!(completion.content.iter().any(|block| matches!(
                            block,
                            llm::Said::ToolCall { name, call: llm::Decoded::Owned { call: tools::Call::Read { .. } }, .. }
                                if name.as_ref() == b"read"
                        )));
                    } else {
                        assert!(completion.content.iter().any(|block| matches!(
                            block,
                            llm::Said::Text { text, .. } if text.as_ref() == b"scripted answer"
                        )));
                    }
                    recorder.order.push(Order::Terminal);
                    completed += 1;
                }
                ToDomain::Failed { .. } | ToDomain::Cancelled { .. } => {
                    panic!("unexpected component event: {event:?}");
                }
            }
        }
        // This entrance's finite IO batch only queues later owner entrances.
        while let Some(request) = io.pop() {
            match request {
                IoRequest::Connect { owner: token, .. } => {
                    assert!(owner.replace(token).is_none());
                    connects += 1;
                    recorder
                        .pending
                        .push_back(Entrance::Io(IoEvent::Connecting { owner: token, socket: Token::new(100) }));
                    recorder.pending.push_back(Entrance::Io(IoEvent::Connected { owner: token }));
                }
                IoRequest::Stream { stream, down } => {
                    assert_eq!(stream, Token::new(100));
                    wire.take(down);
                }
                IoRequest::Close { entity } | IoRequest::CloseAfterFlush { entity } | IoRequest::Abort { entity } => {
                    assert_eq!(entity, Token::new(100));
                    assert!(!component.closed(), "the socket still owes its close terminal");
                    close_terminals += 1;
                    recorder
                        .pending
                        .push_back(Entrance::Io(IoEvent::Closed { owner: owner.expect("connected owner") }));
                }
                other @ (IoRequest::Listen { .. }
                | IoRequest::Bind { .. }
                | IoRequest::Reject { .. }
                | IoRequest::Output { .. }
                | IoRequest::Spawn { .. }
                | IoRequest::SpawnAlone { .. }
                | IoRequest::SpawnMeasured { .. }
                | IoRequest::Signal { .. }
                | IoRequest::Window { .. }
                | IoRequest::Usage { .. }) => panic!("unexpected io request: {other:?}"),
            }
        }
        if wire.server.received.len() > received {
            to_peer.append(&wire.server.received[received..]).expect("bounded request intake");
            received = wire.server.received.len();
        }
        if let Some(answer) = wire.answer() {
            recorder
                .pending
                .push_back(Entrance::Io(IoEvent::Stream { owner: owner.expect("connected owner"), up: answer }));
        }
        if let Some(event) = peer_up.pop() {
            match event {
                provider::Event::Domain(input) => fake::step(&mut domain, &fake_env, input, &mut replies),
                provider::Event::Head { .. }
                | provider::Event::List { .. }
                | provider::Event::Close
                | provider::Event::Closed => {}
            }
        }
        if let Some(reply) = replies.pop() {
            provider::down(
                &mut peer,
                &mut service,
                core::slice::from_ref(&peer_credential),
                &peer_env,
                reply,
                &mut peer_up,
                &mut peer_down,
            );
            domain.reclaim();
            service.reclaim();
        }
        if let Some(down) = peer_down.pop() {
            match down {
                Down::Demand { read: Read::Nothing, room: 0 } => peer_demand = None,
                Down::Demand { read, room } => {
                    assert!(peer_demand.is_none(), "one demand at a time");
                    peer_demand = Some((read, room));
                }
                Down::Send(bytes) => {
                    assert!(bytes.len() <= usize::try_from(grant.take().expect("room grant")).expect("room fits"));
                    wire.server.write(&bytes);
                    wire.pull();
                }
                Down::Finish => wire.server.close_notify(),
            }
        }
        if let Some((read, room)) = peer_demand {
            let answer = match to_peer.meet(read) {
                Some(bytes) => Some(Up::Bytes(bytes)),
                None if room > 0 => {
                    grant = Some(room);
                    Some(Up::Room)
                }
                None => None,
            };
            if let Some(answer) = answer {
                peer_demand = None;
                provider::up(
                    &mut peer,
                    &mut service,
                    core::slice::from_ref(&peer_credential),
                    &peer_env,
                    answer,
                    &mut peer_up,
                    &mut peer_down,
                );
            }
        }
        if peer.has_work() {
            provider::resume(
                &mut peer,
                &mut service,
                core::slice::from_ref(&peer_credential),
                &peer_env,
                &mut peer_up,
                &mut peer_down,
            );
        }
        if domain.is_due(fake_env.now) {
            fake::fire(&mut domain, &fake_env, &mut replies);
        }
        if component.has_work() && recorder.pending.is_empty() {
            recorder.pending.push_back(Entrance::Fire);
        }
        if owner_close
            && completed == 1
            && !closing
            && recorder.pending.is_empty()
            && io.is_empty()
            && component.measures_drained()
        {
            closing = true;
            assert!(!component.closed());
            component.close(&env, &mut up, &mut io);
        }
        if (!owner_close || component.closed())
            && completed == 1
            && !component.has_work()
            && recorder.pending.is_empty()
            && component.measures_drained()
            && io.is_empty()
            && up.is_empty()
            && !peer.has_work()
        {
            break;
        }
    }
    assert_eq!(service.count(), 1, "the independent fake decoded the call");
    assert_eq!(completed, 1);
    if owner_close {
        assert!(component.closed());
        assert_eq!(close_terminals, 1, "every socket settles once");
        assert!(up.is_empty(), "close creates no additional call terminal");
    }
    let mut terminal_count = 0;
    let mut content = Vec::new();
    for measure in recorder.captured {
        match measure {
            smith_protocol_llm::Measure::Terminal { owner, measures } => {
                assert_eq!(owner, Token::new(7));
                assert!(measures.request_bytes.expect("the native client encoded its request") > 0);
                assert!(measures.first_byte.is_some(), "the TLS peer supplied plaintext bytes");
                assert!(measures.largest_gap.is_some(), "the peer supplied multiple SSE events");
                terminal_count += 1;
            }
            smith_protocol_llm::Measure::Retried { .. } | smith_protocol_llm::Measure::SummaryUnsupported { .. } => {
                unreachable!("the successful scripted provider neither retries nor refuses a summary")
            }
            other @ (smith_protocol_llm::Measure::Prompt { .. }
            | smith_protocol_llm::Measure::Completion { .. }
            | smith_protocol_llm::Measure::Call { .. }
            | smith_protocol_llm::Measure::Arguments { .. }
            | smith_protocol_llm::Measure::Delta { .. }) => content.push(other),
        }
    }
    assert_eq!(terminal_count, 1, "transport observations do not depend on content capture");
    if observed {
        let mut prompt_count = 0;
        let mut completion_count = 0;
        let mut deltas = Vec::new();
        for measure in content {
            match measure {
                smith_protocol_llm::Measure::Prompt { at: _, owner, prompt } => {
                    assert_eq!(owner, Token::new(7));
                    assert_eq!(prompt.system.as_deref(), Some(b"connection-world".as_slice()));
                    assert_eq!(prompt.messages.len(), 1);
                    assert_eq!(
                        prompt.messages.get(0).expect("first observed message").blocks.as_slice(),
                        &[smith_events::Block::Text { text: b"hi".to_vec().into() }]
                    );
                    assert_eq!(
                        prompt
                            .tools
                            .expect("first prompt carries its tool names")
                            .iter()
                            .any(|name| name.as_ref() == b"read"),
                        calls
                    );
                    prompt_count += 1;
                }
                smith_protocol_llm::Measure::Delta { at: _, owner, block, text } => {
                    assert_eq!(owner, Token::new(7));
                    assert_eq!(block, 0);
                    deltas.extend_from_slice(&text);
                }
                smith_protocol_llm::Measure::Completion { at: _, owner, completion } => {
                    assert_eq!(owner, Token::new(7));
                    if calls {
                        assert!(completion.blocks.iter().any(|block| matches!(block, smith_events::Block::Call { tool, input, .. } if tool.as_ref() == b"read" && input.as_ref() == br#"{"path":"README.md"}"#)));
                    } else {
                        match dialect {
                            Provider::OpenAi => assert!(
                                deltas.is_empty(),
                                "the shared synthetic OpenAI renderer emits Added/Done, without text deltas"
                            ),
                            Provider::Anthropic => assert_eq!(deltas, b"scripted answer"),
                        }
                        assert_eq!(
                            completion.blocks.as_slice(),
                            &[smith_events::Block::Text { text: b"scripted answer".to_vec().into() }]
                        );
                    }
                    completion_count += 1;
                }
                smith_protocol_llm::Measure::Call { .. }
                | smith_protocol_llm::Measure::Arguments { .. }
                | smith_protocol_llm::Measure::Terminal { .. }
                | smith_protocol_llm::Measure::Retried { .. }
                | smith_protocol_llm::Measure::SummaryUnsupported { .. } => {
                    unreachable!("separated above")
                }
            }
        }
        assert_eq!((prompt_count, completion_count), (1, 1));
    } else {
        assert!(content.is_empty(), "disabled capture retains no content");
    }
    Story { request: wire.server.received, order: recorder.order, holds: recorder.holds, connects }
}

#[test]
fn openai_fake_peer_over_tls() {
    run(Provider::OpenAi, false, false, false);
}

#[test]
fn anthropic_fake_peer_over_tls() {
    run(Provider::Anthropic, false, false, false);
}

#[test]
fn openai_tool_input_is_typed_through_the_owned_connection() {
    run(Provider::OpenAi, true, false, false);
}

#[test]
fn anthropic_tool_input_is_typed_through_the_owned_connection() {
    run(Provider::Anthropic, true, false, false);
}

#[test]
fn captured_native_openai_text_and_calls_keep_observed_prompt_and_deltas() {
    run(Provider::OpenAi, false, true, false);
    run(Provider::OpenAi, true, true, false);
}

#[test]
fn captured_native_anthropic_text_and_calls_keep_observed_prompt_and_deltas() {
    run(Provider::Anthropic, false, true, false);
    run(Provider::Anthropic, true, true, false);
}

#[test]
fn an_owner_close_reports_closed_once_every_socket_settled() {
    run(Provider::OpenAi, false, false, true);
    run(Provider::Anthropic, false, false, true);
}

/// Order: `measures_drained` (phase C).
#[test]
fn measures_drain_before_terminals_and_later_entrances_under_pressure() {
    for dialect in [Provider::OpenAi, Provider::Anthropic] {
        let story = run_story(dialect, false, true, false, Pressure::Complete, ORDER_SEED);
        let mut held = false;
        let mut content = false;
        let mut transport = false;
        for event in story.order {
            match event {
                Order::Held => held = true,
                Order::Drained => held = false,
                Order::Content => content = true,
                Order::Transport => transport = true,
                Order::Entrance => assert!(!held, "seed {ORDER_SEED}: observations precede re-entry"),
                Order::Terminal => {
                    assert!(
                        !held && content && transport,
                        "seed {ORDER_SEED}: content and transport precede the terminal"
                    );
                }
                Order::Prompt | Order::Recorded | Order::Dispatched => {}
            }
        }
        assert!(story.holds > 0, "seed {ORDER_SEED}: {dialect:?} reaches the full-sink observation gate");
        println!("seed {ORDER_SEED:#x}, {dialect:?}: {} sink holds", story.holds);
    }
}

/// Order: `prompt_recorded(owner)` (phase C).
#[test]
fn prompt_recording_releases_one_original_request_before_later_entrances() {
    for dialect in [Provider::OpenAi, Provider::Anthropic] {
        let original = run_story(dialect, false, true, false, Pressure::None, ORDER_SEED);
        let delayed = run_story(dialect, false, true, false, Pressure::Complete, ORDER_SEED);
        assert_eq!(
            delayed.request, original.request,
            "seed {ORDER_SEED}: the exact original native request survives withholding"
        );
        assert_eq!(delayed.connects, 1, "one original dispatch");
        let prefix = &delayed.order
            [..delayed.order.iter().position(|event| *event == Order::Entrance).expect("offered entrance runs")];
        assert_eq!(prefix, &[Order::Held, Order::Prompt, Order::Recorded, Order::Dispatched, Order::Drained]);
        assert_eq!(delayed.order.iter().filter(|event| **event == Order::Dispatched).count(), 1);
    }
}

#[test]
fn a_summary_uses_spare_request_room_without_shortening_the_brief() {
    use crate::summary::{self, OWNER, SOCKET};
    use smith_domain::llm;
    use smith_protocol_llm::{Measure, ToDomain};
    use smith_protocol_llm_world::pool_peer::Peer;

    const BRIEF: &str = "A whole fitted brief, including its final sentence.";
    const OPTION: &[u8] = br#","summary":"auto""#;
    let prompt = || llm::Prompt {
        system: BRIEF.as_bytes().into(),
        purpose: llm::Purpose::Ordinary { guard: Some(llm::Guard { from: 1, last_prompt: 42, line: 42 }) },
        ..summary::prompt()
    };
    let mut reference = Peer::configured(1, 1);
    reference.start_with_grant(OWNER, prompt(), summary::deadlines(summary::WHOLE), summary::OBSERVE, summary::GRANT);
    let full = summary::request(&mut reference);
    reference.complete(SOCKET);
    let at = skein_lib::bytes::find(&full.body, OPTION).expect("ample room requests a summary");
    let ordinary = [&full.body[..at], &full.body[at + OPTION.len()..]].concat();
    let exact = u32::try_from(full.body.len()).expect("bounded fixture");
    let ordinary_exact = u32::try_from(ordinary.len()).expect("bounded fixture");
    for (bytes, wants_summary) in [(ordinary_exact, false), (exact - 1, false), (exact, true)] {
        let mut peer = Peer::responding_with_request_bytes(bytes);
        peer.start_with_grant(OWNER, prompt(), summary::deadlines(summary::WHOLE), summary::OBSERVE, summary::GRANT);
        assert!(peer.terminals.is_empty(), "the ordinary request fits: {:?}", peer.terminals);
        let sent = summary::request(&mut peer);
        assert_eq!(sent.body, if wants_summary { &full.body } else { &ordinary }.as_slice());
        let body: serde_json::Value = serde_json::from_slice(&sent.body).expect("request JSON");
        assert_eq!(body["instructions"], BRIEF);
        assert_eq!(body["reasoning"]["effort"], "low");
        assert_eq!(sent.summary() == "auto", wants_summary);
        peer.complete(SOCKET);
        assert!(peer.sent.is_empty(), "a local omission does not retry the call");
        assert!(
            matches!(peer.terminals.as_slice(), [ToDomain::Completed { owner, .. }] if *owner == Token::new(OWNER))
        );
        assert!(!peer.measures.iter().any(|measure| matches!(measure, Measure::SummaryUnsupported { .. })));
    }
}

#[test]
fn a_summary_refusal_replays_only_without_the_option() {
    use crate::summary::{self, OWNER, PRIVATE_DETAIL, SOCKET, SUMMARY};
    use smith_protocol_llm::{Measure, ToDomain};
    use smith_protocol_llm_world::pool_peer::Peer;

    let mut peer = Peer::configured(1, 1);
    summary::start(&mut peer, OWNER);
    let first = summary::request(&mut peer);
    // Evict the starting generation: both real submissions must use its value.
    for (generation, value) in [(2, b"newer".as_slice()), (3, b"newest".as_slice())] {
        peer.grant(GrantName { account: 0, generation }, Credential::bearer(value.into()));
    }
    peer.bytes(SOCKET, &summary::refusal(SUMMARY, PRIVATE_DETAIL, true));
    let second = summary::request(&mut peer);
    peer.complete(SOCKET);
    peer.advance(summary::WHOLE);

    assert_eq!(first.summary(), "auto");
    assert!(second.summary().is_null());
    assert!(skein_lib::bytes::find(&first.body, br#""effort":"low""#).is_some());
    let option = br#","summary":"auto""#;
    let start = skein_lib::bytes::find(&first.body, option).expect("first attempt requests the option");
    assert_eq!(second.body, [&first.body[..start], &first.body[start + option.len()..]].concat());
    assert!(first.head.lines().next().is_some_and(|line| line == "POST /v1/responses HTTP/1.1"));
    assert!(first.head.to_ascii_lowercase().contains("authorization: bearer fake\r\n"));
    let without_length = |head: &str| {
        head.lines()
            .filter(|line| !line.to_ascii_lowercase().starts_with("content-length:"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(without_length(&first.head), without_length(&second.head), "endpoint, affinity and grant stay the same");
    assert!(matches!(peer.terminals.as_slice(), [ToDomain::Completed { owner, .. }] if *owner == Token::new(OWNER)));
    assert!(matches!(peer.measures.as_slice(), [
        Measure::Prompt { .. }, Measure::SummaryUnsupported { .. }, Measure::Terminal { measures, .. }, Measure::Completion { .. },
    ] if measures.request_bytes == Some(skein_lib::len_u64(second.head.len() + second.body.len()))));
}

#[test]
fn concurrent_summary_refusals_emit_one_credential_free_notice() {
    use crate::summary::{self, OWNER, PRIVATE_DETAIL, SOCKET, SUMMARY};
    use smith_protocol_llm::{Measure, ToDomain};
    use smith_protocol_llm_world::pool_peer::Peer;

    let mut peer = Peer::configured(2, 2);
    let secret = "synthetic-test-bearer-not-for-the-trace";
    // The test only: use a distinct value to detect any credential in the trace.
    let grant = GrantName { account: 0, generation: 2 };
    peer.grant(grant, Credential::bearer(secret.as_bytes().into()));
    for owner in [OWNER, OWNER + 1] {
        peer.start_with_grant(owner, summary::prompt(), summary::deadlines(summary::WHOLE), None, grant);
    }
    for socket in [SOCKET, SOCKET + 1] {
        peer.bytes(socket, &summary::refusal(SUMMARY, PRIVATE_DETAIL, false));
    }
    for socket in [SOCKET, SOCKET + 1] {
        peer.complete(socket);
    }
    let mut recorder = Recorder::new(Pressure::None, ORDER_SEED);
    for measure in peer.measures {
        if matches!(&measure, Measure::SummaryUnsupported { .. }) {
            recorder.sink.measure(Time::ZERO, measure);
        }
    }
    recorder.release_sink();
    let trace = std::str::from_utf8(&recorder.trace).expect("operator log is UTF-8");
    assert_eq!(trace.lines().count(), 1);
    assert!(trace.contains("\"kind\":\"summary_unsupported\""));
    assert!(!trace.contains(PRIVATE_DETAIL));
    assert!(!trace.contains(secret));
    assert!(!trace.contains("unsupported_parameter"));
    assert!(
        matches!(peer.terminals.as_slice(), [ToDomain::Completed { owner: first, .. }, ToDomain::Completed { owner: second, .. }]
        if *first == Token::new(OWNER) && *second == Token::new(OWNER + 1))
    );
}
