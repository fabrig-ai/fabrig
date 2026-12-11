//! Hosted program starts beside the shipped agent and relay (smith/docs/design/protocol/programs.md, 3, smith/docs/design/protocol/programs-claude-code.md, 1).
//! The shared channel parent speaks only wire records; fixture files belong to
//! the simulated machine, never a person's home or configuration directory.

use skein_fake_machine::{How, Item, Machine as Files, Opened};
use skein_io::kernel::{self, Exit, Spawn};
use skein_lib::{Duration, Queue, Reader, Secret, Time};
use skein_shell::{Delegate, Host};
use skein_world::{HostedProgram, Inherited, Referee};
use smith_channel::Record;
use smith_fake_claude::{Fake, Story};

use crate::world::{Parent, ParentOptions, Setup};

pub mod faults;
mod room;
mod waiting;
pub use room::child_charter as room_child_charter;

mod carry;
pub use carry::{children_chat, from_frames, resume_children, start_with_window};
pub(crate) use waiting::message;
pub use waiting::{HostMessage, When};

/// One startup scenario encoded in the hosted agent's arguments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Case {
    /// Start the signed-in fake with the approved program binding.
    #[default]
    Ordinary,
    /// Let a scripted conversation reach its domain terminal.
    Turns,
    /// Finish with competing host login variables in the configured and inherited environment.
    Credentials,
    /// Hold wait until the host brings a message.
    Waiting,
    /// Leave wait held until the idle policy parks the run.
    ParkWaiting,
    /// Run workspace built-ins with a writable cwd and a read-only library.
    Tools,
    /// Host tool calls at a declared `tool_payload`, for the large-argument table.
    Payload { tool_payload: u32 },
    /// Record a program conversation with full content capture.
    Events,
    /// Survey children together, on programs or a direct model.
    SurveyBurst { direct: bool },
    /// Full-content child bursts at this run's declared conversation room.
    Burst { conversations: u32 },
    /// Keep an Open conversation across replies and scripted host messages.
    Open,
    /// The main endpoint does not select the configured program.
    Unbound,
    /// The programs directory could not be opened by the shell.
    MissingRoot,
    /// The fake exits before emitting its init.
    EarlyExit,
    /// The relay exits before connecting the program to smith's server.
    MissingServer,
    /// Record a program start with the host's prior turns and full content capture.
    Transcript,
}

impl Case {
    fn workspace(self) -> bool {
        matches!(
            self,
            Self::Tools
                | Self::Events
                | Self::SurveyBurst { .. }
                | Self::Burst { .. }
                | Self::Transcript
                | Self::Payload { .. }
        )
    }

    fn captures(self) -> bool {
        matches!(self, Self::Events | Self::SurveyBurst { .. } | Self::Burst { .. } | Self::Transcript)
    }

    fn completes(self) -> bool {
        matches!(
            self,
            Self::Turns
                | Self::Credentials
                | Self::Tools
                | Self::Payload { .. }
                | Self::Waiting
                | Self::ParkWaiting
                | Self::Events
                | Self::SurveyBurst { .. }
                | Self::Burst { .. }
                | Self::Transcript
                | Self::Open
        )
    }
}

#[derive(Default)]
struct RunOptions<'a> {
    login: Option<&'a [u8]>,
    refresh: Option<&'a smith_channel::GrantValue>,
    history: Option<&'a [Box<[u8]>]>,
    releases: Option<&'a [HostMessage]>,
    change_after_snapshot: bool,
    cancel_with_child: bool,
    offered_model: Option<smith_charter::Llm>,
    files: Option<Files>,
    activation: u64,
    dumps: Option<&'a crate::world::DumpSettings>,
    seed: Option<u64>,
}

enum Proc {
    Parent(Box<Parent>),
    Agent(Box<skein_world::PipeHost<smith_agent_shell::Agent>>),
    Fake(Box<Fake>),
    Peer(Box<skein_fake_peers::llm::Peer>),
    Relay { process: Box<smith_agent_shell::relay::Process>, environment: Vec<String> },
}

impl Delegate for Proc {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Parent(host) => host.as_ref(),
            Self::Agent(host) => host.as_ref(),
            Self::Fake(host) => host.as_ref(),
            Self::Peer(peer) => peer.as_ref(),
            Self::Relay { process, .. } => process.as_ref(),
        }
    }

    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Parent(host) => host.as_mut(),
            Self::Agent(host) => host.as_mut(),
            Self::Fake(host) => host.as_mut(),
            Self::Peer(peer) => peer.as_mut(),
            Self::Relay { process, .. } => process.as_mut(),
        }
    }
}

fn survey_configuration(direct: bool) -> smith_agent_service::Config {
    let mut profile = crate::profile();
    profile.policy.parallel_tools = 8;
    let mut declarations = crate::declarations(4096);
    if direct {
        let mut endpoint = declarations.endpoints[0].clone();
        endpoint.number = 1;
        declarations.endpoints = Box::new([declarations.endpoints[0].clone(), endpoint]);
    }
    let mut limits = smith_agent_service::profile::derive(&profile, &declarations).expect("survey profile");
    limits.domain.configured_endpoint_bytes = 4096;
    limits.llm.translation.client.request = 1_048_576;
    let mut config = crate::configuration_with_limits(skein_llm::Provider::OpenAi, &limits);
    if direct {
        survey_endpoint(&mut config);
    }
    config
}

fn survey_endpoint(config: &mut smith_agent_service::Config) {
    use smith_protocol_llm::{ConfiguredEndpoint, OversizedReasoning};
    let limits = config.limits;
    config.llm_endpoints = smith_protocol_llm::Endpoints::new(
        [0, 1]
            .into_iter()
            .map(|number| ConfiguredEndpoint {
                name: smith_domain::llm::Endpoint(number),
                connect: Duration::from_secs(1),
                handshake: Duration::from_secs(1),
                oversized_reasoning: OversizedReasoning::Fail,
                destination: skein_llm_connection::Endpoint {
                    limits: limits.llm.translation.client,
                    credential: skein_llm::client::CredentialLimits { value: limits.llm.grant_value_bytes },
                    address: kernel::Addr::from((std::net::Ipv4Addr::LOCALHOST, 443)),
                    transport: skein_llm_connection::Transport::Plaintext,
                    llm: skein_llm::Endpoint::openai(),
                },
            })
            .collect::<Vec<_>>()
            .into(),
        2,
    )
    .expect("survey endpoints");
    let mut endpoint = config.domain.limits[0].clone();
    endpoint.endpoint = smith_domain::run::charter::Endpoint(1);
    config.domain.limits = Box::new([config.domain.limits[0].clone(), endpoint]);
    config.domain.endpoints =
        Box::new([smith_domain::run::charter::Endpoint(0), smith_domain::run::charter::Endpoint(1)]);
    let mut endpoints = skein_lib::List::with_capacity(2);
    for number in [0, 1] {
        endpoints
            .push(smith_protocol_translate::Endpoint {
                name: if number == 1 { b"direct".as_slice().into() } else { Box::default() },
                number,
                dialect: 3,
            })
            .expect("endpoint");
    }
    config.channel_endpoints = smith_protocol_translate::Endpoints::new(endpoints);
}

fn survey_peer() -> skein_fake_peers::llm::Peer {
    use skein_fake_llm_domain::api;
    crate::fake::configured(
        (0..6)
            .map(|index| api::Script {
                pace: None,
                cue: format!("SURVEY-{index}:").into_bytes().into(),
                turns: Box::new([smith_agent_world::fixture::says(
                    Box::new([api::Line::Text { text: format!("survey answer {index}").into_bytes().into() }]),
                    1,
                )]),
            })
            .collect::<Vec<_>>()
            .into(),
        crate::fake::credential(false),
        Duration::from_millis(10),
    )
}

fn survey_start(case: Case, charter: &[u8], value: &smith_channel::GrantValue) -> skein_channel::Frame {
    let frame = tools_start(charter, value);
    if case != (Case::SurveyBurst { direct: true }) {
        return frame;
    }
    crate::wire::edit_start(&frame, |start| {
        let mut grants = skein_lib::List::with_capacity(2);
        grants.push(start.grants.as_slice()[0].clone()).expect("main grant");
        grants
            .push(smith_channel::Grant {
                account: 1,
                generation: 1,
                valid: Duration::from_secs(7200),
                value: crate::bearer(b"token"),
            })
            .expect("child grant");
        start.grants = grants;
    })
}

fn payload_configuration(tool_payload: u32) -> smith_agent_service::Config {
    let mut profile = crate::profile();
    profile.declared.tool_payload = tool_payload;
    profile.declared.file_bytes = profile.declared.file_bytes.max(tool_payload);
    let mut declarations = crate::declarations(4096);
    for endpoint in &mut declarations.endpoints {
        // skein-llm admits six escape bytes per input byte, eight bytes per token,
        // with room for the completion's framing.
        endpoint.limits.output = tool_payload * 6 / 8 + 1024;
        endpoint.limits.window = endpoint.limits.window.max(endpoint.limits.output * 2);
    }
    let mut limits = smith_agent_service::profile::derive(&profile, &declarations).expect("payload profile derives");
    limits.domain.configured_endpoint_bytes = 4096;
    let mut config = crate::configuration_with_limits(skein_llm::Provider::OpenAi, &limits);
    config.domain.limits[0].output = declarations.endpoints[0].limits.output;
    config.domain.limits[0].protocol_allowance = smith_agent_service::profile::endpoint_allowance(
        &profile,
        &declarations.endpoints[0],
        &limits.domain.session.tools,
    )
    .expect("payload endpoint framing");
    config
}

fn configuration(case: Case) -> smith_agent_service::Config {
    let mut config = if let Case::SurveyBurst { direct } = case {
        survey_configuration(direct)
    } else if let Case::Payload { tool_payload } = case {
        payload_configuration(tool_payload)
    } else if let Case::Burst { conversations } = case {
        room::configuration(conversations)
    } else if case.captures() {
        let mut limits = crate::limits();
        limits.llm.translation.client.request = 1_048_576;
        crate::configuration_with_limits(skein_llm::Provider::OpenAi, &limits)
    } else {
        crate::configuration()
    };
    config.domain.programs = if case == Case::Unbound {
        Box::default()
    } else {
        Box::new([smith_domain::Program {
            endpoint: smith_domain::run::charter::Endpoint(0),
            name: b"claude_code".as_slice().into(),
        }])
    };
    config.limits.io.close_timeout = Duration::from_millis(10);
    config.program = Some(smith_agent_service::ProgramBackend {
        keep_program_prompt: false,
        program: smith_protocol_program::Programs {
            claude: b"/programs/claude".as_slice().into(),
            directory: b"/programs".as_slice().into(),
        },
        endpoints: if case == Case::Unbound { Box::default() } else { Box::new([0]) },
        relay: b"/programs/smith-agent".as_slice().into(),
        entropy: Secret::new(Box::new([7; 32])),
        effective_user: 1000,
        parent: None,
    });
    receiving(&mut config, case);
    config.limits.machine.env_bytes = 4096;
    config.environment = smith_protocol_machine::Environment::encode(&environment(case), &config.limits.machine)
        .expect("private test environment");
    config
}

fn environment(case: Case) -> Vec<smith_protocol_machine::Variable> {
    let mut variables = vec![
        smith_protocol_machine::Variable {
            name: b"WAIT_PROOF".as_slice().into(),
            value: if matches!(case, Case::Waiting | Case::ParkWaiting) {
                b"1".as_slice().into()
            } else {
                b"0".as_slice().into()
            },
        },
        smith_protocol_machine::Variable { name: b"HOME".as_slice().into(), value: b"/home".as_slice().into() },
        smith_protocol_machine::Variable {
            name: b"EARLY_EXIT".as_slice().into(),
            value: if case == Case::EarlyExit { b"1".as_slice().into() } else { b"0".as_slice().into() },
        },
    ];
    if matches!(case, Case::Payload { .. }) {
        variables.push(smith_protocol_machine::Variable {
            name: b"FAKE_CLAUDE_LARGE_STORY".as_slice().into(),
            value: b"1".as_slice().into(),
        });
    }
    if case == Case::Credentials {
        variables.extend(
            [
                ("ANTHROPIC_AUTH_TOKEN", "token-for-work"),
                ("CLAUDE_CODE_OAUTH_TOKEN", "token-for-work"),
                ("CLAUDE_CODE_USE_BEDROCK", "1"),
                ("AWS_BEARER_TOKEN_BEDROCK", "token-for-work"),
                ("CLAUDE_CONFIG_DIR", "/elsewhere"),
                ("TERM", "dumb"),
            ]
            .map(|(name, value)| smith_protocol_machine::Variable {
                name: name.as_bytes().into(),
                value: value.as_bytes().into(),
            }),
        );
    }
    variables
}

fn receiving(config: &mut smith_agent_service::Config, case: Case) {
    // These worlds offer a 128-byte report or bounded Open text, without host tools.
    // Keep result receiving bounds small enough to exercise the program
    // alongside the unchanged two-gigabyte test deployment.
    config.limits.domain.run.run_bytes = config.limits.domain.run.run_bytes.min(4096);
    config.limits.domain.run.outcome_bytes = config.limits.domain.run.outcome_bytes.min(4096);
    config.limits.domain.run.answer_bytes = config.limits.domain.run.answer_bytes.min(4096);
    config.limits.domain.run.check_tail = config.limits.domain.run.check_tail.min(256);
    config.limits.domain.run.host_reply_bytes = config.limits.domain.run.host_reply_bytes.min(4096);
    config.limits.domain.run.message_bytes = config.limits.domain.run.message_bytes.min(4096);
    if case.workspace() {
        config.limits.domain.run.outcome_bytes = 512;
        config.limits.domain.run.answer_bytes = 512;
        config.limits.domain.run.host_reply_bytes = 512;
        config.limits.domain.run.message_bytes = 512;
        config.limits.domain.run.check_tail = 64;
    }
    config.limits.domain.session.delegated_result_bytes =
        smith_domain::feedback_bound(&config.limits.domain.run).expect("complete bounded feedback");
    if case.workspace() {
        config.limits.events = Some(
            smith_agent_service::event_limits(
                &config.limits,
                if case.captures() {
                    smith_protocol_events::sinks::Capture::Everything
                } else {
                    smith_protocol_events::sinks::Capture::None
                },
                1,
                0,
                &[],
                Duration::from_secs(1),
            )
            .expect("event bounds"),
        );
    }
}

fn make_agent(spawn: &Spawn, inherited: &Inherited) -> Proc {
    let case: Case = serde_json::from_slice(&spawn.args[0]).expect("scenario arguments");
    let configuration = configuration(case);
    let fd = inherited.pipes.iter().find(|(child, _)| *child == 2).expect("agent stderr").1;
    let (errors, capture) = crate::AgentErrors::pipe(fd);
    let pipe = |number| inherited.pipes.iter().find(|(child, _)| *child == number).expect("agent pipe").1;
    let mut configuration = smith_agent_shell::config::Configuration {
        memory: configuration.limits.memory,
        service: configuration,
        trace: if case.workspace() {
            Some(smith_agent_shell::trace::TraceConfig {
                path: "/home/events.jsonl".into(),
                capture: if case.captures() {
                    smith_protocol_events::sinks::Capture::Everything
                } else {
                    smith_protocol_events::sinks::Capture::None
                },
                delivery: smith_protocol_events::sinks::Delivery::Complete,
            })
        } else {
            None
        },
        profile: room::profile(case),
        declarations: room::declarations(case),
        program: None,
        program_endpoints: std::collections::BTreeSet::new(),
    };
    let host_reach = crate::apply_spawn_environment(&mut configuration, spawn);
    let mut agent = smith_agent_shell::Agent::with_host_places(
        configuration,
        smith_agent_shell::Resources {
            input: pipe(0),
            output: pipe(1),
            error: Some(pipe(2)),
            signals: inherited.signal,
            seed: 7,
            pid: 101,
            trace: inherited.appends.first().map(|(_, fd)| *fd),
            roots: if case.workspace() {
                Some(
                    inherited
                        .roots
                        .iter()
                        .filter(|(name, _)| name.as_ref() != b"programs")
                        .map(|(_, fd)| *fd)
                        .collect(),
                )
            } else {
                None
            },
            programs: Some(smith_agent_shell::ProgramResources {
                relay: "/programs/smith-agent".into(),
                entropy: Secret::new(Box::new([7; 32])),
                directory: inherited.roots.first().map(|(_, fd)| *fd),
            }),
        },
        host_reach,
        smith_protocol_program::backend::RunFiles::Programs,
        Box::new(errors),
    )
    .expect("program agent starts");
    crate::world::dump_agent(&mut agent, spawn);
    Proc::Agent(Box::new(capture.host(agent)))
}

fn make_fake(spawn: &Spawn, inherited: &Inherited) -> Proc {
    waiting::timeout(spawn);
    assert!(
        spawn.env.iter().any(|entry| entry.as_ref() == b"CLAUDE_CONFIG_DIR=/programs/source"),
        "each invocation uses the source's configuration directory"
    );
    assert_eq!(
        spawn.env.iter().filter(|entry| entry.starts_with(b"ANTHROPIC_")).map(AsRef::as_ref).collect::<Vec<_>>(),
        [b"ANTHROPIC_CONFIG_DIR=/programs/source/anthropic".as_slice()]
    );
    let mut spawn = fake_launch(spawn);
    if spawn.args.first().is_some_and(|argument| argument.as_ref() == b"-p")
        && spawn.env.iter().any(|entry| entry.as_ref() == b"EARLY_EXIT=1")
    {
        spawn.args = Box::new([b"unknown-command".as_slice().into()]);
    }
    Proc::Fake(Box::new((smith_fake_claude::hosted(b"/programs/claude").make)(&spawn, inherited)))
}

fn fake_launch(spawn: &Spawn) -> Spawn {
    smith_fake_claude::simulated_launch(spawn, b"/programs", b"/work/repo")
}

fn make_relay(spawn: &Spawn, inherited: &Inherited) -> Proc {
    relay(spawn, inherited, &spawn.args)
}

fn relay(spawn: &Spawn, inherited: &Inherited, arguments: &[Box<[u8]>]) -> Proc {
    let pipe = |number| inherited.pipes.iter().find(|(child, _)| *child == number).map(|(_, fd)| *fd);
    let environment = spawn
        .env
        .iter()
        .map(|entry| {
            String::from_utf8_lossy(entry.split(|byte| *byte == b'=').next().expect("entry name")).into_owned()
        })
        .collect();
    Proc::Relay {
        environment,
        process: Box::new(smith_agent_shell::relay::Process::new(
            arguments,
            &spawn.env,
            smith_agent_shell::relay::Faces {
                stdin: pipe(0).expect("relay input"),
                stdout: pipe(1).expect("relay output"),
                stderr: pipe(2),
                signal: inherited.signal,
            },
        )),
    }
}

fn make_failed_relay(spawn: &Spawn, inherited: &Inherited) -> Proc {
    // The relay refuses empty arguments, settling its pipes without a
    // handshake. Claude then emits an init with smith's server marked failed.
    relay(spawn, inherited, &[])
}

struct Machine {
    files: Files,
    base: Opened,
    change_after_snapshot: bool,
    snapshot: Option<skein_sim::Handle>,
    snapshot_closed: bool,
    changed: bool,
}

impl skein_world::Machine for Machine {
    fn open_root(&mut self, path: &[u8]) -> Result<skein_sim::Handle, kernel::Error> {
        self.files
            .open(self.base, path.strip_prefix(b"/").unwrap_or(path), How::Directory)
            .map(|opened| skein_sim::Handle::new(opened.raw()))
            .map_err(skein_fake_machine::kernel_error)
    }
    fn close_root(&mut self, root: skein_sim::Handle) {
        self.files.close(Opened::new(root.raw()));
    }
    fn open_append(
        &mut self,
        root: skein_sim::Handle,
        path: &[u8],
        mode: u32,
    ) -> Result<skein_sim::Handle, kernel::Error> {
        self.files
            .open(Opened::new(root.raw()), path, How::Append { mode })
            .map(|opened| skein_sim::Handle::new(opened.raw()))
            .map_err(skein_fake_machine::kernel_error)
    }
    fn step(&mut self, call: skein_sim::Call, answers: &mut Queue<skein_sim::Answer>) {
        let snapshot_open = self.change_after_snapshot
            && matches!(&call.ask, skein_sim::Ask::Open { path, .. } if path.as_ref() == b"a");
        let snapshot_close = matches!(&call.ask, skein_sim::Ask::Close { file } if Some(*file) == self.snapshot);
        // The agent loads `a` beneath the workspace root before Allow. The
        // native fake opens its absolute path beneath the fixture root only
        // after that load has closed and the permission answer has arrived.
        if self.change_after_snapshot
            && matches!(&call.ask, skein_sim::Ask::Open { path, .. } if path.as_ref() == b"work/repo/a")
        {
            assert!(self.snapshot_closed, "the native Read follows its settled snapshot");
            let file = self.files.open(self.base, b"work/repo/a", How::Write).expect("world mutation file");
            self.files.write(file, 0, b"world!\n").expect("world mutation");
            self.files.close(file);
            self.change_after_snapshot = false;
            self.changed = true;
        }
        skein_fake_machine::step(&mut self.files, call, answers);
        if snapshot_open {
            let answer = answers.iter().last().expect("open answer");
            let Ok(skein_sim::Reply::Opened(file)) = answer.result else { panic!("snapshot opened") };
            self.snapshot = Some(file);
        }
        if snapshot_close {
            self.snapshot_closed = true;
        }
    }
}

struct Judge {
    finding: Option<String>,
    cancel: Option<Time>,
    wait_for_exit: bool,
    ended: bool,
    waiting: waiting::Release,
    cancel_with_child: bool,
}

impl Judge {
    fn act_checked(&mut self, now: Time, procs: &mut [Proc]) -> Result<(), String> {
        self.waiting.act(now, procs)?;
        let exited = procs.iter().any(|process| matches!(process, Proc::Parent(parent) if parent.status.is_some()));
        if exited {
            for process in procs.iter_mut() {
                if let Proc::Peer(peer) = process {
                    peer.shutdown();
                }
            }
        }
        if self.cancel_with_child
            && procs
                .iter()
                .filter(|process| matches!(process, Proc::Fake(fake) if fake.active_turn().is_some()))
                .count()
                == 2
        {
            if let Proc::Parent(parent) = procs.first_mut().ok_or("parent first")? {
                parent.cancel_pending = true;
            }
            self.cancel_with_child = false;
        }
        if self.cancel.is_some_and(|at| now >= at) {
            if let Proc::Parent(parent) = procs.first_mut().ok_or("parent first")?
                && !parent.peer.observed().iter().any(|frame| frame.kind == 0x0110)
                && parent.status.is_none()
            {
                parent.cancel_pending = true;
            }
            self.cancel = None;
        }
        Ok(())
    }
}

impl Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.act_checked(now, procs).err();
        }
    }
    fn watch(&mut self, now: Time, procs: &[Proc]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        self.waiting.watch(now, procs)?;
        for (main_index, process) in procs.iter().enumerate() {
            if let Proc::Fake(main) = process
                && main.active_turn() == Some(2)
                && main.pending_tool() == Some("finish")
            {
                for (index, child) in procs.iter().enumerate() {
                    if index != main_index
                        && let Proc::Fake(child) = child
                        && child.exit().is_none()
                    {
                        return Err(String::from("child program exit precedes main's second turn"));
                    }
                }
            }
        }

        if let Proc::Parent(parent) = procs.first().ok_or("parent first")? {
            self.ended = parent.peer.observed().iter().any(|frame| frame.kind == 0x0110);
        }
        if self.wait_for_exit
            && let Proc::Parent(parent) = procs.first().ok_or("parent first")?
            && parent.peer.observed().iter().any(|frame| frame.kind == 0x0110)
        {
            for process in procs {
                if let Proc::Fake(program) = process
                    && program.exit().is_none()
                {
                    return Err(String::from("program exit precedes the host answer"));
                }
            }
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        self.cancel.or(self.waiting.deadline())
    }
    fn passed(&self) -> bool {
        self.finding.is_none()
            && (self.cancel.is_none()
                && !self.cancel_with_child
                && self.waiting.passed()
                && (!self.wait_for_exit || self.ended))
    }
    fn last_word(&self) -> skein_world::LastWord {
        skein_world::LastWord::LastExpectation
    }
}

/// An independently decoded channel and program-file observation after settlement.
#[expect(clippy::partial_pub_fields, reason = "the fake filesystem stays private to activation replay")]
pub struct Run {
    files: Option<Files>,
    /// The played faults and the independently counted run transitions.
    pub ledger: skein_world::faults::FaultLedger,
    pub runs: smith_faults::Runs,
    pub frames: Vec<skein_fake_channel::Observed>,
    pub invocations: Vec<smith_fake_claude::Observation>,
    pub seen: Vec<smith_fake_claude::Seen>,
    pub received: Vec<serde_json::Value>,
    pub exits: Vec<Exit>,
    pub errors: Vec<u8>,
    pub run_directories: Vec<Vec<u8>>,
    /// Names from each relay's spawn, with no environment values retained.
    pub relay_environments: Vec<Vec<String>>,
    pub events: Vec<smith_events::Record>,
    /// Final bytes of the writable fixture, read after the run settles.
    pub workspace_file: Option<Vec<u8>>,
    pub workspace_empty_directory: bool,
    /// The world changed the file after its snapshot settled.
    pub snapshot_changed: bool,
    /// Final bytes of the fixture outside every admitted workspace directory.
    pub outside_file: Option<Vec<u8>>,
    /// Final bytes of the read-only library fixture.
    pub library_file: Option<Vec<u8>>,
}

impl Run {
    /// The host's terminal record, decoded independently of the agent.
    #[must_use]
    pub fn answer(&self) -> Option<smith_channel::Answer> {
        self.frames.iter().find(|frame| frame.kind == 0x0110).map(|frame| {
            smith_channel::Answer::decode(&smith_channel::CEILINGS, &mut Reader::new(&frame.body))
                .expect("answer bytes")
        })
    }
}

fn fixture(story: &Story, login: Option<&[u8]>, case: Case) -> (Files, Opened) {
    let mut files = Files::new();
    let mut items = vec![
        Item::directory(b"home").mode(0o700),
        Item::directory(b"work").mode(0o700),
        Item::directory(b"work/repo").mode(0o700),
        Item::directory(b"library").mode(0o700),
        Item::directory(b"programs").mode(0o700),
        Item::directory(b"programs/source").mode(0o700),
        Item::file(b"programs/source/fake-claude.story", &story.encode()),
    ];
    if let Some(login) = login {
        items.push(Item::file(b"programs/source/fake-claude.login", login).mode(0o600));
    }
    if case.workspace() {
        items.extend([
            Item::file(b"work/repo/a", b"before\n"),
            Item::directory(b"work/repo/src"),
            Item::file(b"work/repo/src/main.rs", b"fn main() {}\n"),
            Item::file(b"work/repo/README.md", b"A small example.\n"),
            Item::directory(b"work/repo/empty"),
            Item::file(b"library/a", b"library text"),
            Item::directory(b"outside"),
            Item::file(b"outside/a", b"outside text"),
        ]);
    }
    let base = files.lay(&items);
    (files, base)
}

/// Drive an ordinary scripted program on the deterministic machine.
#[must_use]
pub fn run(
    case: Case,
    story: &Story,
    login: Option<&[u8]>,
    charter: &[u8],
    value: &smith_channel::GrantValue,
    refresh: Option<&smith_channel::GrantValue>,
) -> Run {
    run_scenario(case, story, charter, value, RunOptions { login, refresh, ..RunOptions::default() })
}

/// Run a program story whose host gives a model record on a sub-agent lookup.
#[must_use]
pub fn run_with_model(story: &Story, charter: &[u8], model: smith_charter::Llm) -> Run {
    run_scenario(
        Case::Events,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), offered_model: Some(model), ..RunOptions::default() },
    )
}

/// Run a sweep's story with scheduling independent of its fault draws.
#[must_use]
pub fn seeded(seed: u64, case: Case, story: &Story, charter: &[u8]) -> Run {
    run_scenario(
        case,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), seed: Some(seed), ..RunOptions::default() },
    )
}

/// Change the workspace file after smith's snapshot and before the native Read.
#[must_use]
pub fn run_after_snapshot(story: &Story, charter: &[u8]) -> Run {
    run_scenario(
        Case::Tools,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), change_after_snapshot: true, ..RunOptions::default() },
    )
}

/// Cancel once main and its child's first program turns have both started.
#[must_use]
pub fn cancel_with_child(story: &Story, charter: &[u8]) -> Run {
    run_scenario(
        Case::Events,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), cancel_with_child: true, ..RunOptions::default() },
    )
}

/// Restore the host's recorded window through the shipped program composition.
#[must_use]
pub fn run_with_window(story: &Story, charter: &[u8], turns: &[Box<[u8]>]) -> Run {
    run_scenario(
        Case::Transcript,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), history: Some(turns), ..RunOptions::default() },
    )
}

/// Drive Open replies and parent messages on one program input.
#[must_use]
pub fn open(story: &Story, charter: &[u8], releases: &[HostMessage]) -> Run {
    open_with_window(story, charter, releases, None)
}

/// Restore an Open window, or begin fresh, with the same parent release driver.
#[must_use]
pub fn open_with_window(story: &Story, charter: &[u8], releases: &[HostMessage], turns: Option<&[Box<[u8]>]>) -> Run {
    run_scenario(
        Case::Open,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), history: turns, releases: Some(releases), ..RunOptions::default() },
    )
}

/// Drive one hosted program scenario on the shared deterministic world and machine.
#[must_use]
fn run_scenario(
    case: Case,
    story: &Story,
    charter: &[u8],
    value: &smith_channel::GrantValue,
    mut options: RunOptions<'_>,
) -> Run {
    let mut story = story.clone();
    if !case.completes() && story.turns.is_empty() {
        story.turns.push(smith_fake_claude::Turn::new(vec![smith_fake_claude::Step::Hang]));
    }
    let (mut files, base) = carry::machine(options.files.take(), &story, options.login, case);
    let root = files.open(base, b".", How::Directory).expect("parent root");
    let machine = Machine {
        files,
        base,
        change_after_snapshot: options.change_after_snapshot,
        snapshot: None,
        snapshot_closed: false,
        changed: false,
    };
    let mut world = skein_world::World::new_controlled(
        options.seed.unwrap_or(7),
        skein_sim::Config::calm(),
        skein_world::Memory::Checked,
        |_| Judge {
            finding: None,
            wait_for_exit: case.completes(),
            ended: false,
            waiting: options
                .releases
                .map_or_else(|| waiting::Release::new(case == Case::Waiting), waiting::Release::open),
            cancel: if case.completes() { None } else { Some(Time::ZERO.saturating_add(Duration::from_millis(50))) },
            cancel_with_child: options.cancel_with_child,
        },
    )
    .with_machine(machine);
    host_agent(&mut world, case);
    host_programs(&mut world, case);
    spawn_parent(&mut world, root, case, charter, value, &options);
    if case == (Case::SurveyBurst { direct: true }) {
        world.spawn(|| Proc::Peer(Box::new(survey_peer())));
    } else if matches!(case, Case::Burst { .. }) {
        world.spawn(|| Proc::Peer(Box::new(room::peer(&story))));
    }
    let mut clock = faults::Clock::default();
    clock.account(charter);
    let mut outcome = world.run_with_inputs(|sim, _, procs| {
        clock.observe(sim.now(), procs);
    });
    let mut run = observe_run(&mut outcome, base, case, options.dumps.is_some());
    faults::record(&mut run, &clock, case);
    outcome.machine.files.close(base);
    assert_eq!(outcome.machine.files.open_handles(), 0, "fixture handles settle");
    run.files = Some(core::mem::replace(&mut outcome.machine.files, Files::new()));
    run
}

type ProgramWorld = skein_world::World<Proc, Judge, Machine>;

fn host_agent(world: &mut ProgramWorld, case: Case) {
    let operations = smith_agent_service::program_operations(&configuration(case))
        .expect("program operation bound")
        .checked_add(8)
        .expect("shell routes");
    world.host_startup(
        HostedProgram { program: b"smith".as_slice().into(), make: make_agent, instances: 1, operations },
        startup_roots,
        startup_appends,
    );
}

fn startup_roots(spawn: &Spawn) -> Vec<skein_world::StartupRoot> {
    let case: Case = serde_json::from_slice(&spawn.args[0]).expect("case");
    if case == Case::MissingRoot {
        Vec::new()
    } else {
        let mut roots = vec![skein_world::StartupRoot {
            name: b"programs".as_slice().into(),
            path: b"/programs".as_slice().into(),
        }];
        if case.workspace() {
            roots.extend([
                skein_world::StartupRoot { name: b"cwd".as_slice().into(), path: b"/work/repo".as_slice().into() },
                skein_world::StartupRoot { name: b"library".as_slice().into(), path: b"/library".as_slice().into() },
            ]);
        }
        roots
    }
}

fn startup_appends(spawn: &Spawn) -> Vec<skein_world::StartupAppend> {
    let case: Case = serde_json::from_slice(&spawn.args[0]).expect("scenario");
    if case.workspace() {
        vec![skein_world::StartupAppend {
            name: b"trace".as_slice().into(),
            root: b"/home".as_slice().into(),
            path: b"events.jsonl".as_slice().into(),
            mode: 0o600,
        }]
    } else {
        vec![]
    }
}

fn host_programs(world: &mut ProgramWorld, case: Case) {
    // Main and each child check their login before printing.
    let factory = smith_fake_claude::hosted(b"/programs/claude");
    world.host_startup(
        HostedProgram {
            program: factory.program,
            make: make_fake,
            instances: configuration(case).limits.domain.run.run_conversations * 2,
            operations: factory.operations,
        },
        |spawn| {
            let launch = fake_launch(spawn);
            smith_fake_claude::config_root(&launch).into_iter().chain(smith_fake_claude::mcp_root(&launch)).collect()
        },
        |spawn| smith_fake_claude::observation_append(spawn).into_iter().collect(),
    );
    world.host(HostedProgram {
        program: b"/programs/smith-agent".as_slice().into(),
        make: if case == Case::MissingServer { make_failed_relay } else { make_relay },
        // Main and its inspect-only children each keep a relay.
        instances: configuration(case).limits.domain.run.run_conversations,
        operations: smith_agent_shell::relay::operations(),
    });
}

fn spawn_parent(
    world: &mut ProgramWorld,
    root: Opened,
    case: Case,
    charter: &[u8],
    value: &smith_channel::GrantValue,
    options: &RunOptions<'_>,
) {
    world.spawn_root(skein_sim::Handle::new(root.raw()), |root| {
        let initial = waiting::initial(matches!(case, Case::Waiting | Case::ParkWaiting | Case::Open));
        let mut parent = Parent::new(
            root,
            charter,
            value,
            ParentOptions {
                message: initial.as_ref(),
                setup: Setup {
                    capture: if case.captures() {
                        smith_protocol_events::sinks::Capture::Everything
                    } else {
                        smith_protocol_events::sinks::Capture::None
                    },
                    ..Setup::default()
                },
                ..ParentOptions::default()
            },
        );
        parent.program_messages = waiting::messages(options.releases.unwrap_or(&[]));
        parent.program_model.clone_from(&options.offered_model);
        parent.program_arguments(
            Box::new([serde_json::to_vec(&case).expect("case arguments").into()]),
            options.refresh.cloned(),
        );
        if case == Case::Credentials {
            parent.give_environment(&[b"CARGO_HOME=/c", b"ANTHROPIC_API_KEY=fixture-credential"]);
        }
        if let Some(dumps) = options.dumps {
            parent.dump_to(dumps);
        }
        if case.workspace() {
            parent.peer = if matches!(case, Case::Payload { .. } | Case::SurveyBurst { .. } | Case::Burst { .. }) {
                crate::host_with_limits(configuration(case).limits.channel)
            } else {
                crate::host()
            };
            parent.peer.play(if matches!(case, Case::Burst { .. }) {
                room::grant(tools_start(charter, value), case)
            } else {
                survey_start(case, charter, value)
            });
            parent.program_host_answers = Some(0);
        }
        if case == Case::Open {
            parent.program_host_answers = Some(0);
        }
        carry::activation(&mut parent, case, charter, value, options);
        Proc::Parent(Box::new(parent))
    });
}

fn observe_run(
    outcome: &mut skein_world::Outcome<Proc, Machine>,
    base: Opened,
    case: Case,
    exact_arguments: bool,
) -> Run {
    assert!(outcome.procs.iter().all(Host::is_empty), "every hosted process settles");
    let Proc::Parent(parent) = &outcome.procs[0] else { panic!("parent first") };
    let bytes = observation_bytes(&mut outcome.machine.files, base);
    let run_directories = run_directories(&mut outcome.machine.files, base);
    Run {
        ledger: skein_world::faults::FaultLedger::new(),
        runs: smith_faults::Runs::new(),
        workspace_file: fixture_file(&mut outcome.machine.files, base, b"work/repo/a"),
        workspace_empty_directory: match outcome.machine.files.open(base, b"work/repo/empty", How::Directory) {
            Ok(directory) => {
                outcome.machine.files.close(directory);
                true
            }
            Err(_) => false,
        },
        snapshot_changed: outcome.machine.changed,
        outside_file: fixture_file(&mut outcome.machine.files, base, b"outside/a"),
        library_file: fixture_file(&mut outcome.machine.files, base, b"library/a"),
        frames: parent.peer.observed().to_vec(),
        errors: parent.errors.clone(),
        invocations: if exact_arguments {
            smith_fake_claude::observations(&bytes)
        } else {
            redacted_invocations(&bytes)
        },
        seen: smith_fake_claude::seen(&bytes),
        received: smith_fake_claude::received(&bytes),
        exits: outcome.procs.iter().filter_map(Host::exit).collect(),
        run_directories,
        relay_environments: outcome
            .procs
            .iter()
            .filter_map(|process| match process {
                Proc::Relay { environment, .. } => Some(environment.clone()),
                Proc::Parent(_) | Proc::Agent(_) | Proc::Fake(_) | Proc::Peer(_) => None,
            })
            .collect(),
        events: read_events(&mut outcome.machine.files, base, case),
        files: None,
    }
}

fn observation_bytes(files: &mut Files, base: Opened) -> Vec<u8> {
    let Ok(file) = files.open(base, b"programs/source/fake-claude.observations", How::Read) else { return Vec::new() };
    let bytes = files.read(file, 0, 1_000_000).expect("observations");
    files.close(file);
    bytes
}

fn run_directories(files: &mut Files, base: Opened) -> Vec<Vec<u8>> {
    let Ok(root) = files.open(base, b"programs/.runs", How::Directory) else { return Vec::new() };
    let entries = files.list(root, 256, 65_536).expect("run directory entries");
    files.close(root);
    entries.into_iter().map(|_| b"<private-run>".to_vec()).collect()
}

fn read_events(files: &mut Files, base: Opened, case: Case) -> Vec<smith_events::Record> {
    if !case.workspace() {
        return Vec::new();
    }
    let file = files.open(base, b"home/events.jsonl", How::Read).expect("trace file");
    let size = u32::try_from(files.stat(file).size).expect("trace size");
    let bytes = files.read(file, 0, size).expect("event stream");
    files.close(file);
    crate::events::read(&bytes, configuration(case).limits.events.as_ref().expect("event limits"))
}

fn fixture_file(files: &mut Files, base: Opened, path: &[u8]) -> Option<Vec<u8>> {
    let file = files.open(base, path, How::Read).ok()?;
    let bytes = files.read(file, 0, 65_536).expect("bounded fixture file");
    files.close(file);
    Some(bytes)
}

pub(crate) fn cancel() -> skein_channel::Frame {
    let record = smith_channel::Cancel {};
    crate::frame!(0x0105, record)
}

fn with_transcript(charter: &[u8], value: &smith_channel::GrantValue) -> skein_channel::Frame {
    let frame = crate::start_workspace_message(charter, 8, false, None, value, None);
    crate::wire::edit_start(&frame, |start| {
        use smith_transcript::{self as t};
        let affinity = t::Affinity { key: [0; 16], thread: 0 };
        let opening = t::Opening { affinity, account: None, backend: t::Backend::Direct };
        let usage = t::Usage { input: None, output: None, cache_read: None, cache_write: None, reasoning: None };
        let turn = t::Turn {
            context_reference: None,
            kind: t::TurnKind::Ordinary,
            opening: Some(opening),
            endpoint: Box::default(),
            model: Box::default(),
            effort: None,
            dialect: 0,
            place: 1,
            usage,
            spent: 0,
            jobs: 0,
            messages: skein_lib::List::with_capacity(0),
            system: None,
        };
        start.transcript = smith_protocol_translate::transcript_piece(&[turn
            .encode(&smith_transcript::CEILINGS)
            .expect("bounded transcript")])
        .expect("transcript piece");
    })
}

fn redacted_invocations(bytes: &[u8]) -> Vec<smith_fake_claude::Observation> {
    let mut invocations = smith_fake_claude::observations(bytes);
    for invocation in &mut invocations {
        for argument in invocation.arguments.iter_mut().chain(std::iter::once(&mut invocation.directory)) {
            if let Some(start) = argument.find("/.runs/") {
                let after = start + "/.runs/".len();
                if let Some(end) = argument[after..].find('/') {
                    argument.replace_range(after..after + end, "<private-run>");
                }
            }
        }
    }
    invocations
}

fn tools_start(charter: &[u8], value: &smith_channel::GrantValue) -> skein_channel::Frame {
    let frame = crate::start_workspace_message(charter, 8, false, None, value, None);
    crate::wire::edit_start(&frame, |start| {
        let mut directories = skein_lib::List::with_capacity(2);
        for (name, path, writable) in [
            (b"repo".as_slice(), b"/work/repo".as_slice(), true),
            (b"library".as_slice(), b"/library".as_slice(), false),
        ] {
            directories
                .push(smith_channel::Directory {
                    results: None,
                    hooks: None,
                    name: name.into(),
                    path: path.into(),
                    writable,
                    git: false,
                    conflicts: skein_lib::List::with_capacity(0),
                })
                .expect("two roots");
        }
        start.workspace = Some(smith_channel::Workspace { directories });
    })
}

pub(crate) fn answer_host(parent: &mut Parent) {
    if let Some(answered) = parent.program_host_answers {
        let calls: Vec<_> =
            parent.peer.observed().iter().filter(|frame| frame.kind == 0x0107).skip(answered).cloned().collect();
        for frame in calls {
            let call = smith_channel::Call::decode(&smith_channel::CEILINGS, &mut Reader::new(&frame.body))
                .expect("host call");
            let reply = if let smith_channel::Ask::Model(ask) = call.ask {
                let model = parent.program_model.as_ref().expect("model lookup has a scripted answer");
                assert_eq!(ask.model, model.model);
                assert_eq!(call.effect, smith_channel::Effect::Read);
                let llm = smith_charter::Record::encode(model, &smith_charter::CEILINGS).expect("bounded model record");
                smith_channel::Reply::Model(smith_channel::ModelResult {
                    answer: smith_channel::ModelReply::Llm(smith_channel::ModelLlm { llm }),
                })
            } else {
                smith_channel::Reply::Host(smith_channel::HostReply { error: false, text: b"found".as_slice().into() })
            };
            let answer = smith_channel::HostAnswer { name: call.name, reply };
            parent.peer.play(crate::frame!(0x0102, answer));
            parent.program_host_answers = Some(parent.program_host_answers.expect("enabled host") + 1);
        }
    }
}

/// A program main granting inspect-only children with the same model at high effort.
#[must_use]
pub fn child_charter() -> Box<[u8]> {
    crate::wire::edit_charter(&crate::charter(), |parts| {
        crate::wire::budget(parts, 8, 20);
        let mut tools = parts.tools.clone();
        tools.families = smith_charter::Families { inspect: true, modify: false, shell: false, agents: true };
        parts.tools = tools;
        let mut child = parts.main.clone();
        child.effort = Some(b"high".as_slice().into());
        parts.models = skein_lib::List::with_capacity(1);
        parts.models.push(child).expect("declared child");
    })
}

/// Runs a completed fake program with real private dump files.
#[must_use]
pub fn run_dumping(story: &Story, charter: &[u8], directory: std::path::PathBuf, bound: u64) -> Run {
    let dumps = crate::world::DumpSettings { directory, bound };
    run_scenario(
        Case::Turns,
        story,
        charter,
        &crate::program(b"source"),
        RunOptions { login: Some(b"claude.ai"), dumps: Some(&dumps), ..RunOptions::default() },
    )
}
