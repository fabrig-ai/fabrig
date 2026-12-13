//! Shared agent startup and shell pass (smith/docs/design/protocol/agent.md, sections 4–6).
//! It keeps the service, startup header, inherited mount descriptors and error
//! output, and optional rendered request and program inputs for a private dump
//! (smith/docs/design/protocol/agent.status.md). It never keeps credentials
//! outside the service or knows the driving
//! kernel, simulator or neighbours. `Agent::read` reads startup settings;
//! `Agent::new` adopts caller resources; `Host::iterate` runs the same pass in
//! the binary and worlds. `run` supplies the binary's kernel and clock.

use std::io::Write;
#[cfg(unix)]
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

use service::profile::{Layer, LimitName, Refusal};
use skein_io::kernel::{Complete, Exit, Fd, Op, Submit};
use skein_lib::{List, Queue, Secret, Time, Token, Wall};
use skein_shell::Host;
#[cfg(unix)]
use skein_shell::{Clock, Config as KernelConfig, Kernel, OpenError, drive};
use smith_agent_service as service;
use smith_protocol_program::backend::RunFiles;

use crate::config;

/// Program resources supplied by the binary or a hosted process world (smith/docs/design/protocol/programs-claude-code.md, 1.1).
pub struct ProgramResources {
    pub relay: std::path::PathBuf,
    pub entropy: Secret,
    pub directory: Option<Fd>,
}

/// Channel and signal descriptors handed by the caller to one agent invocation.
pub struct Resources {
    pub input: Fd,
    pub output: Fd,
    pub signals: Fd,
    pub seed: u64,
    /// The process identity read by startup, or supplied by a simulated process.
    pub pid: u32,
    /// An already opened append descriptor for the configured trace, when the
    /// caller supplies startup effects. The invocation owns its close.
    pub trace: Option<Fd>,
    /// An inherited stderr descriptor whose close the invocation owns; the
    /// supplied writer owns the diagnostic bytes.
    pub error: Option<Fd>,
    /// When present, roots are adopted in Start order; unused roots close at
    /// the invocation's end instead of returning to the caller.
    pub roots: Option<Box<[Fd]>>,
    pub programs: Option<ProgramResources>,
}

/// The binary's agent and shell effects, hosted by a kernel or world until settlement.
pub struct Agent {
    #[cfg(unix)]
    dumps: Option<crate::dump::Dumps>,
    service: service::Service,
    header: Option<smith_events::SessionStarted>,
    run_files_root: Option<Fd>,
    roots: Option<std::vec::IntoIter<Fd>>,
    errors: Box<dyn Write>,
    error: Option<Fd>,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
    closing: u32,
    result: Option<Result<(), String>>,
    started: bool,
    reported: bool,
    operations: u32,
}

struct PreparedAgent {
    service: service::Service,
    header: Option<smith_events::SessionStarted>,
    unused_program_root: Option<Fd>,
    operations: u32,
    queue: u32,
}

impl Agent {
    /// Writes later service captures before their submissions leave the shell.
    #[cfg(unix)]
    pub fn dump_to(&mut self, dumps: crate::dump::Dumps) {
        self.service.keep_dumps();
        self.dumps = Some(dumps);
    }

    /// Read the binary's configuration and build the same invocation worlds host.
    /// Every startup refusal is written once to the supplied error output.
    #[cfg(unix)]
    pub fn read(path: &Path, resources: Resources, mut errors: Box<dyn Write>) -> Result<Self, String> {
        let configuration = read_configuration(path, errors.as_mut())?;
        Self::new(configuration, resources, errors)
    }

    /// Build a configured service and adopt its streams; `drain` announces startup.
    /// Worlds inject their clock through `iterate` and deterministic resource seeds.
    pub fn new(
        configuration: config::Configuration,
        resources: Resources,
        errors: Box<dyn Write>,
    ) -> Result<Self, String> {
        Self::with_host_places(configuration, resources, false, RunFiles::Programs, errors)
    }

    /// Build the invocation with the host's reach and private program-files parent.
    /// The invocation closes the host's files descriptor after all backends settle.
    pub fn with_host_places(
        configuration: config::Configuration,
        resources: Resources,
        host_reach: bool,
        run_files: RunFiles,
        mut errors: Box<dyn Write>,
    ) -> Result<Self, String> {
        let run_files_root = match &run_files {
            RunFiles::Host { root, .. } => Some(*root),
            RunFiles::Programs | RunFiles::Unavailable => None,
        };
        let prepared = match prepare(configuration, &resources, host_reach, run_files, run_files_root.is_some()) {
            Ok(prepared) => prepared,
            Err(why) => {
                diagnostic(errors.as_mut(), &why);
                return Err(why);
            }
        };
        let mut agent = Self {
            #[cfg(unix)]
            dumps: None,
            service: prepared.service,
            header: prepared.header,
            run_files_root,
            roots: resources.roots.map(|roots| roots.into_vec().into_iter()),
            errors,
            error: resources.error,
            completions: Queue::with_capacity(prepared.queue),
            submissions: Queue::with_capacity(prepared.queue),
            closing: 0,
            result: None,
            started: false,
            reported: false,
            operations: prepared.operations,
        };
        if let Some(root) = prepared.unused_program_root {
            agent.close(root);
        }
        Ok(agent)
    }

    /// The settled invocation's success or failure, already logged to error output.
    #[must_use]
    pub fn result(&self) -> Option<Result<(), &str>> {
        if self.is_empty() {
            self.result.as_ref().map(|result| result.as_ref().copied().map_err(String::as_str))
        } else {
            None
        }
    }

    /// Facts omitted from the host channel by its bounded projection.
    #[must_use]
    pub fn lost_channel_facts(&self) -> u64 {
        self.service.lost_channel_facts()
    }

    /// Live bytes omitted from the host channel under output pressure.
    #[must_use]
    pub fn lost_live_bytes(&self) -> u64 {
        self.service.lost_live_bytes()
    }

    fn close(&mut self, fd: Fd) {
        self.closing = self.closing.checked_add(1).expect("bounded inherited closes");
        self.submissions.push(Submit {
            op: Token::new(u64::MAX.checked_sub(u64::from(self.closing)).expect("bounded close token")),
            kind: Op::Close { fd },
        });
    }

    fn finish(&mut self, answered: bool) {
        self.result = Some(if answered {
            Ok(())
        } else {
            let why = match service::failure(&self.service).expect("an unanswered agent keeps its first failure") {
                service::Failure::ChannelEnded => "the channel ended before the answer",
                service::Failure::WriteFailed => "the channel's output failed",
                service::Failure::HostSilent => "the host was silent past its deadline",
                service::Failure::Credential => "a host credential could not be installed",
                service::Failure::Send => "a required host record could not be sent",
            };
            Err(format!("the run could not answer: {why}"))
        });
    }
}

fn effective_header(configuration: &config::Configuration) -> Result<List<smith_events::EffectiveLimit>, String> {
    config::effective_header(
        &configuration.profile,
        &configuration.declarations,
        &configuration.service.limits,
        &configuration.service.channel_endpoints,
        &configuration.service.llm_endpoints,
    )
    .map_err(config::ConfigurationRefusal::detail)
}

#[cfg(unix)]
fn prepare_program(configuration: &mut service::Config, resources: Option<&ProgramResources>) -> Result<(), String> {
    if let Some(program) = &mut configuration.program {
        let resources = resources.ok_or("a configured program requires its shell resources")?;
        program.relay = resources.relay.as_os_str().as_encoded_bytes().into();
        if program.relay.is_empty() || program.relay.len() > 4096 || program.relay.contains(&0) {
            return Err("the program relay must have a bounded executable path".into());
        }
        if resources.entropy.len() != 32 {
            return Err("program entropy must have 32 bytes".into());
        }
        program.entropy = Secret::new(resources.entropy.expose().into());
    } else if resources.is_some() {
        return Err("program resources require a configured program".into());
    }
    Ok(())
}

#[cfg(unix)]
fn adopt_program_root(service: &mut service::Service, resources: &Resources) -> Result<Option<Fd>, String> {
    if let Some(root) = resources.programs.as_ref().and_then(|programs| programs.directory) {
        match service.adopt_program_root(root) {
            Ok(()) => {}
            Err(service::AdoptError::Unconfigured) => return Ok(Some(root)),
            Err(error @ service::AdoptError::Full) => {
                return Err(format!("programs root cannot be adopted: {error:?}"));
            }
        }
    }
    Ok(None)
}

#[cfg(not(unix))]
fn validate_hosted(configuration: &config::Configuration, resources: &Resources) -> Result<(), String> {
    if resources.roots.is_none() {
        return Err("a hosted agent's roots are its host's to supply".into());
    }
    if let Some(trace) = &configuration.trace
        && resources.trace.is_none()
    {
        return Err(format!("the trace at {} is not supplied by the host", trace.path.display()));
    }
    if resources.programs.is_some() || configuration.program.is_some() || configuration.service.program.is_some() {
        return Err("program claude_code requires a native shell".into());
    }
    Ok(())
}

#[cfg(not(unix))]
fn prepare_program(configuration: &mut service::Config, resources: Option<&ProgramResources>) -> Result<(), String> {
    if configuration.program.is_some() || resources.is_some() {
        return Err("program claude_code requires a native shell".into());
    }
    Ok(())
}

#[cfg(unix)]
fn open_trace(path: &Path, host_reach: bool) -> Result<Fd, String> {
    let path = std::path::absolute(path).map_err(|error| format!("trace path: {error}"))?;
    let parent = path.parent().ok_or("trace path has no parent")?;
    let file = path.file_name().ok_or("trace path has no filename")?;
    let root = trace_anchor(parent, host_reach)?;
    let fd = skein_shell::open_append(root, file.as_encoded_bytes(), 0o600);
    skein_shell::close_startup_fd(root);
    fd.map_err(|error| format!("trace append: {error:?}"))
}

#[cfg(target_os = "linux")]
fn trace_anchor(parent: &Path, host_reach: bool) -> Result<Fd, String> {
    if host_reach {
        // The host grants the trace file, not directory listing on its parent.
        // Resolve the configured parent as for open_root; open_append still
        // resolves the filename beneath the resulting anchor.
        let parent = parent.canonicalize().map_err(|error| format!("trace root: {error}"))?;
        return skein_shell::open_path_root(&parent).map_err(|error| format!("trace root: {error:?}"));
    }
    skein_shell::open_root(parent).map_err(|error| format!("trace root: {error:?}"))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn trace_anchor(parent: &Path, _host_reach: bool) -> Result<Fd, String> {
    skein_shell::open_root(parent).map_err(|error| format!("trace root: {error:?}"))
}

#[cfg(not(unix))]
fn open_trace(path: &std::path::Path, _host_reach: bool) -> Result<Fd, String> {
    Err(format!("the trace at {} is not supplied by the host", path.display()))
}

#[cfg(unix)]
fn open_root(path: &[u8], maximum: u32) -> (Result<Fd, ()>, Box<[u8]>) {
    let host = std::str::from_utf8(path)
        .ok()
        .and_then(|path| std::path::absolute(Path::new(path)).ok())
        .and_then(|path| smith_protocol_translate::host_path(path.as_os_str().as_encoded_bytes(), maximum));
    let Some(host) = host else {
        return (Err(()), Box::new([]));
    };
    let root = match std::str::from_utf8(path) {
        Ok(path) => skein_shell::open_root(Path::new(path)).map_err(|_| ()),
        Err(_) => Err(()),
    };
    (root, host)
}

#[cfg(not(unix))]
fn open_root(_path: &[u8], _maximum: u32) -> (Result<Fd, ()>, Box<[u8]>) {
    (Err(()), Box::new([]))
}

fn prepare(
    mut configuration: config::Configuration,
    resources: &Resources,
    host_reach: bool,
    run_files: RunFiles,
    has_run_files: bool,
) -> Result<PreparedAgent, String> {
    #[cfg(not(unix))]
    validate_hosted(&configuration, resources)?;
    configuration
        .service
        .limits
        .resolve_link(&configuration.profile, &configuration.service.domain.limits)
        .map_err(config::profile_refusal)?;
    prepare_program(&mut configuration.service, resources.programs.as_ref())?;
    let directories = configuration.service.limits.domain.run.directories;
    let root_count = u32::try_from(resources.roots.as_ref().map_or(0, |roots| roots.len()))
        .ok()
        .filter(|count| *count <= directories)
        .ok_or("inherited agent roots exceed the directory limit")?;
    let extra_operations = config::extra_operations(
        &configuration,
        root_count,
        resources.error.is_some(),
        has_run_files,
        resources.programs.as_ref().and_then(|programs| programs.directory).is_some(),
    )
    .ok_or_else(|| derivation_refusal("routes"))?;
    let queue =
        configuration.service.limits.queue.checked_add(extra_operations).ok_or_else(|| derivation_refusal("queue"))?;
    let operations = service::program_operations(&configuration.service)
        .ok_or_else(|| derivation_refusal("program_routes"))?
        .checked_add(extra_operations)
        .ok_or_else(|| derivation_refusal("routes"))?;
    let header_limits = effective_header(&configuration)?;
    let profile = match configuration.profile.name {
        service::profile::Name::Standard => b"standard".as_slice(),
    };
    let header = configuration.trace.as_ref().map(|trace| smith_events::SessionStarted {
        chat: None,
        wall_ms: 0,
        agent: identity(),
        mode: smith_events::Mode::Agent,
        containment: smith_events::Containment::Groups,
        pid: u64::from(resources.pid),
        profile: profile.into(),
        capture: trace.capture.encoded(),
        delivery: trace.delivery.encoded(),
        versions: smith_events::Versions {
            events: smith_events::VERSION,
            channel: smith_channel::KindRule::FORMAT_VERSION,
            charter: smith_charter::Charter::FORMAT_VERSION,
            transcript: smith_transcript::Turn::FORMAT_VERSION,
            chat_store: None,
        },
        limits: header_limits,
    });
    let mut service = service::Service::with_host_places(configuration.service, resources.seed, host_reach, run_files)
        .map_err(|error| format!("agent configuration cannot start: {error:?}"))?;
    #[cfg(unix)]
    let unused_program_root = adopt_program_root(&mut service, resources)?;
    #[cfg(not(unix))]
    let unused_program_root = None;
    service
        .adopt_streams(resources.input, resources.output, resources.signals)
        .map_err(|fd| format!("agent stream {} cannot be adopted", fd.raw()))?;
    if let Some(trace) = configuration.trace {
        let fd = if let Some(fd) = resources.trace { fd } else { open_trace(&trace.path, host_reach)? };
        if let Err(fd) = service.adopt_destination(fd, smith_protocol_events::Destination::Trace, trace.delivery, true)
        {
            #[cfg(unix)]
            if resources.trace.is_none() {
                skein_shell::close_startup_fd(fd);
            }
            return Err(format!("trace descriptor {} cannot be adopted", fd.raw()));
        }
    } else if resources.trace.is_some() {
        return Err("an inherited trace requires a configured destination".into());
    }
    Ok(PreparedAgent { service, header, unused_program_root, operations, queue })
}

impl Host for Agent {
    fn drain(&mut self) {
        if !self.started {
            self.started = true;
            diagnostic(self.errors.as_mut(), "commands run in process groups and are not contained");
            diagnostic(self.errors.as_mut(), "agent started");
        }
        while let Some((owner, fault)) = self.service.pop_program_diagnostic() {
            diagnostic(self.errors.as_mut(), &program_diagnostic_line(owner, fault));
        }
        if self.result.is_some() && !self.reported {
            self.reported = true;
            if let Some(Err(why)) = &self.result {
                diagnostic(self.errors.as_mut(), why);
            }
            match service::last(&self.service) {
                Some(service::Last::Failed { failure, detail }) => {
                    diagnostic(self.errors.as_mut(), &run_failure_line(&failure, &detail));
                }
                Some(service::Last::Quiet | service::Last::Unanswered(_)) | None => {}
            }
        }
    }

    fn iterate(&mut self, now: Time, wall: Wall) {
        while let Some(complete) = self.completions.pop() {
            if complete.op.raw() >= u64::MAX.saturating_sub(u64::from(self.operations)) {
                assert!(complete.result.is_ok(), "inherited descriptor closes");
                self.closing = self.closing.checked_sub(1).expect("submitted inherited close");
            } else {
                self.service.completions().push(complete);
            }
        }
        if self.result.is_some() {
            return;
        }
        if let Some(mut header) = self.header.take() {
            header.wall_ms = wall.as_nanos() / 1_000_000;
            self.service.start_session(now, header);
        }
        service::iterate(&mut self.service, now, wall);
        #[cfg(unix)]
        if let Some(dumps) = &mut self.dumps {
            while let Some(dump) = self.service.pop_dump() {
                dumps.write(dump, self.errors.as_mut());
            }
        }
        while let Some(given_up) = self.service.pop_given_up() {
            diagnostic(self.errors.as_mut(), &given_up_line(given_up));
        }
        if let Some(overflow) = self.service.pop_accounting_overflow() {
            let line = match overflow {
                smith_domain::run::Overflow::Spend => "run accounting failed: spend overflow",
                smith_domain::run::Overflow::Usage => {
                    "run accounting failed: usage overflow; overflowing reported totals are unavailable"
                }
            };
            diagnostic(self.errors.as_mut(), line);
        }
        if self.service.pop_usage_unread() {
            diagnostic(self.errors.as_mut(), "process resource usage is unavailable");
        }
        while let Some(path) = self.service.root_to_open() {
            let (root, host) = match &mut self.roots {
                Some(roots) => {
                    let Some(host) = smith_protocol_translate::host_path(path, self.service.host_path_bytes()) else {
                        self.service.root_opened(Err(()), Box::new([]));
                        continue;
                    };
                    (roots.next().ok_or(()), host)
                }
                None => open_root(path, self.service.host_path_bytes()),
            };
            self.service.root_opened(root, host);
        }
        if let Some(answered) = service::done(&self.service) {
            self.finish(answered);
            while let Some(fd) = self.roots.as_mut().and_then(Iterator::next) {
                self.close(fd);
            }
            if let Some(fd) = self.run_files_root.take() {
                self.close(fd);
            }
            if let Some(fd) = self.error.take() {
                self.close(fd);
            }
        }
        while let Some(submission) = self.service.submissions().pop() {
            self.submissions.push(submission);
        }
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }

    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }

    fn work_pending(&self, now: Time) -> bool {
        (self.result.is_none() && service::work_pending(&self.service, now))
            || !self.completions.is_empty()
            || !self.submissions.is_empty()
    }

    fn next_mechanism_deadline(&self) -> Option<Time> {
        if self.result.is_none() { service::next_deadline(&self.service) } else { None }
    }

    fn next_policy_deadline(&self) -> Option<Time> {
        if self.result.is_none() { service::next_policy_deadline(&self.service) } else { None }
    }

    fn is_empty(&self) -> bool {
        self.result.is_some() && self.closing == 0 && self.completions.is_empty() && self.submissions.is_empty()
    }

    fn exit(&self) -> Option<Exit> {
        self.result().map(|result| Exit::Code(u8::from(result.is_err())))
    }

    fn operations(&self) -> u32 {
        self.operations
    }
}

#[cfg(unix)]
fn read_decoded(path: &Path, errors: &mut dyn Write) -> Result<config::Decoded, String> {
    config::read_decoded(path).inspect_err(|why| diagnostic(errors, why))
}

#[cfg(unix)]
fn read_configuration(path: &Path, errors: &mut dyn Write) -> Result<config::Configuration, String> {
    read_decoded(path, errors)?
        .resolve(errors)
        .map_err(config::ConfigurationRefusal::detail)
        .inspect_err(|why| diagnostic(errors, why))
}

/// The operator's line for one destination IO gave up, naming it and why in
/// IO's terms; every shell prints it once per destination (smith/docs/design/protocol/events.md,
/// section 5.2).
#[must_use]
pub fn given_up_line(given_up: smith_protocol_events::GivenUp) -> String {
    let name = match given_up.destination {
        smith_protocol_events::Destination::Trace => "trace file",
        smith_protocol_events::Destination::Output => "standard output events",
    };
    let why = match given_up.why {
        smith_protocol_events::Why::Behind => "it stayed behind past the write deadline",
        smith_protocol_events::Why::ReaderGone => "its reader went away",
        smith_protocol_events::Why::WriteFailed => "a write failed",
    };
    format!("event destination {name} was given up: {why}; later records count as lost")
}

fn program_diagnostic_line(owner: Token, fault: smith_domain::run::Fault) -> String {
    let (name, exit, detail) = match fault {
        smith_domain::run::Fault::Program { name, exit, detail } => (name, exit, detail),
        smith_domain::run::Fault::Untooled { name, detail } => (name, None, detail),
        smith_domain::run::Fault::Completion { .. }
        | smith_domain::run::Fault::Unauthorized { .. }
        | smith_domain::run::Fault::Limited { .. }
        | smith_domain::run::Fault::Refused { .. }
        | smith_domain::run::Fault::Provider
        | smith_domain::run::Fault::Declined
        | smith_domain::run::Fault::Truncated
        | smith_domain::run::Fault::Malformed => unreachable!("the operator program drain retains only program faults"),
    };
    let exit = match exit {
        Some(exit) => exit.to_string(),
        None => String::from("unknown"),
    };
    format!(
        "program {} owner={} exit={exit}: {}",
        String::from_utf8_lossy(&name).escape_debug(),
        owner.raw(),
        String::from_utf8_lossy(&detail).escape_debug(),
    )
}

fn run_failure_line(failure: &smith_events::AnswerFailure, detail: &[u8]) -> String {
    let words = smith_events::words(failure, None, None);
    let mut line = format!("run failed: {}", String::from_utf8(words.into_vec()).expect("operator words are UTF-8"));
    let detail = smith_events::clip(detail);
    if !detail.is_empty() {
        line.push_str(": ");
        line.push_str(core::str::from_utf8(detail).expect("clipped detail is UTF-8"));
    }
    line
}

pub(super) fn diagnostic(errors: &mut dyn Write, line: &str) {
    // Diagnostics are best effort, as trace records are; a broken operator
    // output cannot prevent the channel's answer or its lower settlement.
    drop(writeln!(errors, "smith: {line}"));
}

/// Why the agent failed before opening its channel.
#[cfg(unix)]
#[derive(Debug)]
pub enum StartupError {
    /// The kernel refused to open for the configured agent.
    Kernel(OpenError),
    /// Another startup step failed, with its operator diagnostic.
    Other(String),
}

#[cfg(unix)]
impl From<String> for StartupError {
    fn from(why: String) -> Self {
        Self::Other(why)
    }
}

#[cfg(unix)]
impl std::fmt::Display for StartupError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kernel(why) => write!(out, "agent kernel cannot open: {why}"),
            Self::Other(why) => out.write_str(why),
        }
    }
}

/// Map an agent command's settled status or startup refusal to its process exit code.
#[cfg(unix)]
#[must_use]
pub fn command_exit(result: &Result<Exit, StartupError>) -> u8 {
    match result {
        Ok(Exit::Code(code)) => *code,
        Err(StartupError::Kernel(OpenError::Setup(libc::ENOMEM))) => smith_host_domain::process::NO_ROOM_EXIT,
        Ok(Exit::Signal(_)) | Err(StartupError::Kernel(_) | StartupError::Other(_)) => 1,
    }
}

/// Run the shipped agent command with its kernel, clock and startup resources.
#[cfg(unix)]
pub fn run(path: &Path, mut errors: Box<dyn Write>) -> Result<Exit, StartupError> {
    let decoded = read_decoded(path, errors.as_mut())?;
    run_decoded(decoded, errors)
}

/// Run a decoded agent configuration with its kernel, clock and startup resources.
#[cfg(unix)]
pub fn run_decoded(decoded: config::Decoded, errors: Box<dyn Write>) -> Result<Exit, StartupError> {
    run_configured(decoded, None, errors)
}

/// Runs decoded startup with private request captures.
#[cfg(unix)]
pub fn run_dumping(
    decoded: config::Decoded,
    dumps: crate::dump::Dumps,
    errors: Box<dyn Write>,
) -> Result<Exit, StartupError> {
    run_configured(decoded, Some(dumps), errors)
}

#[cfg(unix)]
fn run_configured(
    decoded: config::Decoded,
    dumps: Option<crate::dump::Dumps>,
    mut errors: Box<dyn Write>,
) -> Result<Exit, StartupError> {
    let signals = skein_shell::open_termination_signals()
        .map_err(|errno| format!("termination signals cannot open (errno {errno})"))
        .inspect_err(|why| diagnostic(errors.as_mut(), why))?;
    let mut configuration = decoded
        .resolve(errors.as_mut())
        .map_err(config::ConfigurationRefusal::detail)
        .inspect_err(|why| diagnostic(errors.as_mut(), why))?;
    let places = configuration
        .apply_host_environment(std::env::vars_os().map(|(name, value)| smith_protocol_machine::Variable {
            name: name.into_encoded_bytes().into(),
            value: value.into_encoded_bytes().into(),
        }))
        .map_err(config::ConfigurationRefusal::detail)
        .inspect_err(|why| diagnostic(errors.as_mut(), why))?;
    let seed = skein_shell::seed()
        .map_err(|errno| format!("kernel seed failed (errno {errno})"))
        .inspect_err(|why| diagnostic(errors.as_mut(), why))?;
    let programs = match configuration.program.as_ref() {
        Some(program) => Some(open_program(program, places.reach, places.program_files.is_some(), errors.as_mut())?),
        None => None,
    };
    if let Some(program) = &mut configuration.service.program {
        #[cfg(target_os = "linux")]
        {
            program.parent = Some(std::process::id());
        }
        #[cfg(not(target_os = "linux"))]
        {
            program.parent = None;
        }
    }
    let run_files = if programs.is_some() {
        match places.program_files {
            Some(path) => open_run_files(path),
            None if places.reach => RunFiles::Unavailable,
            None => RunFiles::Programs,
        }
    } else {
        RunFiles::Programs
    };
    let mut agent = Agent::with_host_places(
        configuration,
        Resources {
            input: Fd::new(0),
            output: Fd::new(1),
            signals,
            seed,
            pid: skein_shell::process_id(),
            trace: None,
            error: None,
            roots: None,
            programs,
        },
        places.reach,
        run_files,
        errors,
    )?;
    if let Some(dumps) = dumps {
        agent.dump_to(dumps);
    }
    let mut kernel = Kernel::open(KernelConfig { operations: agent.operations() })
        .map_err(StartupError::Kernel)
        .inspect_err(|why| diagnostic(agent.errors.as_mut(), &why.to_string()))?;
    Ok(drive(&mut kernel, &Clock::new(), &mut agent))
}

#[cfg(unix)]
fn open_run_files(path: Box<[u8]>) -> RunFiles {
    let directory = Path::new(OsStr::from_bytes(&path));
    if directory.is_absolute()
        && crate::program::private_directory(directory).ok() == Some(true)
        && let Ok(root) = skein_shell::open_root(directory)
    {
        return RunFiles::Host { path, root };
    }
    RunFiles::Unavailable
}

#[cfg(unix)]
fn open_program(
    program: &config::Program,
    host_reach: bool,
    has_source: bool,
    errors: &mut dyn Write,
) -> Result<ProgramResources, String> {
    open_program_with(
        program,
        errors,
        || {
            let relay = std::env::current_exe().map_err(|error| format!("program relay: {error}"))?;
            let entropy = skein_shell::crypto_seed().map_err(|error| format!("program entropy: {error}"))?;
            Ok((relay, entropy))
        },
        |directory| {
            if host_reach && !has_source {
                return Ok(false);
            }
            crate::program::private_directory(directory)
        },
        |directory| {
            // A reached program may open its own source beneath this anchor,
            // not list the other sources in the programs directory.
            #[cfg(target_os = "linux")]
            if host_reach {
                return skein_shell::open_path_root(directory);
            }
            skein_shell::open_root(directory)
        },
    )
}

#[cfg(unix)]
pub(super) fn open_program_with(
    program: &config::Program,
    errors: &mut dyn Write,
    relay: impl FnOnce() -> Result<(std::path::PathBuf, Secret), String>,
    check_directory: impl FnOnce(&Path) -> Result<bool, crate::program::Refusal>,
    open_directory: impl FnOnce(&Path) -> Result<Fd, i32>,
) -> Result<ProgramResources, String> {
    let opened = (|| {
        let (relay, entropy) = relay()?;
        let directory = if check_directory(&program.directory).map_err(|error| error.to_string())? {
            Some(open_directory(&program.directory).map_err(|error| format!("programs root: {error:?}"))?)
        } else {
            None
        };
        Ok(ProgramResources { relay, entropy, directory })
    })();
    opened.inspect_err(|why: &String| diagnostic(errors, why))
}

fn derivation_refusal(field: &'static str) -> String {
    config::profile_refusal(Refusal::Derived { limit: LimitName::deployment(Layer::Service, field) })
}

/// The shipped agent identity, shared with the product's event header.
#[must_use]
pub fn identity() -> smith_events::Agent {
    smith_events::Agent { name: b"smith".as_slice().into(), version: env!("CARGO_PKG_VERSION").as_bytes().into() }
}

#[cfg(test)]
mod tests {
    use super::given_up_line;
    use smith_protocol_events::{Destination, GivenUp, Why};

    #[cfg(unix)]
    #[test]
    fn only_a_kernel_setup_without_memory_exits_temporarily() {
        use super::{OpenError, StartupError, command_exit};

        for (error, code) in
            [(OpenError::Setup(libc::ENOMEM), 75), (OpenError::Setup(libc::EPERM), 1), (OpenError::NoOperations, 1)]
        {
            assert_eq!(command_exit(&Err(StartupError::Kernel(error))), code, "{error}");
        }
        let scratch = skein_scratch::Scratch::new("missing-agent-document");
        let result = super::run(&scratch.path().join("absent.json"), Box::new(std::io::sink()));
        assert!(matches!(&result, Err(StartupError::Other(why)) if why.contains("file absent")));
        assert_eq!(command_exit(&result), 1);
    }

    #[test]
    fn operator_stderr_names_a_refused_completion_without_capture() {
        use smith_domain::{Below, Event, run};
        use smith_protocol_llm::{Error, refusal};
        let Event::Below(Below::Failed { detail, report, .. }) = refusal(
            skein_lib::Token::new(7),
            Error::from_client(skein_llm::Error::Unsupported { cause: skein_llm::Unsupported::Effort }),
            128,
        ) else {
            panic!("refused completion");
        };
        let failure = smith_protocol_events::failure_record(
            run::RunFailure::Model(run::Fault::Completion {
                failure: run::CompletionFailure::Invalid,
                evidence: run::CompletionEvidence::Unsent,
                model: 0,
                attempts: 1,
                report: run::Report {
                    status: report.status,
                    code: report.code,
                    request: report.request,
                    field: report.field,
                },
            }),
            skein_lib::Time::ZERO,
        );
        let mut stderr = Vec::new();
        super::diagnostic(&mut stderr, &super::run_failure_line(&failure, &detail));
        assert_eq!(stderr, b"smith: run failed: invalid: refused before sending: effort\n");
    }

    #[test]
    fn program_lines_keep_correlation_and_escape_operator_detail() {
        for (exit, word) in [(Some(73), "73"), (None, "unknown")] {
            let fault = smith_domain::run::Fault::Program {
                name: b"claude_code".as_slice().into(),
                exit,
                detail: b"first\nlast stderr\x1b[31m\xff".as_slice().into(),
            };
            let line = super::program_diagnostic_line(skein_lib::Token::new(19), fault);
            assert_eq!(line, format!("program claude_code owner=19 exit={word}: first\\nlast stderr\\u{{1b}}[31m�"));
        }
    }

    #[test]
    fn the_given_up_line_names_the_destination_and_why() {
        let cases = [
            (
                Destination::Trace,
                Why::WriteFailed,
                "event destination trace file was given up: a write failed; later records count as lost",
            ),
            (
                Destination::Trace,
                Why::Behind,
                "event destination trace file was given up: it stayed behind past the write deadline; \
                 later records count as lost",
            ),
            (
                Destination::Output,
                Why::ReaderGone,
                "event destination standard output events was given up: its reader went away; \
                 later records count as lost",
            ),
        ];
        for (destination, why, line) in cases {
            assert_eq!(given_up_line(GivenUp { destination, why }), line);
        }
    }
}
