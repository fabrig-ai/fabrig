//! One worker root and its channels, with values below the domain (jig's
//! protocol/service.md, 6).
pub(crate) mod credentials;
mod diagnostics;
mod jobs;
mod program_walk;
mod reach;
mod run_files;
pub use reach::{ProgramReach, ReachRuntime};
mod start_hooks;
#[path = "worker/testing.rs"]
pub(crate) mod testing;
#[cfg(test)]
#[path = "tests/worker_jobs.rs"]
mod tests;
pub mod translate;
use crate::worker_alone::SpawnReach;
use crate::worker_job_ending::JobEnding;
use crate::{
    identities::IdentityTable,
    settings::{Agent, Files},
    worker_route, worker_settings,
};
use alloc::boxed::Box;
use credentials::{Scheme, Table, Value};
use jig_domain_host as hub;
use jig_domain_link::SourceName;
use jig_protocol_config::{Problems, What};
use jig_protocol_worker_link as link;
use skein_channel::{Lower, LowerEvent};
use skein_io::{self as io, kernel::Fd};
use skein_lib::{Decimal, Env, List, Map, Queue, Time, Token, Wall, Writer, stream};
use smith_host_domain as smith;
use smith_host_protocol as host;
use temper_worker_domain as root;
use worker_settings::problem;

/// The worker's root directory and pinned agent, prepared by the shell
/// (domain/worker/agent-processes.md, 1).
#[derive(Debug)]
pub struct WorkerRuntime {
    pub root: Fd,
    pub path: Box<[u8]>,
    pub agent: jig_protocol_config::Agent,
    /// Stock fence preflight, or the reason this worker can only serve unconfined attempts.
    pub reach: Result<ReachRuntime, Box<[u8]>>,
}
fn fence_detail(why: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b"this worker cannot enforce the confinement fence: ", why])
}

fn prepare_fence(
    prepared: Result<ReachRuntime, Box<[u8]>>,
    root: &mut root::Domain,
    notes: &mut Queue<crate::worker_alone::Note>,
) -> Option<ReachRuntime> {
    match prepared {
        Ok(reach) => Some(reach),
        Err(why) => {
            root.refuse_without_fence(fence_detail(&why));
            notes.push(crate::worker_alone::Note::FenceUnavailable { why });
            None
        }
    }
}

/// Ring sizes and the user's soft limit, read by the shell at startup
/// (temper/docs/design/domain/worker/agent-processes.md, 1).
#[derive(Debug)]
pub struct Memlock {
    pub limit_bytes: u64,
    pub own_ring_bytes: u64,
    pub agent_ring_bytes: u64,
}

fn memlock_note(budget: Option<Memlock>, slots: u32) -> Option<crate::worker_alone::Note> {
    let budget = budget?;
    let agents = budget.limit_bytes.saturating_sub(budget.own_ring_bytes).checked_div(budget.agent_ring_bytes)?;
    if agents >= u64::from(slots) {
        return None;
    }
    let limit_kib = budget.limit_bytes.checked_div(1024).expect("nonzero KiB divisor");
    Some(crate::worker_alone::Note::Memlock { limit_kib, agents, slots })
}

/// The filesystem's absolute path envelope, including the worker root.
pub(crate) const WORKER_PATH_BYTES: usize = 4096;
/// smith-host-protocol's `Process::new` caps `channel_below` at 16 entries.
const PROCESS_CHANNEL_REQUESTS: u32 = 16;
const HOOK_CONFIG_READER: &[u8] = b"temper-worker";
#[derive(Debug)]
pub struct Worker {
    pub(super) root: root::Domain,
    pub(crate) env: Env<root::Limits>,
    pub(crate) git: crate::worker_git::Git,
    jobs: jobs::Jobs,
    agent: Agent,
    sources: crate::program_sources::Component,
    source_files: crate::program_sources::FileStage,
    start_hooks: start_hooks::Reader,
    reach: Option<ReachRuntime>,
    program_walks: program_walk::Walks,
    run_files: run_files::Files,
    operations: u32,
    link: link::Component,
    figures: Option<jig_protocol_worker_wire::Figures>,
    last_figures: Option<jig_protocol_worker_wire::Figures>,
    grace: skein_lib::Duration,
    link_out: Queue<link::Request>,
    out: Queue<root::Request>,
    pub(crate) events: Queue<root::Event>,
    /// What the link brought from the engine, in its order, until the
    /// root takes it or holds it at the watermark.
    pub(crate) engine: Queue<root::Event>,
    /// The engine's new work that waits at the watermark, and the records
    /// behind it that may not pass it (W5), in their order
    /// (`domain/worker/README.md`, 3.1; skein's `programming-model.md`, 7.1, 7.2).
    pub(crate) held: Queue<root::Event>,
    process_events: Queue<host::ProcessEvent>,
    processes: Map<Token, host::Process>,
    owners: Map<Token, Token>,
    entities: Map<Token, Token>,
    retired: List<Token>,
    pub(crate) values: Table,
    pub(crate) identities: IdentityTable,
    pub(crate) undecodable_values: u64,
    payload: temper_protocol_worker_wire::v1::Limits,
    pub(super) io: Queue<io::Request>,
    name: Box<[u8]>,
    connection: Connection,
    notes: Queue<crate::worker_alone::Note>,
    start_memlock: Option<Memlock>,
    socket: Option<Token>,
    prefix: u64,
    next: u64,
    program: Box<[u8]>,
    configuration: Box<[u8]>,
    arguments: Box<[Box<[u8]>]>,
    environment: Box<[Box<[u8]>]>,
    agents_environment: Box<[Box<[u8]>]>,
    directory: Option<Fd>,
    path: Box<[u8]>,
    root_close: Option<Token>,
    pub(super) submitted: Queue<io::kernel::Submit>,
    pub(super) started: bool,
    closed: bool,
    stopping: bool,
    pub(super) aborted: Option<()>,
}
// Socket workers own their endpoint and service ending (protocol/cluster.md).
#[derive(Debug)]
enum Connection {
    InProcess(io::Name),
    Socket(Box<Remote>),
}
#[derive(Debug)]
struct Remote {
    address: core::net::SocketAddr,
    end: Option<crate::worker_alone::End>,
    hello_pending: bool,
    linked: bool,
    loss_pending: bool,
    last_refusal: Option<(core::net::SocketAddr, crate::Refusal)>,
}
/// The worker names itself within the hub's wire bound, keeping the head
/// (temper/docs/design/domain/worker/checkouts-prepare.md, 12.3).
fn hosted_detail(name: &[u8], detail: &[u8], bound: u32) -> Box<[u8]> {
    let size = name.len().saturating_add(detail.len()).saturating_add(7);
    let mut text = Writer::new(size.min(usize::try_from(bound).expect("u32 detail bound")));
    for part in [b"host ".as_slice(), name, b": ", detail] {
        let keep = part.len().min(text.room());
        text.put(part.get(..keep).expect("bounded detail head")).expect("detail fits remaining room");
    }
    text.finish()
}
impl Worker {
    pub fn new(
        settings: &crate::settings::Worker,
        agent: &Agent,
        limits: &worker_settings::Limits,
        files: &Files,
        runtime: WorkerRuntime,
        seed: u64,
        schemas: &[skein_codec::schema::Schema],
    ) -> Result<Self, Problems> {
        if runtime.path.len() > WORKER_PATH_BYTES {
            return Err(problem(b"root", What::Bound));
        }
        let prepared = worker_settings::prepare(settings, agent, limits, schemas)?;
        Self::prepared(settings, agent, limits, files, runtime, seed, prepared)
    }

    /// Constructs the worker from its checked bounds and channel table (protocol/wires.md, 4).
    #[expect(clippy::too_many_lines, reason = "assemble the worker from one checked startup handover")]
    pub fn prepared(
        settings: &crate::settings::Worker,
        agent: &Agent,
        limits: &worker_settings::Limits,
        files: &Files,
        runtime: WorkerRuntime,
        seed: u64,
        prepared: worker_settings::Prepared,
    ) -> Result<Self, Problems> {
        if runtime.path.len() > WORKER_PATH_BYTES {
            return Err(problem(b"root", What::Bound));
        }
        let config = &settings.jig;
        let config_limits = config.limits.as_ref().expect("checked worker limits");
        let secret = files.contents(&config.secret).ok_or(problem(b"secret", What::Unreadable))?;
        let bytes = secret.strip_suffix(b"\n").unwrap_or(secret);
        if bytes.len() > usize::try_from(config_limits.link.secret).expect("secret bound") {
            return Err(problem(b"secret", What::Bound));
        }
        let wires = prepared.wires;
        let credential = worker_settings::credential(settings, secret, wires.application);
        let link = link::Component::with_schema(&prepared.link, wires.jig, credential, seed, prepared.schema)
            .or(Err(problem(b"limits", What::Bound)))?;
        let slots = config.slots;
        let git = crate::worker_git::Git::new(settings, limits, &runtime.path, runtime.root, seed)?;
        let mut root = worker_root(&prepared.root);
        let mut notes = Queue::uncapped();
        let reach = prepare_fence(runtime.reach, &mut root, &mut notes);
        let operations =
            worker_settings::operations(git.component.limits(), slots).ok_or(problem(b"limits", What::Bound))?;
        Ok(Self {
            grace: prepared.link.grace,
            git,
            jobs: jobs::Jobs::new(slots),
            sources: crate::program_sources::Component::new(config_limits.hub.detail_bytes),
            root,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: prepared.root },
            agent: Agent {
                run_limits: agent.run_limits,
                tool_payload: agent.tool_payload,
                programs: agent.programs.clone(),
                endpoints: agent.endpoints.clone(),
                limits: agent.limits,
                bounds: agent.bounds.clone(),
                host_limits: agent.host_limits,
            },
            source_files: crate::program_sources::FileStage::new(crate::tokens::worker(0).expect("worker prefix")),
            start_hooks: start_hooks::Reader::new(slots),
            reach,
            program_walks: program_walk::Walks::new(slots),
            run_files: run_files::Files::new(slots, seed),
            operations,
            link,
            figures: None,
            last_figures: None,
            link_out: Queue::uncapped(),
            out: Queue::uncapped(),
            events: Queue::uncapped(),
            engine: Queue::uncapped(),
            held: Queue::with_capacity(
                jig_protocol_worker_wire::sizes::engine_cap(&prepared.link.sizes, prepared.link.room)
                    .ok_or(problem(b"limits", What::Bound))?
                    .frames
                    .checked_add(3)
                    .ok_or(problem(b"limits", What::Bound))?,
            ),
            process_events: Queue::uncapped(),
            processes: Map::with_capacity(slots),
            owners: Map::with_capacity(slots),
            entities: Map::with_capacity(slots.checked_mul(4).expect("process entities")),
            retired: List::with_capacity(slots),
            values: Table::new(
                config_limits.core.accounts.accounts.checked_add(1).expect("account slots"),
                worker_settings::credential_bytes(config_limits.token),
            ),
            identities: IdentityTable::new(limits.peer.forges),
            undecodable_values: 0,
            payload: prepared.payload,
            io: Queue::uncapped(),
            name: config.name.clone(),
            connection: match prepared.address {
                io::Addr::InProcess(name) => Connection::InProcess(name),
                io::Addr::Ip(address) => Connection::Socket(Box::new(Remote {
                    address,
                    end: None,
                    hello_pending: false,
                    linked: false,
                    loss_pending: false,
                    last_refusal: None,
                })),
            },
            notes,
            start_memlock: None,
            socket: None,
            prefix: prepared.prefix,
            next: 2,
            program: runtime.agent.program,
            configuration: runtime.agent.configuration,
            arguments: runtime.agent.arguments,
            environment: Box::default(),
            agents_environment: prepared.agents_environment,
            directory: Some(runtime.root),
            path: runtime.path,
            root_close: None,
            submitted: Queue::with_capacity(operations),
            started: false,
            closed: false,
            stopping: false,
            aborted: None,
        })
    }
    /// Supply the shell's advisory ring budget before admitting work.
    pub fn start_memlock(&mut self, budget: Option<Memlock>) {
        assert!(!self.started, "memlock is read only at startup");
        self.start_memlock = budget;
    }

    /// The shell probes only after the stock paths and roots have been prepared.
    #[must_use]
    pub fn reach_prepared(&self) -> bool {
        self.reach.is_some() && !self.root.fence_unavailable()
    }

    /// Install the startup probe's failure before the service receives assignments.
    #[expect(clippy::disallowed_macros, reason = "the refusal carries the kernel’s diagnostic words")]
    pub fn restrict_failed(&mut self, why: io::kernel::Unenforced) {
        assert!(!self.started && self.reach_prepared(), "only a prepared fence is probed at startup");
        self.fence_unavailable(alloc::format!("{why}").into_bytes().into_boxed_slice());
    }

    fn fence_unavailable(&mut self, why: Box<[u8]>) {
        self.root.refuse_without_fence(fence_detail(&why));
        self.notes.push(crate::worker_alone::Note::FenceUnavailable { why });
    }

    pub fn built_from(&mut self, figures: jig_protocol_worker_wire::Figures) {
        self.figures = Some(figures);
        self.last_figures = None;
    }

    /// Take only the live part, or none of it (configuration/figures.md, 3.2).
    fn hear_figures(&mut self, heard: jig_protocol_worker_wire::Figures) {
        use crate::{figures, worker_alone::Note};
        let Some(in_force) = &self.figures else { return };
        if &heard == self.last_figures.as_ref().unwrap_or(in_force) {
            return;
        }
        let plan = figures::plan(in_force, &heard, &self.env.limits, self.git.component.limits());
        self.last_figures = Some(heard);
        match plan.live {
            Ok(Some(take)) => {
                // The link checks before mutating its timers. Git's check was
                // done on the copy; its construction bounds have not moved.
                if let Some(timers) = take.timers
                    && !self.link.retime(timers)
                {
                    self.notes.push(Note::FiguresRefused { problem: figures::bound_line() });
                } else {
                    assert!(self.git.component.take_limits(&take.git), "checked live git bounds");
                    self.env.limits = take.root;
                    self.figures = Some(take.figures);
                    self.notes.push(Note::FiguresTaken { figures: take.names.into_boxed() });
                }
            }
            Ok(None) => {}
            Err(problem) => self.notes.push(Note::FiguresRefused { problem }),
        }
        if !plan.waiting.is_empty() {
            self.notes.push(Note::FiguresWaiting { figures: plan.waiting.into_boxed() });
        }
    }
    /// Give each agent the dump directory (temper/docs/design/draft/dogfood-hacks.md, 2.13).
    pub fn dump_llm(&mut self, directory: &[u8]) {
        self.environment = Box::new([skein_lib::bytes::concat(&[b"TEMPER_INTERNAL_DUMP_LLM=", directory])]);
    }

    pub fn configure_program_sources(
        &mut self,
        resources: crate::program_sources::Resources,
    ) -> Result<(), crate::program_sources::Resources> {
        self.sources.configure(resources)
    }
    #[must_use]
    pub fn stopping(&self) -> bool {
        self.stopping
    }
    pub(crate) fn end(&self) -> Option<&crate::worker_alone::End> {
        match &self.connection {
            Connection::Socket(remote) => remote.end.as_ref(),
            Connection::InProcess(_) => None,
        }
    }
    pub(crate) fn set_end(&mut self, end: crate::worker_alone::End) {
        let Connection::Socket(remote) = &mut self.connection else { unreachable!("worker alone has a socket") };
        remote.end = Some(end);
    }
    pub fn notes(&mut self) -> &mut Queue<crate::worker_alone::Note> {
        &mut self.notes
    }
    pub(super) fn set_local_places(&mut self, places: u32) {
        self.root.set_local_places(places, &self.env, &mut self.out);
        self.drain_root();
    }

    /// Offer a domain entrance and dispatch its hand-outs in order.
    pub fn offer(&mut self, event: root::Event) {
        self.step(event);
    }
    /// Take the component's routed domain entrances.
    pub fn events(&mut self) -> &mut Queue<root::Event> {
        &mut self.events
    }
    /// Whether the git component's start has completed successfully.
    #[must_use]
    pub const fn git_ready(&self) -> bool {
        self.git.ready
    }
    /// The link's ordered entrances awaiting the worker root.
    pub fn engine_events(&mut self) -> &mut Queue<root::Event> {
        &mut self.engine
    }
    /// The domain owner of an io process request.
    #[must_use]
    pub fn process_owner(&self, owner: Token) -> Option<Token> {
        self.owners.get(&owner).copied()
    }
    /// The worker domain, inspected without exposing component fields.
    #[must_use]
    pub const fn domain(&self) -> &root::Domain {
        &self.root
    }
    /// One process: the engine has drained, so cancel at once, git closed first.
    pub fn stop(&mut self) {
        self.shutdown(false);
    }
    /// A worker alone keeps git open for its runs' terminal saves and pushes.
    pub fn drain(&mut self) {
        self.shutdown(true);
    }
    fn shutdown(&mut self, drain: bool) {
        if !self.stopping {
            self.stopping = true;
            if !drain {
                self.git_request(temper_worker_protocol_git::Request::Shutdown);
            }
            self.events.push(root::Event::Shutdown { drain });
        }
    }
    /// Whether every agent process the worker spawned has closed, one still
    /// spawning among them (protocol/service-process.md, section 1).
    #[must_use]
    pub fn agents_ended(&self) -> bool {
        self.processes.is_empty() && self.program_walks.idle() && self.run_files.idle()
    }
    /// End immediately, dropping domain work and aborting every owned IO entity.
    pub fn abort(&mut self) {
        if self.aborted.is_some() {
            return;
        }
        self.aborted = Some(());
        self.stopping = true;
        self.jobs_fire(self.env.now, true);
        self.git.component.abort(&mut self.git.out);
        self.git_drain();
        for _ in 0..self.events.len() {
            let _event = self.events.pop();
        }
        for _ in 0..self.engine.len() {
            let _event = self.engine.pop();
        }
        for _ in 0..self.held.len() {
            let _event = self.held.pop();
        }
        for _ in 0..self.out.len() {
            let _request = self.out.pop();
        }
        self.link_down(self.env.now, link::Event::Abort);
        if let Some(at) = self.sources.next_deadline() {
            let settled = self.sources.fire(at, &mut self.io);
            self.answered(settled);
        }
        for (entity, _) in &self.entities {
            self.io.push(io::Request::Abort { entity: *entity });
        }
    }
    #[must_use]
    pub fn accepts(&self, event: &io::Event) -> bool {
        if let Some(owner) = event.owner()
            && self.jobs.accepts(owner)
        {
            return true;
        }
        if self.git.component.accepts(event) {
            return true;
        }
        match event.owner() {
            Some(owner) => {
                self.sources.owns(owner)
                    || owner == Token::new(self.prefix)
                    || self.owners.get(&owner).is_some()
                    || self.entities.get(&owner).is_some()
            }
            None => false,
        }
    }
    /// Entries waiting between the worker's components. The engine entrance
    /// and capped held queue are excluded so new work cannot hold itself at the watermark.
    fn backlog(&self) -> u32 {
        self.events
            .len()
            .saturating_add(self.out.len())
            .saturating_add(self.process_events.len())
            .saturating_add(self.io.len())
            .saturating_add(self.root.backlog())
    }
    /// Retry held work first, then take the engine's answers past it (W5).
    fn take_engine(&mut self) {
        for _ in 0..self.held.len().min(self.env.limits.watermark) {
            let Some(event) = self.held.iter().next() else { break };
            if root::is_new_work(event) && !root::admits(&self.env.limits, self.backlog()) {
                break;
            }
            let event = self.held.pop().expect("held head inspected");
            self.step(event);
        }
        for _ in 0..self.engine.len().min(self.env.limits.watermark) {
            let Some(event) = self.engine.iter().next() else { break };
            if self.held.room() == 0 && !root::passes(event) {
                break;
            }
            let hold = if self.held.is_empty() {
                root::is_new_work(event) && !root::admits(&self.env.limits, self.backlog())
            } else {
                !root::passes(event)
            };
            let event = self.engine.pop().expect("engine head inspected");
            if hold {
                self.held.push(event);
            } else {
                self.step(event);
            }
        }
    }
    pub fn up(&mut self, now: Time, event: io::Event) {
        self.up_at(now, self.env.wall, event);
    }

    pub(crate) fn up_at(&mut self, now: Time, wall: Wall, mut event: io::Event) {
        if let Some(owner) = event.owner()
            && self.jobs.accepts(owner)
        {
            self.job_up((now, wall), event);
            return;
        }
        if self.git.component.accepts(&event) {
            self.git.component.up(now, event, &mut self.git.out);
            self.git_drain();
            return;
        }
        let owner = event.owner().expect("routed owner");
        if self.sources.owns(owner) {
            let settled = self.sources.from_io(event, &mut self.io);
            self.answered(settled);
            return;
        }
        if owner == Token::new(self.prefix) {
            match event {
                io::Event::Connecting { socket, .. } => {
                    self.socket = Some(socket);
                    if self.aborted.is_some() {
                        self.io.push(io::Request::Abort { entity: socket });
                    }
                }
                io::Event::Connected { .. } => {
                    self.link_down(now, link::Event::Dialled { connection: Token::new(self.prefix) });
                }
                io::Event::Failed { .. } => self.link_down(now, link::Event::Unreachable),
                io::Event::Stream { up, .. } => self.link_down(
                    now,
                    link::Event::Lower { connection: Token::new(self.prefix), event: LowerEvent::Read(up) },
                ),
                io::Event::Output { up, .. } => self.link_down(
                    now,
                    link::Event::Lower { connection: Token::new(self.prefix), event: LowerEvent::Write(up) },
                ),
                io::Event::Closed { .. } => {
                    self.socket = None;
                    self.link_down(now, link::Event::Gone { connection: Token::new(self.prefix) });
                }
                io::Event::Listening { .. }
                | io::Event::Accepted { .. }
                | io::Event::Spawned { .. }
                | io::Event::Exited { .. }
                | io::Event::ChildUsage { .. }
                | io::Event::Usage { .. }
                | io::Event::Window { .. }
                | io::Event::Resized
                | io::Event::Shutdown { .. } => {}
            }
        } else {
            let agent = match self.owners.get(&owner) {
                Some(agent) => *agent,
                None => *self.entities.get(&owner).expect("owned pipe"),
            };
            if let io::Event::Failed { error: io::Error::Reach(why), .. } = &event {
                self.fence_spawn_failed(owner, agent, *why);
            }
            if let io::Event::Spawned { child, pipes, .. } = &event {
                self.run_files.spawned(owner);
                self.entities.insert(*child, agent).expect("child per process");
                if self.aborted.is_some() {
                    self.io.push(io::Request::Abort { entity: *child });
                }
                for pipe in pipes {
                    self.entities.insert(*pipe, agent).expect("three pipes per process");
                    if self.aborted.is_some() {
                        self.io.push(io::Request::Abort { entity: *pipe });
                    }
                }
            }
            let process = self.processes.get_mut(&agent).expect("owned process");
            if self.owners.get(&owner).is_some() {
                owner_of(&mut event, process.io_owner());
            }
            process.from_io(now, event, &mut self.process_events, &mut self.io);
        }
    }
    fn link_down(&mut self, now: Time, event: link::Event) {
        self.link.down(now, event, &mut self.link_out);
        self.drain_link(now);
    }
    fn drain_link(&mut self, now: Time) {
        // One link invocation's finite batch; dispatch does not invoke the link.
        let mut fault = false;
        for _ in 0..self.link_out.len() {
            let request = self.link_out.pop().expect("link output");
            let waiting = self.engine.len();
            self.link(now, request);
            if self.engine.len() > waiting
                && let Some(event) = self.engine.iter().next_back()
                && root::is_new_work(event)
                && self.held.room() <= waiting
            {
                // Reject only this new record, preserving the entrance's order.
                for _ in 0..waiting {
                    let event = self.engine.pop().expect("earlier engine records");
                    self.engine.push(event);
                }
                let _dropped = self.engine.pop().expect("new record past the entrance cap");
                fault = true;
            }
        }
        if fault {
            // The whole invocation is dispatched before the fault invokes the link.
            self.link.down(now, link::Event::SourceFault, &mut self.link_out);
            for _ in 0..self.link_out.len() {
                let request = self.link_out.pop().expect("source fault output");
                self.link(now, request);
            }
        }
        self.values.expire(now);
    }
    #[expect(clippy::too_many_lines, reason = "the worker link dispatch keeps every protocol request arm together")]
    pub fn link(&mut self, _now: Time, request: link::Request) {
        match request {
            link::Request::Figures { figures } => self.hear_figures(figures),
            link::Request::Ready => {
                if let Connection::Socket(remote) = &mut self.connection {
                    remote.hello_pending = true;
                }
                self.engine.push(root::Event::Ready);
            }
            link::Request::Lost => {
                match &mut self.connection {
                    Connection::InProcess(_) => {}
                    Connection::Socket(remote) => {
                        remote.hello_pending = false;
                        remote.loss_pending |= remote.linked;
                        remote.linked = false;
                    }
                }
                self.engine.push(root::Event::Lost);
            }
            link::Request::Restarting { wait } => {
                self.notes.push(crate::worker_alone::Note::Restarting { keep: wait.max(self.grace) });
            }
            link::Request::GracePassed => self.engine.push(root::Event::GracePassed),
            link::Request::Resend { run, attempt, turn } => {
                self.engine.push(root::Event::Resend { run, attempt, turn });
            }
            link::Request::RelayCancelled { run, attempt, call } => {
                self.engine.push(root::Event::RelayCancelled { run, attempt, call });
            }
            link::Request::Down { down: hub::LinkDown::Assign { assignment }, parts }
                if assignment.assignment.workspace.is_some() =>
            {
                let items = worker_route::items(&assignment, &parts, &self.payload);
                self.engine.push(root::Event::Assign { assignment, items });
            }
            link::Request::Down { down: hub::LinkDown::AssignJob { job }, parts } => {
                let items = worker_route::job_items(&job, &parts, &self.payload);
                let spec = worker_route::job_spec(job.kind, &job.spec, &self.payload);
                self.engine.push(root::Event::AssignJob { job, items, spec });
            }
            link::Request::Down { down, .. } => self.engine.push(root::Event::Link(down)),
            link::Request::Value { account, generation, expires, value } => {
                let value = match value {
                    link::GrantValue::Credential { scheme: link::Scheme::Bearer, token } => {
                        Value { token, scheme: Scheme::Bearer }
                    }
                    link::GrantValue::Credential { scheme: link::Scheme::Key, token } => {
                        Value { token, scheme: Scheme::Key }
                    }
                    // An application's grant is a configured git identity.
                    link::GrantValue::Application { secret } => {
                        self.identity(account, generation, &secret, expires);
                        return;
                    }
                };
                self.values.granted(account, generation, value, expires).expect("wire values fit tables");
            }
            link::Request::Dial => {
                let addr = match &self.connection {
                    Connection::InProcess(name) => io::Addr::InProcess(*name),
                    Connection::Socket(remote) => io::Addr::Ip(remote.address),
                };
                self.io.push(io::Request::Connect { owner: Token::new(self.prefix), addr });
            }
            link::Request::Lower { lower, .. } => {
                if let Some(socket) = self.socket {
                    self.io.push(match lower {
                        Lower::Read(down) => io::Request::Stream { stream: socket, down },
                        Lower::Write(down) => io::Request::Output { stream: socket, down },
                        Lower::FinishWrite => io::Request::Stream { stream: socket, down: stream::Down::Finish },
                    });
                }
            }
            link::Request::Close { .. } => {
                if let Some(entity) = self.socket {
                    self.io.push(io::Request::Close { entity });
                }
            }
            link::Request::Abort { .. } => {
                if let Some(entity) = self.socket {
                    self.io.push(io::Request::Abort { entity });
                }
            }
            link::Request::ResendOutput { run, attempt, output } => {
                self.engine.push(root::Event::ResendOutput { run, attempt, output });
            }
            link::Request::ResendPart { run, attempt, part } => {
                self.engine.push(root::Event::ResendPart { run, attempt, part });
            }
            link::Request::Closed => self.closed = true,
            link::Request::Refused { reason, text } => {
                self.notes.push(crate::worker_alone::Note::OpeningRefused { reason, text });
                if let Connection::Socket(remote) = &mut self.connection {
                    remote.last_refusal = Some((remote.address, crate::Refusal::Peer(reason)));
                }
            }
            link::Request::Fact { why } => {
                match &mut self.connection {
                    Connection::InProcess(_) => {}
                    Connection::Socket(remote) => {
                        if remote.loss_pending {
                            remote.loss_pending = false;
                            self.notes.push(crate::worker_alone::Note::Lost {
                                worker: self.name.clone(),
                                address: Box::new(remote.address),
                                why,
                            });
                        }
                    }
                }
                let reason = match why {
                    link::Loss::Closed(skein_channel::Closed::RefusedPeer(code)) => Some(crate::Refusal::Peer(code)),
                    link::Loss::Closed(skein_channel::Closed::RefusedHere(
                        jig_protocol_worker_link::REFUSED_LIMITS,
                    )) => Some(crate::Refusal::Terms),
                    link::Loss::Closed(skein_channel::Closed::RefusedHere(
                        jig_protocol_worker_link::REFUSED_FRAMING,
                    )) => Some(crate::Refusal::Malformed),
                    link::Loss::Closed(
                        skein_channel::Closed::RefusedHere(_)
                        | skein_channel::Closed::Owner
                        | skein_channel::Closed::Framing
                        | skein_channel::Closed::Stream
                        | skein_channel::Closed::Truncated,
                    )
                    | link::Loss::Silence
                    | link::Loss::Stall
                    | link::Loss::Handshake
                    | link::Loss::Full
                    | link::Loss::Busy
                    | link::Loss::Fault
                    | link::Loss::Unreachable => None,
                };
                if let Some(reason) = reason
                    && let Connection::Socket(remote) = &mut self.connection
                    && remote.last_refusal != Some((remote.address, reason))
                {
                    remote.last_refusal = Some((remote.address, reason));
                    self.notes.push(crate::worker_alone::Note::Refused {
                        worker: self.name.clone(),
                        address: Box::new(remote.address),
                        reason,
                    });
                }
            }
        }
    }
    fn identity(&mut self, account: u32, generation: u64, secret: &skein_lib::Secret, expires: Time) {
        let value = worker_route::identity(secret, &self.payload);
        let undecodable = value.is_none();
        let unfit = self.identities.granted(account, generation, value, expires).is_err();
        if undecodable || unfit {
            self.undecodable_values = self.undecodable_values.saturating_add(1);
        }
    }
    pub(super) fn step(&mut self, event: root::Event) {
        if let Some(note) = diagnostics::cancelling(&event) {
            self.notes.push(note);
        }
        root::step(&mut self.root, &self.env, event, &mut self.out);
        self.drain_root();
    }
    /// Follows its own pushes so an entrance's requests, its hand-outs answered,
    /// are dispatched before the next entrance (W3; `domain/worker/README.md`, 3.1).
    /// Within one step, hand-offs drain to their end (skein's
    /// `programming-model.md`, 2): an entry point's chain is finite, from a
    /// capability to the hub, the hub to a capability, at most once more back
    /// and forth.
    fn drain_root(&mut self) {
        while let Some(request) = self.out.pop() {
            self.route(request);
        }
    }
    fn run_answer(
        &mut self,
        run: Token,
        attempt: Token,
        mut answer: hub::RunAnswer,
        work: &root::wire::Work,
        preparation: Option<&root::wire::Preparation>,
    ) {
        match &mut answer.ending {
            hub::Ending::Failed { failure: hub::Failure::Unprepared(_), detail, .. } => {
                *detail = hosted_detail(&self.name, detail, self.env.limits.host.detail_bytes);
            }
            hub::Ending::Failed {
                failure: hub::Failure::Run(_) | hub::Failure::Agent(_) | hub::Failure::Cancelled(_),
                ..
            }
            | hub::Ending::Refused(_)
            | hub::Ending::Ended { .. }
            | hub::Ending::Parked { .. } => {}
        }
        let parts = worker_route::answer_parts(&answer, work, preparation);
        self.link_down(self.env.now, link::Event::Up { up: hub::LinkUp::Answer { run, attempt, answer }, parts });
    }
    fn job_answer(
        &mut self,
        run: Token,
        attempt: Token,
        mut answer: hub::JobEnding,
        work: &root::wire::Work,
        preparation: Option<&root::wire::Preparation>,
    ) {
        match &mut answer {
            hub::JobEnding::Failed { failure: hub::JobFailure::Unprepared(_), detail, .. } => {
                *detail = hosted_detail(&self.name, detail, self.env.limits.host.detail_bytes);
            }
            hub::JobEnding::Failed {
                failure:
                    hub::JobFailure::Failed
                    | hub::JobFailure::Deadline
                    | hub::JobFailure::Result
                    | hub::JobFailure::Unstarted
                    | hub::JobFailure::Undelivered(_)
                    | hub::JobFailure::Cancelled(_),
                ..
            }
            | hub::JobEnding::Refused(_)
            | hub::JobEnding::Finished { .. } => {}
        }
        let kind = self.root.job_kind(run, attempt);
        let why = self.root.job_why(run, attempt);
        let ending = match &answer {
            hub::JobEnding::Failed { failure, detail, .. } => {
                Some(JobEnding::Failed { failure: *failure, detail: detail.clone() })
            }
            hub::JobEnding::Refused(reason) => Some(JobEnding::Refused(reason.clone())),
            hub::JobEnding::Finished { .. } => None,
        };
        if let Some((kind, verb)) = kind {
            if let Some(line) = self.root.job_time_cut(run, attempt) {
                self.notes.push(crate::worker_alone::Note::JobTimeCut {
                    run: run.raw(),
                    attempt: attempt.raw(),
                    kind,
                    verb: verb.clone(),
                    line: line.into(),
                });
            }
            if let Some(ending) = ending {
                let why = why.expect("a failed or refused job keeps its operator evidence until taken");
                self.notes.push(crate::worker_alone::Note::WorkerJob {
                    run: run.raw(),
                    attempt: attempt.raw(),
                    kind,
                    verb,
                    ending,
                    why,
                });
            }
        }
        let parts = worker_route::job_answer_parts(&answer, work, preparation);
        self.link_down(self.env.now, link::Event::Up { up: hub::LinkUp::JobAnswer { run, attempt, answer }, parts });
    }
    fn start_source(
        &mut self,
        owner: Token,
        name: SourceName,
        operation: jig_domain_host::sources::Operation,
        deadline: Time,
    ) {
        let io_owner = Token::new(self.prefix.checked_add(self.next).expect("source owner range"));
        self.next = self.next.checked_add(1).expect("source owner sequence");
        assert!(self.next < (1_u64 << 48_u32), "worker owner range");
        let root = self.directory.expect("worker root");
        let settled = self.sources.start(
            owner,
            io_owner,
            name,
            operation,
            root,
            deadline,
            &mut self.io,
            self.source_files.requests(),
        );
        self.answered(settled);
    }
    /// A list launch by the run's form (protocol/service-routing.md, section 2).
    fn list_launch(&self) -> Option<host::ListLaunch> {
        let arguments: Box<[Box<[u8]>]> = match self.arguments.as_ref() {
            [internal, agent, configuration]
                if internal.as_ref() == b"internal"
                    && agent.as_ref() == b"agent"
                    && configuration.starts_with(b"/") =>
            {
                Box::new([
                    Box::from(b"internal".as_slice()),
                    Box::from(b"agent-list".as_slice()),
                    configuration.clone(),
                ])
            }
            [configuration] if configuration.starts_with(b"/") && *configuration == self.configuration => {
                Box::new([configuration.clone()])
            }
            _ => return None,
        };
        Some(host::ListLaunch {
            program: self.program.clone(),
            arguments,
            environment: self.environment.clone(),
            root: self.directory.expect("prepared worker root"),
            directory: Box::from(b".".as_slice()),
        })
    }
    fn read_list(&mut self, read: u64, endpoint: u32, grant: jig_domain_link::Grant) {
        let io_owner = Token::new(self.prefix.checked_add(self.next).expect("source owner range"));
        self.next = self.next.checked_add(1).expect("source owner sequence");
        assert!(self.next < (1_u64 << 48_u32), "worker owner range");
        let credential = list_credential(&self.values, grant, self.env.now);
        let deadline = self.env.now.saturating_add(self.env.limits.host.source_timeout);
        let launch = self.list_launch();
        self.sources.list_launch(launch);
        let settled = self.sources.read(read, io_owner, endpoint, credential, deadline, &mut self.io);
        self.answered(settled);
    }
    fn read_usage(&mut self, read: u64, source: SourceName) {
        let io_owner = Token::new(self.prefix.checked_add(self.next).expect("source owner range"));
        self.next = self.next.checked_add(1).expect("source owner sequence");
        assert!(self.next < (1_u64 << 48_u32), "worker owner range");
        let deadline = self.env.now.saturating_add(self.env.limits.host.source_timeout);
        let settled = self.sources.read_usage(
            read,
            io_owner,
            source,
            self.directory.expect("worker root"),
            deadline,
            self.env.wall,
            &mut self.io,
            self.source_files.requests(),
        );
        self.answered(settled);
    }
    fn note_unprepared(&mut self, run: Token, attempt: Token, failure: hub::Preparation, detail: &[u8]) {
        let detail = hosted_detail(&self.name, detail, self.env.limits.host.detail_bytes);
        self.notes.push(crate::worker_alone::Note::Unprepared {
            run: run.raw(),
            attempt: attempt.raw(),
            failure: hub::Failure::Unprepared(failure),
            detail,
        });
    }
    fn note_agent_stopped(&mut self, run: Token, attempt: Token, failure: hub::AgentFailure) {
        let no_progress_ms = match failure {
            hub::AgentFailure::NoProgress => Some(self.agent.host_limits.no_progress.as_millis()),
            hub::AgentFailure::WallTime
            | hub::AgentFailure::Rules
            | hub::AgentFailure::Exited
            | hub::AgentFailure::Unstarted => None,
        };
        self.notes.push(crate::worker_alone::Note::AgentStopped {
            run: run.raw(),
            attempt: attempt.raw(),
            failure,
            no_progress_ms,
        });
    }
    #[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
    fn note_git(
        &mut self,
        run: Token,
        attempt: Token,
        job: Option<(jig_domain_link::JobKind, Box<[u8]>)>,
        repository: Box<[u8]>,
        what: root::Git,
    ) {
        let job = match job {
            Some((kind, verb)) => Some((kind.0, verb)),
            None => None,
        };
        self.notes.push(crate::worker_alone::Note::Git {
            run: run.raw(),
            attempt: attempt.raw(),
            job,
            repository,
            what,
        });
    }
    #[expect(clippy::too_many_lines, reason = "the root boundary routes each request exhaustively")]
    pub(crate) fn route(&mut self, request: root::Request) {
        match request {
            root::Request::Paused { state } => {
                self.notes.push(crate::worker_alone::Note::Paused { state, drain: self.env.limits.drain });
            }
            root::Request::Git { run, attempt, job, repository, what } => {
                self.note_git(run, attempt, job, repository, what);
            }
            root::Request::AgentSignalled { run, attempt, signal, from } => {
                let signal = match signal {
                    smith::parent::Signal::Interrupt => "SIGINT",
                    smith::parent::Signal::Terminate => "SIGTERM",
                };
                self.notes.push(crate::worker_alone::Note::AgentSignalled {
                    run: run.raw(),
                    attempt: attempt.raw(),
                    signal,
                    from,
                });
            }
            root::Request::AgentNoRoom { run, attempt } => {
                self.notes.push(crate::worker_alone::Note::AgentNoRoom { run: run.raw(), attempt: attempt.raw() });
            }
            root::Request::AgentStopped { run, attempt, failure } => {
                self.note_agent_stopped(run, attempt, failure);
            }
            root::Request::Unprepared { run, attempt, failure, detail } => {
                self.note_unprepared(run, attempt, failure, &detail);
            }
            root::Request::CopyFailed { run, attempt, detail } => {
                self.notes.push(crate::worker_alone::Note::CopyFailed {
                    run: run.raw(),
                    attempt: attempt.raw(),
                    detail,
                });
            }
            root::Request::ResultsIgnored { owner, tag, reason } => {
                self.notes.push(crate::worker_alone::Note::ResultsIgnored { owner: owner.raw(), tag, reason });
            }
            root::Request::AdmitAsk { client, cookie, ask } => {
                let bytes = translate::ask(ask);
                root::step(&mut self.root, &self.env, root::Event::AdmitAsk { client, cookie, bytes }, &mut self.out);
            }
            root::Request::AdmitAnswer { client, cookie, bytes } => {
                let answer = translate::answer(&bytes, &self.payload);
                root::step(
                    &mut self.root,
                    &self.env,
                    root::Event::AdmitAnswer { client, cookie, answer },
                    &mut self.out,
                );
            }
            root::Request::RedsAsk { owner, check, ask } => {
                let bytes = translate::ask(ask);
                root::step(&mut self.root, &self.env, root::Event::RedsAsk { owner, check, bytes }, &mut self.out);
            }
            root::Request::RedsAnswer { owner, check, bytes } => {
                let answer = translate::answer(&bytes, &self.payload);
                root::step(&mut self.root, &self.env, root::Event::RedsAnswer { owner, check, answer }, &mut self.out);
            }
            root::Request::ReadUsage { read, source } => self.read_usage(read, source),
            root::Request::ReadList { read, endpoint, grant } => self.read_list(read, endpoint, grant),
            root::Request::CancelRead { read } => {
                let settled = self.sources.cancel_read(read, &mut self.io);
                self.answered(settled);
            }
            root::Request::Source { owner, name, operation, deadline } => {
                self.start_source(owner, name, operation, deadline);
            }
            root::Request::SourceFault => self.link_down(self.env.now, link::Event::SourceFault),
            root::Request::Hello { mut hello, bases } => {
                hello.application = worker_route::hello_bases(bases);
                self.link_down(self.env.now, link::Event::Hello { hello });
                if let Connection::Socket(remote) = &mut self.connection
                    && remote.hello_pending
                {
                    remote.hello_pending = false;
                    remote.last_refusal = None;
                    remote.linked = true;
                    remote.loss_pending = false;
                    self.notes.push(crate::worker_alone::Note::Linked {
                        worker: self.name.clone(),
                        address: Box::new(remote.address),
                    });
                }
            }
            root::Request::Link(up) => self.link_down(self.env.now, link::Event::Up { up, parts: Box::default() }),
            root::Request::FenceRefused { run, attempt, why } => {
                self.notes.push(crate::worker_alone::Note::FenceRefused {
                    run: run.raw(),
                    attempt: attempt.raw(),
                    why,
                });
            }
            root::Request::Answer { run, attempt, answer, work, preparation } => {
                self.run_answer(run, attempt, answer, &work, preparation.as_ref());
            }
            root::Request::Trial { owner, op } => self.trial_request(owner, op),
            root::Request::Warm { owner, op } => self.warm_request(owner, op),
            root::Request::WarmNote(note) => self.notes.push(crate::worker_alone::Note::Warm(note)),
            root::Request::EncodeLand { owner, answer } => {
                let result = worker_route::land_answer(answer, &self.payload);
                self.events.push(root::Event::LandEncoded { owner, result });
            }
            root::Request::EncodeFinish { owner, answer } => {
                let result = worker_route::finish_answer(answer, &self.payload);
                self.events.push(root::Event::FinishEncoded { owner, result });
            }
            root::Request::JobAnswer { run, attempt, mut answer, work, preparation, publication } => {
                if let Some(publication) = publication
                    && let hub::JobEnding::Finished { result, .. } = &mut answer
                {
                    *result = worker_route::publication(publication);
                }
                self.job_answer(run, attempt, answer, &work, preparation.as_ref());
            }
            root::Request::Io { owner, op, deadline } => {
                let value = match crate::worker_git::identity(&op) {
                    Some(number) => self.identities.newest(number, self.env.now),
                    None => None,
                };
                match crate::worker_git::pick(value, &op) {
                    Ok(identity) => {
                        self.git_request(temper_worker_protocol_git::Request::Io { owner, op, deadline, identity });
                    }
                    Err(done) => {
                        self.git.out.events.push(temper_worker_protocol_git::Event::Done { owner, done });
                        self.git_drain();
                    }
                }
            }
            root::Request::CancelIo { owner } => {
                self.git_request(temper_worker_protocol_git::Request::CancelIo { owner });
            }
            root::Request::PreMerge { job, op } => self.pre_merge_request(job, op),
            root::Request::PreMergeNote { run, attempt, prepare, text, stderr } => {
                self.pre_merge_note(run, attempt, prepare, text, stderr);
            }
            root::Request::Job { owner, op } => {
                self.job_request(owner, op);
            }
            root::Request::CancelRelay { run, attempt, call } => {
                self.link_down(self.env.now, link::Event::CancelRelay { run, attempt, call });
            }
            root::Request::Stop => {
                self.git_request(temper_worker_protocol_git::Request::Shutdown);
                self.link_down(self.env.now, link::Event::Stop);
            }
            root::Request::Abandon => {
                self.notes.push(crate::worker_alone::Note::StopBoundPassed { abandoned: self.root.abandoned() });
                self.abort();
                if let Connection::Socket(remote) = &mut self.connection {
                    remote.end = Some(crate::worker_alone::End::Aborted);
                }
            }
            root::Request::Process(request) => self.process(*request),
            root::Request::Decode { agent, run, start } => {
                let event = worker_route::decoded(agent, run, *start, &self.agent);
                root::step(&mut self.root, &self.env, event, &mut self.out);
            }
            root::Request::DecodeModel { agent, call, model, bytes } => {
                let event = worker_route::model_decoded(agent, call, &model, &bytes, &self.agent);
                root::step(&mut self.root, &self.env, event, &mut self.out);
            }
            root::Request::Encode { owner, value } => {
                let encoded = worker_route::encode(value, &self.agent);
                root::step(&mut self.root, &self.env, root::Event::Encoded { owner, encoded }, &mut self.out);
            }
            root::Request::EncodeGuides { owner, guides } => {
                let bytes = translate::guides(guides);
                root::step(&mut self.root, &self.env, root::Event::EncodedGuides { owner, bytes }, &mut self.out);
            }
            root::Request::Fact { owner, fact } => {
                let event = worker_route::fact(owner, fact, &self.agent.limits);
                root::step(&mut self.root, &self.env, event, &mut self.out);
            }
        }
    }
    fn process(&mut self, request: smith::process::Request) {
        match request {
            smith::process::Request::Spawn { owner, deadline, .. } => self.process_spawn(owner, deadline),
            smith::process::Request::Send { owner, message, .. } => self.process_send(owner, message),
            smith::process::Request::CloseChannel { owner, .. } => {
                self.processes.get(&owner).expect("root owns process").close_channel(&mut self.io);
            }
            smith::process::Request::Signal { owner, signal, .. } => self.process_signal(owner, signal),
            smith::process::Request::Read { owner, .. } => self.process_read(owner),
            smith::process::Request::Wait { .. } => Self::process_wait(),
            smith::process::Request::Reap { .. } => Self::process_reap(),
        }
    }
    pub(super) fn next_owner(&mut self) -> Token {
        let owner = Token::new(self.prefix.checked_add(self.next).expect("worker owner range"));
        self.next = self.next.checked_add(1).expect("worker owner sequence");
        assert!(self.next < (1_u64 << 48_u32), "worker owner range");
        owner
    }

    pub(super) fn start_run_files(&mut self) {
        if self.reach.is_some() {
            let owner = self.next_owner();
            self.run_files.start(self.directory.expect("prepared worker root"), owner, &mut self.submitted);
        } else {
            self.git.ready = true;
        }
    }

    fn agent_launch(&self) -> host::Launch {
        host::Launch {
            program: self.program.clone(),
            arguments: self.arguments.clone(),
            environment: self.environment.clone(),
            root: self.directory.expect("prepared worker root"),
            directory: b".".as_slice().into(),
            reach: None,
        }
    }

    fn process_spawn(&mut self, agent: Token, deadline: Time) {
        let owner = self.next_owner();
        let Some((hosting, required, start)) = self.root.spawning(agent) else {
            return self.cannot_spawn(agent, b"agent launch has no hosted attempt".as_slice().into());
        };
        if !required {
            self.notes.push(crate::worker_alone::Note::AgentReach {
                run: hosting.run.raw(),
                attempt: hosting.attempt.raw(),
                reach: SpawnReach::Unconfined,
            });
            return self.launch_agent(owner, agent, deadline, self.agent_launch());
        }
        if !self.reach_prepared() {
            return self.cannot_spawn(agent, b"the worker's fence is unavailable".as_slice().into());
        }
        if !reach::uses_program(start) {
            return self.prepare_confined(owner, agent, deadline, None);
        }
        let confined = self.reach.as_ref().expect("prepared stock fence");
        let Some(program) = &confined.program else {
            return self.cannot_spawn(
                agent,
                b"the program source has no prepared programs root and executable".as_slice().into(),
            );
        };
        let outcome = self.program_walks.start(
            owner,
            agent,
            deadline,
            confined.machine,
            &program.configured,
            &mut self.submitted,
        );
        self.walk_outcome(owner, outcome);
    }

    fn walk_outcome(&mut self, owner: Token, outcome: program_walk::Outcome) {
        if self.aborted.is_some() {
            return;
        }
        match outcome {
            program_walk::Outcome::Pending => {}
            program_walk::Outcome::Resolved { agent, deadline, path } => {
                let confined = self.reach.as_ref().expect("prepared stock fence");
                let program = confined.program.as_ref().expect("prepared program");
                for directory in confined.protected.iter().chain(core::iter::once(&program.directory)) {
                    if reach::covers(directory, &path) {
                        let why = skein_lib::bytes::concat(&[b"in a protected worker directory ", directory]);
                        return self.cannot_spawn(agent, program_walk::detail(&program.configured, &path, &why));
                    }
                }
                self.prepare_confined(owner, agent, deadline, Some(&path));
            }
            program_walk::Outcome::Failed { agent, detail } => self.cannot_spawn(agent, detail),
        }
    }

    fn prepare_confined(&mut self, owner: Token, agent: Token, deadline: Time, executable: Option<&[u8]>) {
        let Some((hosting, true, start)) = self.root.spawning(agent) else {
            return self.cannot_spawn(agent, b"agent launch has no confined attempt".as_slice().into());
        };
        let confined = self.reach.as_ref().expect("prepared stock fence");
        let name = reach::run_name(owner);
        let plan = match confined.plan(
            &self.root,
            start,
            &self.path,
            &self.configuration,
            &name,
            self.agent_launch(),
            executable,
        ) {
            Ok(plan) => plan,
            Err(why) => return self.cannot_spawn(agent, why.into()),
        };
        let starting =
            Box::new(run_files::Starting { plan, run: hosting.run.raw(), attempt: hosting.attempt.raw(), deadline });
        if !self.run_files.make(owner, agent, name, starting, &mut self.submitted) {
            self.cannot_spawn(agent, b"the worker's scratch is not prepared".as_slice().into());
        }
    }

    fn cannot_spawn(&mut self, agent: Token, detail: Box<[u8]>) {
        if let Some((hosting, true, _)) = self.root.spawning(agent) {
            self.notes.push(crate::worker_alone::Note::FencePlanFailed {
                run: hosting.run.raw(),
                attempt: hosting.attempt.raw(),
                detail: detail.clone(),
            });
        }
        self.process_events.push(host::ProcessEvent::Unspawned { agent, exit: None, detail });
    }

    fn fence_spawn_failed(&mut self, owner: Token, agent: Token, why: io::kernel::Unenforced) {
        let Some((hosting, true, _)) = self.root.spawning(agent) else { return };
        let mut path = None;
        if let io::kernel::Unenforced::Rule { index, .. } = why
            && let Some(grant) = self.run_files.rule_path(owner, index)
        {
            path = Some(Box::from(grant));
        }
        self.notes.push(crate::worker_alone::Note::FenceSpawnFailed {
            run: hosting.run.raw(),
            attempt: hosting.attempt.raw(),
            path,
            why,
        });
    }

    fn launch_agent(&mut self, owner: Token, agent: Token, deadline: Time, launch: host::Launch) {
        let mut process = host::Process::new(
            agent,
            &self.agent.limits,
            self.env.limits.agent.detail_bytes,
            self.agent.endpoints.clone(),
        )
        .expect("startup checks process limits");
        let mut spawned = Queue::with_capacity(1);
        process.spawn(launch, deadline, &mut spawned);
        self.owners.insert(owner, agent).expect("one owner per process");
        self.processes.insert(agent, process).expect("root bounds processes");
        let mut request = spawned.pop().expect("one spawn");
        if let io::Request::Spawn { owner: local, .. } = &mut request {
            *local = owner;
        }
        self.io.push(request);
    }
    fn process_send(&mut self, owner: Token, message: smith::Down) {
        match message {
            smith::Down::Start { start, window } => {
                if let Some(workspace) = start.workspace
                    && let Some(ceiling) = self.root.hook_timeout_ceiling(start.logical_run, workspace)
                {
                    self.start_hooks.start(start_hooks::Ready { owner, start, window }, ceiling);
                } else {
                    self.send_process_message(owner, smith::Down::Start { start, window });
                }
            }
            other @ (smith::Down::Grant { .. }
            | smith::Down::Message { .. }
            | smith::Down::Answer { .. }
            | smith::Down::PartKept { .. }
            | smith::Down::Acknowledge { .. }
            | smith::Down::Cancel
            | smith::Down::Renewals { .. }
            | smith::Down::Drain { .. }) => self.send_process_message(owner, other),
        }
    }

    fn abandon_start(&mut self, owner: Token) {
        if self.start_hooks.abandon(owner) && self.aborted.is_none() {
            self.events.push(root::Event::Process(Box::new(smith::process::Event::Unsent { owner })));
        }
    }

    fn send_process_message(&mut self, owner: Token, mut message: smith::Down) {
        let values = match &mut message {
            smith::Down::Start { start, .. } => start_values(&self.values, start, &self.path, self.env.now),
            smith::Down::Grant { grant } => grant_value(&self.values, *grant, self.env.now),
            smith::Down::Message { .. }
            | smith::Down::Answer { .. }
            | smith::Down::PartKept { .. }
            | smith::Down::Acknowledge { .. }
            | smith::Down::Cancel
            | smith::Down::Renewals { .. }
            | smith::Down::Drain { .. } => Some(host::Values { paths: Box::default(), credentials: Box::default() }),
        };
        let Some(values) = values else {
            self.events.push(root::Event::Process(Box::new(smith::process::Event::Unsent { owner })));
            return;
        };
        let message = sending(message, &values, &self.agent);
        let process = self.processes.get_mut(&owner).expect("root owns process");
        let token = owner;
        let sent = match message {
            smith::Down::Start { start, window } => {
                process.send_start(start, window, values, token, &mut self.process_events, &mut self.io)
            }
            smith::Down::Grant { grant } => process.send_grant(
                grant,
                values.credentials.into_iter().next().expect("one value"),
                token,
                &mut self.process_events,
                &mut self.io,
            ),
            smith::Down::Message { name, label, text, finish_requested } => process.send_message(
                smith::Message { name, label, text, finish_requested },
                token,
                &mut self.process_events,
                &mut self.io,
            ),
            smith::Down::Answer { call, reply } => {
                process.send_reply(call, reply, token, &mut self.process_events, &mut self.io)
            }
            smith::Down::PartKept { number } => {
                process.send_part_kept(number, token, &mut self.process_events, &mut self.io)
            }
            smith::Down::Acknowledge { turn } => {
                process.send_acknowledge(turn, token, &mut self.process_events, &mut self.io)
            }
            smith::Down::Renewals { held } => {
                process.send_renewals(held, token, &mut self.process_events, &mut self.io)
            }
            smith::Down::Cancel => process.send_cancel(token, &mut self.process_events, &mut self.io),
            smith::Down::Drain { grace } => process.send_drain(grace, token, &mut self.process_events, &mut self.io),
        };
        if sent.is_err() {
            self.events.push(root::Event::Process(Box::new(smith::process::Event::Unsent { owner })));
        }
    }
    fn process_signal(&mut self, owner: Token, signal: smith::Signal) {
        let (signal, reason) = match signal {
            smith::Signal::Terminate => (io::kernel::Signal::Terminate, io::kernel::Reason::Unknown),
            smith::Signal::Kill => (io::kernel::Signal::Kill, io::kernel::Reason::Grace),
        };
        self.processes.get(&owner).expect("root owns process").signal(signal, reason, &mut self.io);
        self.events.push(root::Event::Process(Box::new(smith::process::Event::Signalled { owner })));
    }
    fn process_read(&mut self, owner: Token) {
        self.processes.get_mut(&owner).expect("root owns process").read(&mut self.process_events, &mut self.io);
    }
    // Smith's process adapter keeps exit waits and reaping active.
    fn process_wait() {}
    fn process_reap() {}
    fn answered(&mut self, settled: Option<(Token, jig_domain_host::sources::Answer)>) {
        if let Some((owner, answer)) = settled {
            let event = match answer {
                hub::sources::Answer::Usage(outcome) => root::Event::UsageRead { read: owner.raw(), outcome },
                hub::sources::Answer::Read(outcome) => root::Event::ListRead { read: owner.raw(), outcome },
                answer @ (hub::sources::Answer::Checked { .. } | hub::sources::Answer::SignedOut(_)) => {
                    root::Event::SourceAnswered { owner, answer }
                }
            };
            self.events.push(event);
        }
    }
    pub fn iterate(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        self.jobs_fire(now, false);
        let settled = self.sources.fire(now, &mut self.io);
        self.answered(settled);
        let settled = self.source_files.step(now, &mut self.sources, &mut self.io, &mut self.submitted);
        self.answered(settled);
        if !self.started {
            self.started = true;
            if let Some(note) = memlock_note(self.start_memlock.take(), self.env.limits.host.slots) {
                self.notes.push(note);
            }
        }
        if !self.git.started && !self.stopping {
            self.git.started = true;
            self.git.component.start(now, &mut self.git.out);
            self.git_drain();
        }
        if self.git.component.is_due(now) {
            self.git.component.fire(now, &mut self.git.out);
            self.git_drain();
        }
        if self.git.ready {
            self.link.fire(now, &mut self.link_out);
            self.drain_link(now);
        }
        let mut agents = List::with_capacity(self.processes.len());
        for (agent, _) in &self.processes {
            agents.push(*agent).expect("process count");
        }
        for agent in &agents {
            self.processes.get_mut(agent).expect("owned process").fire(now, &mut self.process_events, &mut self.io);
        }
        for _ in 0..self.process_events.len() {
            let event = self.process_events.pop().expect("process events");
            match &event {
                host::ProcessEvent::Unspawned { agent, .. } | host::ProcessEvent::Reaped { agent, .. } => {
                    self.abandon_start(*agent);
                    if self.processes.contains_key(agent) {
                        self.retired.push(*agent).expect("retired processes");
                        let Some(event) = self.run_files.retire(*agent, event, &mut self.submitted) else { continue };
                        self.process_event(event);
                        continue;
                    }
                }
                host::ProcessEvent::Exited { agent, .. } => self.abandon_start(*agent),
                host::ProcessEvent::Spawned { .. } | host::ProcessEvent::Channel { .. } => {}
            }
            self.process_event(event);
        }
        if let Some(root) = self.directory
            && let Some(ready) = self.start_hooks.step(now, root, self.prefix, &mut self.submitted)
            && self.aborted.is_none()
            && self.processes.contains_key(&ready.owner)
            && !self.retired.as_slice().contains(&ready.owner)
        {
            self.send_process_message(ready.owner, smith::Down::Start { start: ready.start, window: ready.window });
        }
        if self.aborted.is_some() {
            for _ in 0..self.events.len() {
                let _event = self.events.pop();
            }
        }
        for _ in 0..self.events.len().min(self.env.limits.watermark) {
            let Some(event) = self.events.pop() else { break };
            self.step(event);
        }
        self.take_engine();
        // Progress taken in this iteration wins over an alarm due in it.
        if self.aborted.is_none() && self.events.is_empty() && self.root.is_due(now) {
            root::fire(&mut self.root, &self.env, &mut self.out);
            self.drain_root();
        }
        if self.aborted.is_none() && self.root.is_ready() {
            root::resume(&mut self.root, &self.env, &mut self.out);
            self.drain_root();
        }
        self.reclaim_processes();
        for agent in &agents {
            if let Some(process) = self.processes.get_mut(agent) {
                for _ in 0..PROCESS_CHANNEL_REQUESTS {
                    let Some(request) = process.next_channel_down() else { break };
                    process.channel_down(request, &mut self.io);
                }
            }
        }
        self.retired.clear();
        self.root.reclaim();
        self.git.component.reclaim();
        self.close_root();
    }
    fn process_event(&mut self, event: host::ProcessEvent) {
        if self.aborted.is_none()
            && let Some(event) = worker_route::process(event)
        {
            self.events.push(event);
        }
    }

    fn files_outcome(&mut self, outcome: run_files::Outcome) {
        match outcome {
            run_files::Outcome::Pending => {}
            run_files::Outcome::Ready => {
                if self.reach_prepared() {
                    self.notes.push(crate::worker_alone::Note::FenceReady);
                    let reach = self.reach.as_mut().expect("scratch is prepared for the stock fence");
                    for path in core::mem::replace(&mut reach.outside_path, Box::new([])) {
                        self.notes.push(crate::worker_alone::Note::ReachPath { path });
                    }
                }
                self.git.ready = true;
                self.sweep_run_files();
            }
            run_files::Outcome::Unavailable(error) => {
                if self.reach_prepared() {
                    self.scratch_unavailable(error);
                } else {
                    self.notes.push(crate::worker_alone::Note::Scratch { path: b"scratch".as_slice().into(), error });
                }
                self.git.ready = true;
            }
            run_files::Outcome::Spawn { owner, agent, start } => {
                let run_files::Starting { plan, run, attempt, deadline } = *start;
                self.notes.push(crate::worker_alone::Note::AgentReach {
                    run,
                    attempt,
                    reach: SpawnReach::Confined { paths: plan.paths },
                });
                self.launch_agent(owner, agent, deadline, plan.launch);
            }
            run_files::Outcome::End { event, unswept, set_aside } => {
                if let Some((path, error)) = unswept {
                    self.notes.push(crate::worker_alone::Note::Scratch { path, error });
                }
                if set_aside {
                    self.sweep_run_files();
                }
                self.process_event(event);
            }
        }
    }

    #[expect(clippy::disallowed_macros, reason = "include the filesystem error in the fence diagnostic")]
    fn scratch_unavailable(&mut self, error: io::kernel::Error) {
        self.fence_unavailable(
            alloc::format!("could not prepare worker-local scratch: {error:?}").into_bytes().into_boxed_slice(),
        );
    }

    fn sweep_run_files(&mut self) {
        self.git.component.sweep_trash(&mut self.git.out);
        self.git_drain();
    }

    fn reclaim_processes(&mut self) {
        for index in 0..self.retired.len() {
            let agent = *self.retired.get(index).expect("retired agent");
            drop(self.processes.remove(&agent));
            let mut owners = List::with_capacity(self.owners.len());
            for (owner, found) in &self.owners {
                if *found == agent {
                    owners.push(*owner).expect("owner count");
                }
            }
            for owner in &owners {
                let _owner = self.owners.remove(owner);
            }
            let mut entities = List::with_capacity(self.entities.len());
            for (owner, found) in &self.entities {
                if *found == agent {
                    entities.push(*owner).expect("entity count");
                }
            }
            for owner in &entities {
                let _entity = self.entities.remove(owner);
            }
        }
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        if !self.started || self.aborted.is_some() {
            return [self.source_files.next_deadline(), self.start_hooks.next_deadline()].into_iter().flatten().min();
        }
        let link = if self.git.ready { self.link.next_deadline() } else { None };
        let mut next = [
            self.root.next_deadline(),
            link,
            self.values.next_expiry(),
            self.git.component.next_deadline(),
            self.sources.next_deadline(),
            self.source_files.next_deadline(),
            self.start_hooks.next_deadline(),
            self.jobs.deadline(),
        ]
        .into_iter()
        .flatten()
        .min();
        for (_, process) in &self.processes {
            if let Some(at) = process.next_deadline() {
                next = Some(match next {
                    Some(next) => next.min(at),
                    None => at,
                });
            }
        }
        next
    }
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        !self.started
            || !self.io.is_empty()
            || !self.events.is_empty()
            || !self.engine.is_empty()
            || !self.held.is_empty()
            || !self.process_events.is_empty()
            || !self.submitted.is_empty()
            || self.source_files.work_pending(now)
            || self.start_hooks.work_pending(now)
            || (self.aborted.is_none() && self.root.is_ready())
            || match self.next_deadline() {
                Some(at) => at <= now,
                None => false,
            }
    }
    pub(super) fn closed(&self) -> bool {
        self.closed
            && self.jobs.empty()
            && self.sources.settled()
            && self.source_files.settled()
            && self.start_hooks.settled()
            && self.agents_ended()
            && self.io.is_empty()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.closed() && self.directory.is_none() && self.submitted.is_empty() && self.git.component.is_empty()
    }
    pub(super) fn close_root(&mut self) {
        if self.closed()
            && self.git.component.is_empty()
            && self.root_close.is_none()
            && let Some(fd) = self.directory
        {
            if self.run_files.closing() {
                return;
            }
            if let Some(fd) = self.take_reach_fd() {
                let owner = self.next_owner();
                self.run_files.close_fd(fd, owner, &mut self.submitted);
                return;
            }
            if let Some(parent) = self.sources.take_parent() {
                self.source_files.close_parent(parent);
            }
            self.root_close = Some(Token::new(self.prefix.checked_add(1).expect("root close")));
            self.submitted.push(io::kernel::Submit {
                op: Token::new(self.prefix.checked_add(1).expect("root close")),
                kind: io::kernel::Op::Close { fd },
            });
        }
    }
    fn take_reach_fd(&mut self) -> Option<Fd> {
        if let Some(fd) = self.run_files.take_fd() {
            return Some(fd);
        }
        if let Some(reach) = &mut self.reach
            && let Some(program) = reach.program.take()
        {
            return Some(program.root);
        }
        match self.reach.take() {
            Some(reach) => Some(reach.machine),
            None => None,
        }
    }

    pub fn complete(&mut self, now: Time, complete: io::kernel::Complete) -> Result<(), io::kernel::Complete> {
        let owner = complete.op;
        let complete = match self.program_walks.complete(now, self.aborted.is_some(), complete, &mut self.submitted) {
            Ok(outcome) => {
                self.walk_outcome(owner, outcome);
                return Ok(());
            }
            Err(complete) => complete,
        };
        let complete = if let Some(root) = self.directory {
            match self.run_files.complete(now, root, self.aborted.is_some(), complete, &mut self.submitted) {
                Ok(outcome) => {
                    self.files_outcome(outcome);
                    return Ok(());
                }
                Err(complete) => complete,
            }
        } else {
            complete
        };
        let complete = match self.start_hooks.complete(now, self.prefix, complete) {
            Ok(()) => return Ok(()),
            Err(complete) => complete,
        };
        let complete = match self.source_files.complete(complete) {
            Ok(()) => return Ok(()),
            Err(complete) => complete,
        };
        let complete = match self.job_complete(now, complete) {
            Ok(()) => return Ok(()),
            Err(complete) => complete,
        };
        if self.git.component.owns(complete.op) {
            self.git.component.complete(now, complete, &mut self.git.out);
            self.git_drain();
            return Ok(());
        }
        if complete.op == Token::new(self.prefix.checked_add(1).expect("root close")) {
            assert!(self.root_close.is_some(), "the worker closes its own descriptor");
            self.directory = None;
            self.root_close = None;
            Ok(())
        } else {
            Err(complete)
        }
    }
    pub fn io(&mut self) -> &mut Queue<io::Request> {
        &mut self.io
    }
    pub fn submitted(&mut self) -> &mut Queue<io::kernel::Submit> {
        &mut self.submitted
    }
    #[must_use]
    pub fn refused(&self) -> Option<&Problems> {
        self.git.refused.as_ref()
    }
    #[must_use]
    pub const fn operations(&self) -> u32 {
        self.operations
    }
}
fn list_credential(table: &Table, grant: jig_domain_link::Grant, now: Time) -> Option<smith_channel::CredentialValue> {
    let scheme = match grant.form {
        jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer) => Scheme::Bearer,
        jig_domain_link::Form::Credential(jig_domain_link::Scheme::Key) => Scheme::Key,
        jig_domain_link::Form::Program(_) | jig_domain_link::Form::Application => return None,
    };
    let value = table.value(grant.account, grant.generation, now)?;
    if value.scheme != scheme {
        return None;
    }
    Some(crate::generated::channel::credential_value_to_record(value))
}
pub(crate) fn grant_value(table: &Table, grant: smith::Grant, now: Time) -> Option<host::Values> {
    let value = account(table, grant, now)?;
    Some(host::Values { paths: Box::default(), credentials: Box::new([value]) })
}
fn account(table: &Table, grant: smith::Grant, now: Time) -> Option<smith_protocol_channel::GrantValue> {
    match grant.form {
        smith::Form::Program(name) => return Some(smith_protocol_channel::GrantValue::Program(name.as_bytes().into())),
        smith::Form::Credential(_) => {}
    }
    let value = table.value(grant.account, grant.generation, now)?;
    let actual = match &value.scheme {
        Scheme::Bearer => smith::Form::Credential(smith::Scheme::Bearer),
        Scheme::Key => smith::Form::Credential(smith::Scheme::Key),
    };
    if grant.form != actual {
        return None;
    }
    let token = value.token.expose().into();
    Some(match &value.scheme {
        Scheme::Bearer => smith_protocol_channel::GrantValue::Bearer(token),
        Scheme::Key => smith_protocol_channel::GrantValue::Key(token),
    })
}
fn sending(message: smith::Down, values: &host::Values, agent: &Agent) -> smith::Down {
    match message {
        smith::Down::Start { mut start, window } => {
            for (directory, path) in start.directories.iter_mut().zip(&values.paths) {
                directory.host.clone_from(path);
            }
            smith::Down::Start { start: fit_start(start, agent), window }
        }
        other @ (smith::Down::Renewals { .. }
        | smith::Down::Grant { .. }
        | smith::Down::Message { .. }
        | smith::Down::Answer { .. }
        | smith::Down::PartKept { .. }
        | smith::Down::Acknowledge { .. }
        | smith::Down::Cancel
        | smith::Down::Drain { .. }) => other,
    }
}

pub(crate) fn fit_start(start: smith::Start, agent: &Agent) -> smith::Start {
    worker_route::fit_start(start, &agent.run_limits, agent.host_limits.charter_bytes)
}

pub(crate) fn start_values(table: &Table, start: &mut smith::Start, root: &[u8], now: Time) -> Option<host::Values> {
    let mut values = List::with_capacity(u32::try_from(start.grants.len()).ok()?);
    for grant in &start.grants {
        values.push(account(table, *grant, now)?).ok()?;
    }
    let mut paths = List::with_capacity(u32::try_from(start.directories.len()).ok()?);
    for directory in &mut start.directories {
        let token = Decimal::of(directory.root.raw());
        let capacity = root
            .len()
            .checked_add(b"/workspaces/".len())?
            .checked_add(1)?
            .checked_add(token.as_bytes().len())?
            .checked_add(directory.name.len())?;
        let mut path = Writer::new(capacity);
        path.put(root).ok()?;
        path.put(b"/workspaces/").ok()?;
        path.put(token.as_bytes()).ok()?;
        path.put(b"/").ok()?;
        path.put(&directory.name).ok()?;
        let path = path.finish();
        directory.results = if directory.writable {
            let mut results = Writer::new(path.len().checked_add(b"/.git/smith-check".len())?);
            results.put(&path).ok()?;
            results.put(b"/.git/smith-check").ok()?;
            Some(results.finish())
        } else {
            None
        };
        paths.push(path).ok()?;
    }
    Some(host::Values { paths: paths.into_boxed(), credentials: values.into_boxed() })
}
fn owner_of(event: &mut io::Event, new: Token) {
    match event {
        io::Event::Spawned { owner, .. }
        | io::Event::Exited { owner, .. }
        | io::Event::Failed { owner, .. }
        | io::Event::Closed { owner } => *owner = new,
        io::Event::Listening { .. }
        | io::Event::Accepted { .. }
        | io::Event::Connecting { .. }
        | io::Event::Connected { .. }
        | io::Event::Stream { .. }
        | io::Event::Output { .. }
        | io::Event::ChildUsage { .. }
        | io::Event::Usage { .. }
        | io::Event::Window { .. }
        | io::Event::Resized
        | io::Event::Shutdown { .. } => {}
    }
}

fn worker_root(limits: &root::Limits) -> root::Domain {
    root::Domain::new(limits, worker_settings::job_kinds())
}

#[cfg(test)]
mod prepared_tests {
    use crate::tests::fixtures;
    use jig_protocol_worker_link::{Event, Request};
    use jig_protocol_worker_wire::Record;
    use skein_channel::{Lower, LowerEvent};
    use skein_lib::{List, Queue, Time, Token, stream};

    #[test]
    fn memlock_counts_whole_agents_after_the_own_ring() {
        use super::{Memlock, memlock_note};
        use crate::worker_alone::Note;
        let note = |limit_bytes| {
            memlock_note(Some(Memlock { limit_bytes, own_ring_bytes: 73_728, agent_ring_bytes: 139_264 }), 12)
        };
        assert_eq!(note(1_048_576), Some(Note::Memlock { limit_kib: 1024, agents: 7, slots: 12 }));
        assert_eq!(note(8_388_608), None);
        assert_eq!(memlock_note(None, 12), None);
        assert_eq!(note(73_727), Some(Note::Memlock { limit_kib: 71, agents: 0, slots: 12 }));
        assert_eq!(note(1_744_895), Some(Note::Memlock { limit_kib: 1703, agents: 11, slots: 12 }));
        assert_eq!(note(1_744_896), None);
    }

    #[expect(clippy::wildcard_enum_match_arm, reason = "the test refuses every unexpected opening request")]
    fn opening(
        worker: &mut super::Worker,
        limits: &jig_protocol_worker_link::Limits,
        schema: &skein_channel::Schema,
    ) -> List<stream::OutputDown> {
        let channel = jig_protocol_worker_link::channel_limits(limits).expect("channel limits");
        let version = jig_protocol_worker_wire::VERSION;
        let accept = skein_channel::control_frame(&skein_channel::Control::Accept { version, features: 0 }, &channel)
            .expect("accept frame");
        let mut entries = List::uncapped();
        for kind in &schema.kinds {
            if kind.direction == skein_channel::Direction::FromInitiator {
                entries.push(skein_channel::Term { kind: kind.kind, largest: kind.largest }).expect("uncapped terms");
            }
        }
        let terms = skein_channel::control_frame(&skein_channel::Control::Terms { entries }, &channel)
            .expect("peer terms frame");
        let input = skein_lib::bytes::concat(&[accept.bytes(), terms.bytes()]);
        let mut remaining = input.as_ref();
        let mut out = Queue::uncapped();
        worker.link.fire(Time::ZERO, &mut out);
        let Request::Dial = out.pop().expect("first dial") else { panic!("first dial") };
        assert!(out.is_empty());
        let connection = Token::new(1);
        worker.link.down(Time::ZERO, Event::Dialled { connection }, &mut out);
        let mut writes = List::uncapped();
        let mut ready = false;
        for _ in 0_u8..32 {
            let Some(request) = out.pop() else { break };
            match request {
                Request::Lower { lower: Lower::Write(write), .. } => {
                    if let stream::OutputDown::Room { right, .. } = &write {
                        worker.link.down(
                            Time::ZERO,
                            Event::Lower {
                                connection,
                                event: LowerEvent::Write(stream::OutputUp::Settled {
                                    right: *right,
                                    outcome: stream::OutputOutcome::Granted,
                                }),
                            },
                            &mut out,
                        );
                    }
                    writes.push(write).expect("uncapped writes");
                }
                Request::Lower {
                    lower: Lower::Read(stream::Down::Demand { read: stream::Read::Fill(count), .. }),
                    ..
                } => {
                    if let Some((bytes, rest)) = remaining.split_at_checked(usize::try_from(count).expect("read count"))
                    {
                        let bytes = skein_lib::bytes::copy_of(bytes);
                        remaining = rest;
                        worker.link.down(
                            Time::ZERO,
                            Event::Lower { connection, event: LowerEvent::Read(stream::Up::Bytes(bytes)) },
                            &mut out,
                        );
                    }
                }
                Request::Lower { lower: Lower::Read(_), .. } => {}
                Request::Ready => ready = true,
                other => panic!("unexpected opening request: {other:?}"),
            }
        }
        assert!(out.is_empty());
        assert_eq!(remaining, b"");
        assert!(ready, "the terms complete the opening");
        let mut sent = 0_u8;
        for write in &writes {
            match write {
                stream::OutputDown::Send { .. } => sent = sent.checked_add(1).expect("bounded frames"),
                stream::OutputDown::Room { .. }
                | stream::OutputDown::Cancel { .. }
                | stream::OutputDown::Release { .. } => {}
            }
        }
        assert_eq!(sent, 2, "the credential statement and the received-kind terms");
        writes
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "the test appends a newline to the owner's schema text")]
    fn a_prepared_worker_states_each_prepared_layout_and_text() {
        use jig_protocol_worker_wire as wire;
        use temper_protocol_worker_wire::SCHEMA;
        let settings = fixtures::worker_settings();
        let agent = fixtures::worker_agent();
        let limits = fixtures::worker_limits();
        let files = fixtures::worker_files();
        let mut prepared = crate::worker_settings::prepare(&settings, &agent, &limits, &[]).expect("prepared bounds");
        assert_eq!(prepared.wires.jig, wire::spoken(&[]));
        // A distinct equivalent text proves construction uses the prepared description, not a fresh one.
        let application = prepared.wires.application.spoken.get_mut(0).expect("application wire");
        application.text = format!("{SCHEMA}\n").leak();
        let application = application.clone();
        let expected = prepared.wires.jig.clone();
        let table = prepared.schema.clone();
        let link = prepared.link;
        let mut worker =
            super::Worker::prepared(&settings, &agent, &limits, &files, fixtures::worker_runtime(), 7, prepared)
                .expect("prepared worker");
        let writes = opening(&mut worker, &link, &table);
        let channel_limits = jig_protocol_worker_link::channel_limits(&link).expect("channel limits");
        let mut found = None;
        for write in &writes {
            if let stream::OutputDown::Send { bytes, .. } = write {
                let (header, body) = bytes.split_at_checked(8).expect("channel frame header");
                let header = skein_channel::parse_header(header).expect("channel frame");
                if let Ok(skein_channel::Control::Open { credential, lowest, highest, .. }) =
                    skein_channel::decode_control(header.kind, body, &channel_limits)
                {
                    assert_eq!((lowest, highest), (wire::VERSION, wire::VERSION));
                    found = Some(
                        wire::Credential::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&credential))
                            .expect("credential"),
                    );
                    break;
                }
            }
        }
        let statement = found.expect("the worker sent the opening");
        assert_eq!(statement.wires.len(), 5);
        for (stated, spoken) in statement.wires.iter().zip(expected.iter().chain(core::iter::once(&application))) {
            assert_eq!(stated.name.as_ref(), spoken.name.as_bytes());
            assert_eq!(stated.layout, spoken.layout);
            assert!(
                stated.text.as_ref() == spoken.text.as_bytes(),
                "the opening carries {}’s prepared text",
                spoken.name
            );
        }
    }

    #[test]
    fn a_prepared_worker_keeps_its_table_and_opens_as_a_new_worker() {
        let settings = fixtures::worker_settings();
        let agent = fixtures::worker_agent();
        let limits = fixtures::worker_limits();
        let files = fixtures::worker_files();
        let prepared = crate::worker_settings::prepare(&settings, &agent, &limits, &[]).expect("prepared bounds");
        let bodies = jig_protocol_worker_wire::sizes::limits(&prepared.link.sizes).expect("codec limits");
        assert_eq!(prepared.schema, jig_protocol_worker_wire::schema(&bodies).expect("channel table"));
        let link_limits = prepared.link;
        let table = prepared.schema.clone();
        let mut worker =
            super::Worker::prepared(&settings, &agent, &limits, &files, fixtures::worker_runtime(), 7, prepared)
                .expect("prepared worker");
        let mut new = super::Worker::new(&settings, &agent, &limits, &files, fixtures::worker_runtime(), 7, &[])
            .expect("new worker");
        let expected = opening(&mut new, &link_limits, &table);
        assert_eq!(opening(&mut worker, &link_limits, &table), expected);

        let mut prepared = crate::worker_settings::prepare(&settings, &agent, &limits, &[]).expect("prepared bounds");
        for kind in prepared.schema.kinds.iter_mut() {
            if kind.direction == skein_channel::Direction::FromResponder {
                kind.largest = kind.largest.checked_sub(1).expect("nonempty body");
                break;
            }
        }
        let mut changed =
            super::Worker::prepared(&settings, &agent, &limits, &files, fixtures::worker_runtime(), 7, prepared)
                .expect("worker with changed receiving bound");
        assert_ne!(opening(&mut changed, &link_limits, &table), expected, "the supplied table sets the terms");
    }
}

#[cfg(test)]
mod figures_tests;
#[cfg(test)]
mod stopping_tests;

#[cfg(test)]
mod merge_tests {
    use jig_domain_link::{JobBound, JobKind};

    /// temper/docs/design/domain/worker/jobs.md.
    #[test]
    fn the_production_worker_declares_the_merge_kind() {
        let mut worker = crate::tests::fixtures::worker();
        let mut out = skein_lib::Queue::uncapped();
        temper_worker_domain::step(&mut worker.root, &worker.env, temper_worker_domain::Event::Ready, &mut out);
        let temper_worker_domain::Request::Hello { hello, .. } = out.pop().expect("worker hello") else {
            panic!("ready declares capabilities");
        };
        assert!(hello.jobs.contains(&JobBound {
            kind: JobKind(3),
            spec: 4_096,
            result: 512,
            deadline: skein_lib::Duration::from_secs(86_400)
        }));
    }

    /// temper/docs/design/domain/worker/jobs.md.
    #[test]
    fn the_production_workers_hello_declares_its_job_kinds() {
        use crate::tests::fixtures;
        let mut worker = fixtures::worker_with(&fixtures::hello_settings());
        let mut out = skein_lib::Queue::uncapped();
        temper_worker_domain::step(&mut worker.root, &worker.env, temper_worker_domain::Event::Ready, &mut out);
        let temper_worker_domain::Request::Hello { hello, .. } = out.pop().expect("worker hello") else {
            panic!("ready declares capabilities");
        };
        let day = skein_lib::Duration::from_secs(86_400);
        let short = skein_lib::Duration::from_secs(600);
        let expected = [
            (JobBound { kind: JobKind(1), spec: 16_384, result: 4_096, deadline: day }, b"prepare".as_slice(), true),
            (JobBound { kind: JobKind(3), spec: 4_096, result: 512, deadline: day }, b"merge", true),
            (JobBound { kind: JobKind(4), spec: 16_384, result: 8_192, deadline: day }, b"close", true),
            (JobBound { kind: JobKind(5), spec: 4_096, result: 8_192, deadline: day }, b"finish", false),
            (JobBound { kind: JobKind(6), spec: 4_096, result: 512, deadline: short }, b"head", true),
            (JobBound { kind: JobKind(7), spec: 131_072, result: 512, deadline: short }, b"write", true),
            (JobBound { kind: JobKind(8), spec: 131_072, result: 512, deadline: short }, b"publish ways", true),
            (JobBound { kind: JobKind(9), spec: 65_536, result: 4_096, deadline: day }, b"trial", false),
            (JobBound { kind: JobKind(10), spec: 16_384, result: 8_192, deadline: short }, b"land", true),
            (
                JobBound {
                    kind: JobKind(11),
                    spec: 4096,
                    result: 512,
                    deadline: skein_lib::Duration::from_secs(90_000),
                },
                b"warm",
                false,
            ),
        ];
        assert_eq!(hello.jobs.as_ref(), expected.map(|(bound, _, _)| bound));
        let kinds = crate::worker_settings::job_kinds();
        assert_eq!(kinds.len(), expected.len());
        for (kind, (bound, verb, delivers)) in kinds.iter().zip(expected) {
            assert_eq!(kind.bound, bound);
            assert_eq!(kind.verb.as_ref(), verb);
            assert_eq!(kind.delivers, delivers, "kind {:?}", bound.kind);
        }
    }
    #[test]
    fn prepare_is_declared_on_the_worker() {
        let bound = JobBound {
            kind: JobKind(1),
            spec: 16_384,
            result: 4_096,
            deadline: skein_lib::Duration::from_secs(86_400),
        };
        let mut worker = crate::tests::fixtures::worker();
        let mut out = skein_lib::Queue::uncapped();
        temper_worker_domain::step(&mut worker.root, &worker.env, temper_worker_domain::Event::Ready, &mut out);
        let temper_worker_domain::Request::Hello { hello, .. } = out.pop().expect("worker hello") else {
            panic!("hello");
        };
        assert_eq!(hello.jobs.first(), Some(&bound));
        let kinds = crate::worker_settings::job_kinds();
        let kind = kinds.first().expect("prepare");
        assert_eq!(kind.bound, bound);
        assert_eq!(kind.verb.as_ref(), b"prepare");
        assert!(kind.delivers);
    }
}
