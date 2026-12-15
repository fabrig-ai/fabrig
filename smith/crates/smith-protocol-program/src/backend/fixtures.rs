//! Named backend snapshots and lower events for program step tests (programming-model.md 10.2).
#![expect(clippy::disallowed_methods, reason = "ordinary Rust step fixtures, programming-model.md 10.2")]
use super::*;
use skein_lib::Wall;

pub(super) const COMPLETION: Token = Token::new(80);

fn limits() -> protocol::ComponentLimits {
    let client = skein_llm_kit::limits();
    let adapter = protocol::Limits {
        tool_bytes: 4096,
        history_bytes: 4096,
        rendered_result: 4096,
        ..smith_protocol_llm_fixtures::small(
            client,
            protocol::Stated {
                host_part: 4096,
                path_bytes: 128,
                read_window: 128,
                tool_payload: 128,
                file_bytes: 128,
                call_input_bytes: 4096,
                list_entries: 2,
                search_hits: 2,
                search_bytes: 128,
                shell_timeout: Duration::from_secs(1),
                tool_deadline: Duration::from_secs(1),
                job_poll: Duration::from_secs(1),
                job_wait: Duration::from_secs(1),
                jobs: 1,
                shell_output: 128,
                output_ceiling: 128,
            },
        )
    };
    protocol::ComponentLimits {
        connection: skein_llm_connection::Limits {
            memory: 1 << 30,
            endpoints: 1,
            connections: 2,
            calls: 2,
            per_endpoint: 2,
            idle_keep: Duration::from_secs(1),
            io: io::Limits {
                sockets: 3,
                names: 0,
                refusals: 1,
                intake: 4096,
                receive: 4096,
                output: 4096,
                sends: 2,
                accepts: 1,
                backlog: 2,
                close_timeout: Duration::from_secs(1),
                retry: Duration::from_millis(10),
            },
            tls: skein_tls::client::Limits { read: 4096, send: 4096, records: skein_tls::client::MAX_RECORD },
        },
        receiving: protocol::Receiving {
            max_completion_bytes: 16384,
            max_completion_blocks: 8,
            decoded_call_bytes: 4096,
            max_failure_bytes: 256,
        },
        ..smith_protocol_llm_fixtures::component(adapter, Duration::from_secs(1)).expect("fixture component bounds")
    }
}
pub(super) fn backend() -> Backend {
    backend_with_line_bytes(4096)
}

pub(super) fn backend_with_line_bytes(line_bytes: u32) -> Backend {
    let limits = limits();
    Backend::new(
        Token::new(10),
        Settings {
            keep_program_prompt: false,
            program: Programs { claude: b"/claude".as_slice().into(), directory: b"/programs".as_slice().into() },
            directory: None,
            run_files: RunFiles::Programs,
            workspace: None,
            path_bytes: 4096,
            relay: b"/agent".as_slice().into(),
            environment: Box::default(),
            mcp: mcp::Limits { calls: 4, unauthenticated: Time::from_nanos(1000), ..mcp::fixture::SMALL },
            translation: limits.translation,
            receiving: limits.receiving,
            stream_tokens: Settings::stream_tokens(line_bytes),
            prompt_bytes: 4096,
            contract_bytes: 4096,
            line_bytes,
            input_bytes: 32768,
            max_turns: 8,
            grace: Duration::from_secs(1),
            startup: Duration::from_secs(30),
            parent: None,
        },
        &Secret::new(Box::new([7; 32])),
    )
}
pub(crate) fn checking(
    up: &mut Queue<ToDomain>,
    below: &mut Queue<Below>,
) -> (Backend, Env<protocol::ComponentLimits>) {
    let mut backend = backend();
    backend.settings.parent = Some(42);
    backend.settings.program.claude = b"/x/claude".as_slice().into();
    backend.directory(Root { file: Token::new(40), descriptor: kernel::Fd::new(41) });
    backend
        .grant(Grant {
            name: GrantName { account: 0, generation: 1 },
            source: b"source".as_slice().into(),
            lapses: env(30).now,
        })
        .expect("program source");
    let env = env(0);
    let request = request(&backend);
    backend.from_domain(&env, request, up, below);
    (backend, env)
}

pub(super) fn env(seconds: u64) -> Env<protocol::ComponentLimits> {
    Env {
        now: Time::from_nanos(seconds.checked_mul(1_000_000_000).expect("simulated clock")),
        wall: Wall::EPOCH,
        limits: limits(),
    }
}

pub(super) fn request(backend: &Backend) -> FromDomain {
    FromDomain::Complete {
        owner: COMPLETION,
        grant: Some(GrantName { account: 0, generation: 1 }),
        prompt: prompt_with(Box::default()),
        deadlines: smith_domain::session::Deadlines {
            head: Duration::from_secs(1),
            idle: Duration::from_secs(1),
            whole: Time::from_nanos(30_000_000_000),
        },
        bounds: backend.settings.receiving,
        outcome: smith_domain::run::outcome::OutcomeSpec {
            change: None,
            verdicts: Box::default(),
            report: None,
            failure: None,
        },
        deliver: None,
        observation: None,
        deltas: smith_protocol_llm::Deltas { text: false, input: false },
    }
}

pub(super) fn pop_io(below: &mut Queue<Below>) -> Option<io::Request> {
    match below.pop() {
        Some(Below::Io(request)) => Some(request),
        Some(Below::File { .. }) => panic!("expected I/O effect"),
        None => None,
    }
}

pub(super) fn tool_inventory(backend: &Backend) -> serde_json::Value {
    let mut below = Queue::with_capacity(1);
    let server = mcp::Server::new(Token::new(100), 0, &[7; 32], backend.tools(), backend.settings.mcp, &mut below)
        .expect("MCP inventory");
    serde_json::from_slice(server.tool_list()).expect("MCP list JSON")
}

pub(super) fn connect_server(backend: &mut Backend) {
    let first = Token::new(100);
    let owner = Token::new(101);
    let mut io = Queue::with_capacity(64);
    let mut server = mcp::Server::new(
        first,
        0,
        &[7; 32],
        Box::new([mcp::Tool {
            name: b"foo".as_slice().into(),
            description: b"Tool".as_slice().into(),
            input_schema: br#"{"type":"object"}"#.as_slice().into(),
        }]),
        backend.settings.mcp,
        &mut io,
    )
    .expect("server");
    server.from_io(
        env(0).now,
        io::Event::Listening {
            owner: first,
            listener: Token::new(200),
            addr: io::Addr::Ip(core::net::SocketAddr::from(([127, 0, 0, 1], 47100))),
        },
        &mut backend.server_up,
        &mut io,
    );
    let Some(mcp::Up::Listening { .. }) = backend.server_up.pop() else { panic!("listening") };
    server.from_io(
        env(0).now,
        io::Event::Accepted {
            owner: first,
            socket: Token::new(201),
            peer: io::Addr::Ip(core::net::SocketAddr::from(([127, 0, 0, 1], 50000))),
        },
        &mut backend.server_up,
        &mut io,
    );
    let secret = mcp::secret_text(&[7; 32]);
    server.from_io(
        env(0).now,
        io::Event::Stream { owner, up: skein_lib::stream::Up::Bytes(skein_lib::bytes::concat(&[&secret, b"\n"])) },
        &mut backend.server_up,
        &mut io,
    );
    let right = io
        .iter()
        .find_map(|request| {
            match match request {
                Below::Io(request) => request,
                Below::File { .. } => panic!("MCP emits I/O"),
            } {
                io::Request::Output { down: skein_lib::stream::OutputDown::Room { right, .. }, .. } => Some(*right),
                io::Request::Listen { .. }
                | io::Request::Connect { .. }
                | io::Request::Bind { .. }
                | io::Request::Reject { .. }
                | io::Request::Stream { .. }
                | io::Request::Output { .. }
                | io::Request::Spawn { .. }
                | io::Request::SpawnAlone { .. }
                | io::Request::SpawnMeasured { .. }
                | io::Request::Signal { .. }
                | io::Request::Usage { .. }
                | io::Request::Window { .. }
                | io::Request::Close { .. }
                | io::Request::CloseAfterFlush { .. }
                | io::Request::Abort { .. } => None,
            }
        })
        .expect("ack room");
    server.from_io(
        env(0).now,
        io::Event::Output {
            owner,
            up: skein_lib::stream::OutputUp::Settled { right, outcome: skein_lib::stream::OutputOutcome::Granted },
        },
        &mut backend.server_up,
        &mut io,
    );
    assert_eq!(backend.server_up.pop(), Some(mcp::Up::Connected));
    io.clear();
    server.from_io(
        env(0).now,
        io::Event::Stream {
            owner,
            up: skein_lib::stream::Up::Bytes(Box::from(
                br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}
"#
                .as_slice(),
            )),
        },
        &mut backend.server_up,
        &mut io,
    );
    backend.startup.install_server(server, &mut backend.server_up, &mut io);
    assert_eq!(server_reply(backend, &mut io)["result"]["protocolVersion"], "2025-11-25");
}

pub(super) fn server_reply(backend: &mut Backend, below: &mut Queue<Below>) -> serde_json::Value {
    for _ in 0_u8..16 {
        for _ in 0..below.len() {
            let Some(effect) = below.pop() else { break };
            let request = match effect {
                Below::Io(request) => request,
                Below::File { .. } => continue,
            };
            match request {
                io::Request::Output { stream, down: skein_lib::stream::OutputDown::Room { right, .. } }
                    if stream == Token::new(201) =>
                {
                    backend.startup.server_mut().expect("server").from_io(
                        env(0).now,
                        io::Event::Output {
                            owner: Token::new(101),
                            up: skein_lib::stream::OutputUp::Settled {
                                right,
                                outcome: skein_lib::stream::OutputOutcome::Granted,
                            },
                        },
                        &mut backend.server_up,
                        below,
                    );
                }
                io::Request::Output { stream, down: skein_lib::stream::OutputDown::Send { bytes, .. } }
                    if stream == Token::new(201) =>
                {
                    return serde_json::from_slice(&bytes).expect("MCP reply");
                }
                io::Request::Listen { .. }
                | io::Request::Connect { .. }
                | io::Request::Bind { .. }
                | io::Request::Reject { .. }
                | io::Request::Stream { .. }
                | io::Request::Output { .. }
                | io::Request::Spawn { .. }
                | io::Request::SpawnAlone { .. }
                | io::Request::SpawnMeasured { .. }
                | io::Request::Signal { .. }
                | io::Request::Usage { .. }
                | io::Request::Window { .. }
                | io::Request::Close { .. }
                | io::Request::CloseAfterFlush { .. }
                | io::Request::Abort { .. } => {}
            }
        }
    }
    panic!("MCP response pending");
}

/// A completion with its child and all three program pipes open.
pub(super) fn active() -> Backend {
    running(backend())
}

/// Keep caller-selected limits and attach the standard running completion.
pub(super) fn running(mut backend: Backend) -> Backend {
    initialized(&mut backend);
    attach_process(Some(Token::new(30)), &mut backend);
    attach_pipes(Pipes::from_spawn(&[Token::new(31), Token::new(32), Token::new(33)]), &mut backend);
    claim_completion(COMPLETION, &mut backend);
    retain_request(request(&backend), &mut backend);
    backend
}

/// A running completion whose output is supplied as parsed records.
pub(super) fn records() -> Backend {
    records_with(backend())
}

pub(super) fn records_with(backend: Backend) -> Backend {
    let mut backend = running(backend);
    attach_pipes(Pipes { input: Some(Token::new(31)), ..Pipes::CLOSED }, &mut backend);
    backend
}

/// A running completion with the deterministic window identity installed.
pub(super) fn window() -> Backend {
    let mut backend = active();
    let Complete { prompt, .. } = backend.current.request().expect("completion");
    let session::Opening::New { id } = session::opening(prompt, None, None) else {
        panic!("new window");
    };
    new_window(id, &mut backend);
    backend
}

/// A window whose program pipes have settled before the relay terminal.
pub(super) fn drained_window() -> Backend {
    let mut backend = window();
    attach_process(Some(backend.token(Owner::Program)), &mut backend);
    attach_pipes(Pipes::CLOSED, &mut backend);
    backend
}

/// A backend and the queues supplied at its step boundary.
pub(super) struct Harness {
    pub backend: Backend,
    pub up: Queue<ToDomain>,
    pub below: Queue<Below>,
}

impl Harness {
    pub fn new(backend: Backend) -> Self {
        Self { backend, up: Queue::with_capacity(32), below: Queue::with_capacity(64) }
    }
}

/// An ordinary main prompt with the scenario's message history.
pub(super) fn prompt_with(messages: Box<[llm::Message]>) -> llm::Prompt {
    llm::Prompt {
        purpose: llm::Purpose::Ordinary { guard: None },
        asker: llm::Asker::Main,
        endpoint: llm::Endpoint(0),
        affinity: llm::Affinity { key: [0; 16], thread: 0 },
        model: b"fake".as_slice().into(),
        effort: None,
        speed: None,
        system: Box::default(),
        tools: smith_domain::tools::Grants { inspect: false, modify: false, shell: false },
        namespace: smith_domain::tools::Namespace::NoWorkspace,
        served: Box::default(),
        choice: llm::ToolChoice::Auto,
        messages,
        max_tokens: 128,
    }
}

/// A lazy startup whose program spawn has not answered yet.
pub(super) fn spawning() -> Backend {
    let mut backend = backend();
    preparing(&mut backend);
    backend.process.spawn();
    backend
}

/// A spawned program waiting for its init record.
pub(super) fn starting() -> Backend {
    let mut backend = active();
    preparing(&mut backend);
    backend.startup.launch(env(30).now, &mut backend.server_up, &mut Queue::uncapped());
    attach_process(Some(backend.token(Owner::Program)), &mut backend);
    backend
}

/// One child with no remaining output streams.
pub(super) fn running_child() -> Backend {
    let mut backend = backend();
    initialized(&mut backend);
    attach_process(Some(Token::new(30)), &mut backend);
    backend
}

/// A program input line waiting for output room.
pub(super) fn input(bytes: Box<[u8]>, below: &mut Queue<Below>) -> Backend {
    let mut backend = backend();
    initialized(&mut backend);
    attach_pipes(Pipes { input: Some(Token::new(31)), ..backend.process.pipes() }, &mut backend);
    backend.outgoing = Some(bytes);
    backend.send_input(below);
    backend
}

/// A completion configured for prompt and delta observations.
pub(super) fn observed(observe: bool) -> Backend {
    let mut backend = backend();
    initialized(&mut backend);
    attach_process(Some(Token::new(30)), &mut backend);
    attach_pipes(Pipes::from_spawn(&[Token::new(31), Token::new(32), Token::new(33)]), &mut backend);
    let mut request = request(&backend);
    let FromDomain::Complete { prompt, observation, deltas, .. } = &mut request else { panic!("complete") };
    *observation = if observe { Some(protocol::Observation { first: true, messages: 0 }) } else { None };
    deltas.text = observe;
    prompt.system = b"system".as_slice().into();
    prompt.tools.inspect = true;
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::Text { text: b"start text".as_slice().into(), replay: None }]),
    }]);
    begin_prompt(&request, &mut backend);
    retain_request(request, &mut backend);
    claim_completion(COMPLETION, &mut backend);
    backend
}

/// A persisted window and the launch configuration for resuming it.
pub(super) fn resume_request(backend: &Backend) -> FromDomain {
    let mut request = request(backend);
    let FromDomain::Complete { prompt, .. } = &mut request else { panic!("complete") };
    prompt.messages = Box::new([
        llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::Text { text: b"task".as_slice().into(), replay: None }]),
        },
        llm::Message {
            role: llm::Role::Assistant,
            content: Box::new([llm::Block::ToolCall {
                id: b"wait-id".as_slice().into(),
                name: b"wait".as_slice().into(),
                input: b"{}".as_slice().into(),
                replay: None,
            }]),
        },
        llm::Message {
            role: llm::Role::User,
            content: Box::new([
                llm::Block::ToolResult {
                    id: b"wait-id".as_slice().into(),
                    result: llm::Returned::Text { text: b"wait result".as_slice().into(), error: false, replay: None },
                },
                llm::Block::Text { text: b"new instruction".as_slice().into(), replay: None },
            ]),
        },
    ]);
    request
}

pub(super) fn resumable() -> Backend {
    let mut backend = backend();
    backend.settings.directory = Some(Root { file: Token::new(40), descriptor: kernel::Fd::new(41) });
    backend.grant = Some(Grant {
        name: GrantName { account: 0, generation: 1 },
        source: b"source".as_slice().into(),
        lapses: env(30).now,
    });
    let request = resume_request(&backend);
    let FromDomain::Complete { prompt, .. } = &request else { panic!("complete") };
    let session::Opening::Resume { id } = session::opening(prompt, None, None) else { panic!("resume") };
    resume_window(id, &mut backend);
    retain_request(request, &mut backend);
    backend
}

/// Attach the scenario's child while retaining its pipe and exit snapshot.
pub(super) fn attach_process(child: Option<Token>, backend: &mut Backend) {
    backend.process = process::Process::attached(child, backend.process.pipes(), backend.process.exit());
}

/// Supply the scenario's remaining pipe resources.
pub(super) fn attach_pipes(pipes: Pipes, backend: &mut Backend) {
    backend.process = process::Process::attached(backend.process.child(), pipes, backend.process.exit());
}

/// A recorded exit whose drain grace has already settled in the scenario.
pub(super) fn exited_process(exit: Option<u32>, backend: &mut Backend) {
    backend.process = process::Process::attached(backend.process.child(), backend.process.pipes(), exit);
}

/// Admit the scenario's callback through the current-completion lifecycle.
pub(super) fn claim_completion(owner: Token, backend: &mut Backend) {
    backend.current.claim(owner, &mut Queue::uncapped());
}

/// Retain the scenario's admitted Complete context.
pub(super) fn retain_request(request: FromDomain, backend: &mut Backend) {
    backend.current.retain(Complete::from_request(request), &mut Queue::uncapped());
}

/// An answered callback retains its program context without owing another terminal.
pub(super) fn answered_completion(backend: &mut Backend) {
    if backend.current.owner().is_some() {
        backend.current.settle(current::Terminal::Cancelled, &mut Queue::uncapped());
    }
}

pub(super) fn clear_completion(backend: &mut Backend) {
    backend.current.clear(&mut Queue::uncapped());
}

pub(super) fn begin_prompt(request: &FromDomain, backend: &mut Backend) {
    let FromDomain::Complete { observation, .. } = request else { panic!("completion fixture") };
    backend.begin_prompt(observation.is_some());
}

/// Prepare an invocation while retaining the scenario's MCP/window resources.
pub(super) fn preparing(backend: &mut Backend) {
    backend.startup.preparing_fixture(&mut backend.server_up, &mut Queue::uncapped());
}

/// Observe init for the scenario's invocation.
pub(super) fn initialized(backend: &mut Backend) {
    preparing(backend);
    backend.startup.initialized(&mut backend.server_up, &mut Queue::uncapped());
}

pub(super) fn new_window(id: [u8; 16], backend: &mut Backend) {
    if backend.startup.phase() == State::Idle {
        preparing(backend);
    }
    backend.startup.window(startup::Window::New(id), &mut backend.server_up, &mut Queue::uncapped());
}

pub(super) fn fresh_window(backend: &mut Backend) {
    if backend.startup.phase() == State::Idle {
        preparing(backend);
    }
    let window = match backend.startup.running_session() {
        Some(id) => startup::Window::New(id),
        None => startup::Window::Unidentified,
    };
    backend.startup.window(window, &mut backend.server_up, &mut Queue::uncapped());
}

pub(super) fn resume_window(id: [u8; 16], backend: &mut Backend) {
    if backend.startup.phase() == State::Idle {
        preparing(backend);
    }
    backend.startup.window(startup::Window::Resume(id), &mut backend.server_up, &mut Queue::uncapped());
}

/// Settle the standard child, its pipes and the connected fixture's MCP slots.
pub(super) fn settle_connected_invocation(backend: &mut Backend, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    let owner = backend.token(Owner::Program);
    backend.from_io(&env(0), BelowEvent::Io(io::Event::Exited { owner, exit: kernel::Exit::Code(0) }), up, below);
    for owner in [owner, Token::new(31), Token::new(32), Token::new(33), Token::new(100), Token::new(101)] {
        backend.from_io(&env(0), BelowEvent::Io(io::Event::Closed { owner }), up, below);
    }
}
