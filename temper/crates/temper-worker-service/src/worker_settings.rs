//! The worker's checked construction bounds and payload sizes (protocol/service-routing.md, 2).
use crate::settings;
use alloc::boxed::Box;
use jig_protocol_config::{self as config, Path, Problems, What};
use jig_protocol_worker_link as link;
use skein_codec::schema::Schema;
use skein_io as io;
use skein_lib::Token;
use smith_host_protocol as host;
use temper_protocol_worker_wire::{self as payload, v1};
use temper_service_core::limits;
pub use temper_service_core::values::{grant_bytes, token_credential_bytes as credential_bytes};
use temper_worker_domain as root;

/// Git's operations, job files (one operation and its potential cancel per job), source inspection
/// and startup hook reads (each with a potential cancel), and the worker root's close.
/// One operation per hosted slot for resolving the program or managing the run directory;
/// the walk ends before the directory is made (temper/docs/design/domain/worker/reach.md, 3 and 5).
pub(crate) fn operations(git: &temper_worker_protocol_git::Limits, slots: u32) -> Option<u32> {
    let base = temper_worker_protocol_git::limits::operations(git)?
        .checked_add(5)?
        .checked_add(git.operations.checked_mul(2)?)?;
    base.checked_add(slots)?.checked_add(1)
}

/// Operations reserved by the process for the configured git component.
#[must_use]
pub fn configured_operations(git: &limits::GitComponent, slots: u32) -> Option<u32> {
    operations(&git_component(*git), slots)
}

/// The prepared wires and roots for the worker's link (protocol/wires.md, 4).
#[derive(Debug)]
pub struct Wires {
    pub jig: skein_lib::List<jig_protocol_worker_wire::Spoken>,
    pub application: jig_protocol_worker_wire::Application,
}

/// Every queue and component bound established before constructing a worker.
#[derive(Debug)]
pub struct Prepared {
    pub root: root::Limits,
    pub link: link::Limits,
    pub schema: skein_channel::Schema,
    pub wires: Wires,
    pub payload: v1::Limits,
    pub prefix: u64,
    pub address: io::Addr,
    pub agents_environment: Box<[Box<[u8]>]>,
}

impl Prepared {
    /// Retain the configured agent environment for repository warm hooks.
    #[must_use]
    pub fn with_agents_environment(
        mut self,
        entries: &[crate::startup::worker::application::EnvironmentEntry],
    ) -> Self {
        let count = u32::try_from(entries.len()).expect("bounded environment count");
        let mut environment = skein_lib::List::with_capacity(count);
        for (key, value) in entries {
            environment.push(skein_lib::bytes::concat(&[key, b"=", value])).expect("one binding per entry");
        }
        self.agents_environment = environment.into_boxed();
        self
    }
}

pub(crate) fn problem(member: &[u8], what: What) -> Problems {
    let mut problems = Problems::empty();
    problems.push(Path::root().member(b"workers").child(config::Segment::Index(0)).member(member), what);
    problems
}

/// Check the root, host adapter and link before any state is allocated.
pub fn prepare(
    worker: &settings::Worker,
    agent: &Agent,
    own: &Limits,
    schemas: &[Schema],
) -> Result<Prepared, Problems> {
    if !io::valid(&worker.jig.limits.as_ref().expect("checked worker limits").io) {
        return Err(problem(b"limits", What::Bound));
    }
    let address = match worker.jig.engine {
        config::Address::Addr(address) => address,
        config::Address::Host { .. } => return Err(problem(b"engine", What::Form)),
    };
    if !programs_valid(&agent.programs) {
        return Err(problem(b"agent", What::Bound));
    }
    let domain_limits = root_limits(worker, agent, own);
    if !root::valid(&domain_limits) {
        return Err(problem(b"limits", What::Bound));
    }
    host::Process::new(Token::new(0), &agent.limits, agent.host_limits.detail_bytes, agent.endpoints.clone())
        .or(Err(problem(b"agent", What::Bound)))?;
    let payload = payload_limits(own).ok_or(problem(b"limits", What::Bound))?;
    let link = link_limits(&worker.jig, &payload, own.peer.forges).ok_or(problem(b"limits", What::Bound))?;
    let bodies = jig_protocol_worker_wire::sizes::limits(&link.sizes).ok_or(problem(b"limits", What::Bound))?;
    let schema = jig_protocol_worker_wire::schema(&bodies).or(Err(problem(b"limits", What::Bound)))?;
    if !link::valid_with_schema(&link, &schema) {
        return Err(problem(b"limits", What::Bound));
    }
    let prefix = crate::tokens::worker(0).ok_or(problem(b"slots", What::Bound))?;
    worker.jig.slots.checked_mul(4).ok_or(problem(b"slots", What::Bound))?;
    worker
        .jig
        .limits
        .as_ref()
        .expect("checked worker limits")
        .core
        .accounts
        .accounts
        .checked_add(1)
        .ok_or(problem(b"limits", What::Bound))?;
    let bodies = &agent.limits.bodies;
    if credential_bytes(worker.jig.limits.as_ref().expect("checked worker limits").token)
        > bodies.credential_value_bytes
        || u32::try_from(smith_host_domain::SourceName::BYTES).expect("bounded source name") > bodies.program_value_name
    {
        return Err(problem(b"limits", What::Bound));
    }
    let wires = wires(&payload, schemas).or(Err(problem(b"limits", What::Bound)))?;
    Ok(Prepared {
        root: domain_limits,
        link,
        schema,
        wires,
        payload,
        prefix,
        address,
        agents_environment: Box::new([]),
    })
}

#[must_use]
pub fn root_limits(worker: &settings::Worker, agent: &Agent, own: &Limits) -> root::Limits {
    let jig = worker.jig.limits.as_ref().expect("checked worker limits");
    let mut host = jig.hub;
    host.slots = worker.jig.slots;
    let largest = payload::largest(&v1::CEILINGS).expect("schema ceilings fit the channel");
    host.application_ask_bytes = largest.ask;
    host.application_answer_bytes = largest.answer;
    root::Limits {
        tooling: tooling(worker.jig.slots, own.output, jig.link.output_chunk_bytes),
        host,
        checkout: checkout(own.checkout),
        agent: smith_host_domain::Limits { agents: worker.jig.slots, ..agent.host_limits },
        reply_bytes: agent.limits.bodies.host_reply_text,
        bounds: agent.bounds.clone(),
        stop_bound: worker.jig.stop_bound,
        drain: worker.jig.graces.drain,
        drain_grace: worker.jig.graces.drain_grace,
        after_grace: skein_lib::Duration::from_nanos(
            worker
                .jig
                .stop_bound
                .as_nanos()
                .saturating_sub(worker.jig.limits.as_ref().expect("checked worker limits").link.ping.as_nanos())
                .saturating_sub(worker.jig.limits.as_ref().expect("checked worker limits").link.silence.as_nanos())
                .saturating_sub(worker.jig.graces.grace.as_nanos()),
        ),
        watermark: root::WATERMARK,
    }
}

/// The worker accepts repository and path bytes only up to its checkout limits.
#[must_use]
pub fn payload_limits(own: &Limits) -> Option<v1::Limits> {
    let mut limits = payload::limits(&own.bounds())?;
    limits.job_spec_command = limits::TOOLING_PATH_BYTES;
    limits.job_spec_request = limits::TOOLING_FILE_BYTES;
    Some(limits)
}

/// Jig's link profile, with every temper part priced by the generated codec.
#[must_use]
pub fn link_limits(worker: &config::Worker, payload: &v1::Limits, forges: u32) -> Option<link::Limits> {
    link_limits_from(worker, worker.limits.as_ref()?, payload, forges)
}
pub(crate) fn link_limits_from(
    worker: &config::Worker,
    jig: &config::Limits,
    payload: &v1::Limits,
    forges: u32,
) -> Option<link::Limits> {
    let profile = jig.link;
    let sizes = temper_service_core::derived::worker_sizes(jig, worker.slots, payload, forges)?;
    Some(link::Limits {
        sizes,
        chunk: profile.chunk,
        room: jig.io.largest_room(),
        handshake: profile.handshake,
        ping: profile.ping,
        silence: profile.silence,
        stall: profile.stall,
        backoff: profile.backoff,
        ceiling: profile.ceiling,
        proved: profile.proved,
        grace: worker.graces.grace,
        busy: profile.busy,
    })
}

/// One retained declaration per recognized adapter, with each path at smith's bound.
fn programs_valid(programs: &[settings::Program]) -> bool {
    if programs.len() > 1 {
        return false;
    }
    for program in programs {
        for path in [&program.path, &program.directory] {
            if path.len() > settings::PROGRAM_PATH_BYTES || !path.starts_with(b"/") || path.contains(&0) {
                return false;
            }
        }
    }
    true
}

/// The worker's current texts and application roots, in opening order.
pub(crate) fn wires(limits: &v1::Limits, schemas: &[Schema]) -> Result<Wires, v1::Problem> {
    let application = payload::application(limits, schemas)?;
    Ok(Wires { jig: jig_protocol_worker_wire::spoken(schemas), application })
}

/// The application's wire is part of every worker's statement (protocol/wires.md, 4).
#[must_use]
pub fn credential(
    worker: &settings::Worker,
    secret: &[u8],
    application: jig_protocol_worker_wire::Application,
) -> link::Credential {
    link::Credential {
        opening: jig_protocol_worker_wire::Opening::Link,
        name: worker.jig.name.clone(),
        secret: config::secret(secret.into()),
        application,
    }
}

fn tooling(slots: u32, output: limits::Output, chunk_bytes: u32) -> temper_worker_domain::tooling::Limits {
    temper_worker_domain::tooling::Limits {
        file_bytes: limits::TOOLING_FILE_BYTES,
        tail_bytes: limits::TOOLING_LOG_BYTES,
        output: temper_worker_domain::tooling::OutputBounds {
            head_bytes: output.head_bytes,
            tail_bytes: output.tail_bytes,
            chunk_bytes,
            flush: skein_lib::Duration::from_millis(u64::from(output.flush_ms)),
        },
        path_bytes: limits::TOOLING_PATH_BYTES,
        jobs: slots,
        path: limits::TOOLING_PATH.into(),
    }
}

/// Translate the shared checkout envelope to the worker's domain (protocol/services.md, 5).
#[must_use]
pub fn checkout(limits: limits::Checkout) -> temper_worker_domain_checkout::Limits {
    temper_worker_domain_checkout::Limits {
        workspaces: limits.workspaces,
        preparations: limits.preparations,
        repositories: limits.repositories,
        name_bytes: limits.name_bytes,
        message_bytes: limits.message_bytes,
        conflicts: limits.conflicts,
        path_bytes: limits.path_bytes,
        remote_timeout: limits.remote_timeout,
        reds_read_ms: limits.reds_read_ms,
        rerun_processes: limits.rerun_processes,
        local_timeout: limits.local_timeout,
        facts: limits.facts,
    }
}

/// Translate the shared git envelope to the worker's protocol (protocol/services.md, 5).
#[must_use]
pub fn git_component(limits: limits::GitComponent) -> temper_worker_protocol_git::Limits {
    temper_worker_protocol_git::Limits {
        operations: limits.operations,
        stdout_bytes: limits.stdout_bytes,
        stderr_bytes: limits.stderr_bytes,
        read_bytes: limits.read_bytes,
        sweep_entries: limits.sweep_entries,
        sweep_bytes: limits.sweep_bytes,
    }
}

/// The worker's host profile and its declaration to the engine
/// (temper/docs/design/protocol/services.md, 3 and 5).
#[derive(Debug)]
pub struct Agent {
    /// Receiving run bounds, including the protocol's measured schema costs.
    pub run_limits: smith_domain_run::Limits,
    pub tool_payload: u32,
    pub programs: Box<[settings::Program]>,
    pub endpoints: smith_protocol_channel::Endpoints,
    pub limits: smith_host_protocol::Limits,
    pub bounds: jig_domain_link::Bounds,
    pub host_limits: smith_host_domain::Limits,
}

const _: () = assert!(
    temper_service_core::values::SOURCE_NAME_BYTES == smith_host_domain::SourceName::BYTES,
    "engine and worker source name bounds agree"
);

impl Agent {
    pub(crate) fn tool_payload(&self) -> u32 {
        self.tool_payload
    }
    pub(crate) fn host_ask_input(&self) -> u32 {
        self.limits.bodies.host_ask_input
    }
    pub(crate) fn host_reply_text(&self) -> u32 {
        self.limits.bodies.host_reply_text
    }
    pub(crate) fn turn_body(&self) -> u32 {
        self.limits.bodies.turn_body
    }
    pub(crate) fn outcome_bytes(&self) -> u64 {
        self.host_limits.outcome_bytes
    }
    /// The allowances and names checked by the engine (protocol/services.md, 3).
    #[must_use]
    pub fn declaration(&self) -> temper_service_core::agent::Declaration {
        let mut programs =
            skein_lib::List::with_capacity(u32::try_from(self.programs.len()).expect("bounded program declarations"));
        for program in &self.programs {
            programs.push(program.adapter.name().into()).expect("one name per program");
        }
        let mut endpoints = skein_lib::List::with_capacity(self.endpoints.entries().len());
        for endpoint in self.endpoints.entries() {
            endpoints.push(endpoint.name.clone()).expect("one name per endpoint");
        }
        temper_service_core::agent::Declaration {
            charter_bytes: self.host_limits.charter_bytes,
            tool_payload: self.tool_payload,
            host_ask_input: self.limits.bodies.host_ask_input,
            host_reply_text: self.limits.bodies.host_reply_text,
            turn_body: self.limits.bodies.turn_body,
            outcome_bytes: self.host_limits.outcome_bytes,
            run_limits: self.run_limits,
            programs: programs.into_boxed(),
            endpoints: endpoints.into_boxed(),
            bounds: self.bounds.clone(),
        }
    }
}

/// The worker's aggregate on the shared envelopes (protocol/services.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub checkout: limits::Checkout,
    pub output: limits::Output,
    pub git_component: limits::GitComponent,
    pub peer: limits::Peer,
}
impl Limits {
    #[must_use]
    pub fn shared(shared: limits::Shared) -> Self {
        Self {
            checkout: shared.checkout,
            output: shared.output,
            git_component: shared.git_component,
            peer: shared.peer,
        }
    }
    #[must_use]
    pub fn bounds(&self) -> payload::Bounds {
        temper_service_core::derived::checkout_bounds(&self.checkout, &self.peer)
    }
}
/// The worker's mirror of the close kind (protocol/services.md, 2).
pub const CLOSE_KIND: u32 = 4;
#[must_use]
pub fn close_bound() -> jig_domain_link::JobBound {
    jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(CLOSE_KIND),
        spec: limits::CLOSE_SPEC_BYTES,
        result: limits::CLOSE_RESULT_BYTES,
        deadline: limits::hook_job_deadline_limit(),
    }
}
/// Maximum encoded finish answer; changed names are a prefix of whole paths.
pub use temper_protocol_worker_wire::FINISH_RESULT_BYTES;
/// Maximum encoded kind-5 spec, including the repository-relative hook path.
pub use temper_protocol_worker_wire::FINISH_SPEC_BYTES;

/// The finish entry (domain/worker/jobs.md, 1).
#[must_use]
pub fn finish_bound() -> jig_domain_link::JobBound {
    jig_domain_link::JobBound {
        kind: temper_worker_domain::tooling::FINISH_KIND,
        spec: FINISH_SPEC_BYTES,
        result: FINISH_RESULT_BYTES,
        deadline: limits::hook_job_deadline_limit(),
    }
}

/// The worker's head kind (temper/docs/design/domain/worker/jobs.md, 2).
#[must_use]
pub fn head_bound() -> jig_domain_link::JobBound {
    jig_domain_link::JobBound {
        kind: temper_worker_domain::tooling::HEAD_KIND,
        spec: 4_096,
        result: 512,
        deadline: skein_lib::Duration::from_secs(600),
    }
}

/// The worker's write kind (temper/docs/design/domain/worker/jobs.md, 2).
#[must_use]
pub fn write_bound() -> jig_domain_link::JobBound {
    jig_domain_link::JobBound {
        kind: temper_worker_domain::tooling::WRITE_KIND,
        spec: temper_protocol_worker_wire::WRITE_SPEC_BYTES,
        result: 512,
        deadline: skein_lib::Duration::from_secs(600),
    }
}

/// The worker's standalone publish ways kind (temper/docs/design/domain/worker/jobs.md, 1).
#[must_use]
pub fn publish_ways_bound() -> jig_domain_link::JobBound {
    jig_domain_link::JobBound { kind: temper_worker_domain::tooling::PUBLISH_WAYS_KIND, ..write_bound() }
}

/// The worker's trial declaration (temper/docs/design/domain/worker/jobs.md, 2).
#[must_use]
pub fn trial_bound() -> jig_domain_link::JobBound {
    jig_domain_link::JobBound {
        kind: temper_worker_domain::tooling::TRIAL_KIND,
        spec: temper_protocol_worker_wire::TRIAL_SPEC_BYTES,
        result: temper_protocol_worker_wire::TRIAL_RESULT_BYTES,
        deadline: limits::hook_job_deadline_limit(),
    }
}

/// The leased landing job's declaration (temper/docs/design/domain/worker/jobs.md, kind 10).
#[must_use]
pub fn land_bound() -> jig_domain_link::JobBound {
    use temper_protocol_worker_wire::{LAND_DEADLINE_SECONDS, LAND_RESULT_BYTES, LAND_SPEC_BYTES};
    jig_domain_link::JobBound {
        kind: temper_worker_domain::tooling::LAND_KIND,
        spec: LAND_SPEC_BYTES,
        result: LAND_RESULT_BYTES,
        deadline: skein_lib::Duration::from_secs(LAND_DEADLINE_SECONDS),
    }
}

/// The warm declaration (temper/docs/design/domain/worker/jobs.md, 2, kind 11).
#[must_use]
pub fn warm_bound() -> jig_domain_link::JobBound {
    use skein_lib::Duration;
    use temper_protocol_worker_wire::{WARM_RESULT_BYTES, WARM_SPEC_BYTES};
    use temper_worker_domain::{tooling::WARM_KIND, warm::UPDATE_SECONDS};
    jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(WARM_KIND),
        spec: WARM_SPEC_BYTES,
        result: WARM_RESULT_BYTES,
        deadline: limits::hook_job_deadline_limit().saturating_add(Duration::from_secs(UPDATE_SECONDS)),
    }
}

/// The worker's declared kinds, ascending (protocol/services.md, 5).
#[must_use]
pub fn job_kinds() -> Box<[temper_worker_domain::tooling::Kind]> {
    Box::new([
        temper_worker_domain::tooling::Kind {
            bound: limits::prepare_bound(),
            verb: b"prepare".as_slice().into(),
            delivers: true,
        },
        temper_worker_domain::tooling::Kind {
            bound: limits::merge_bound(),
            verb: b"merge".as_slice().into(),
            delivers: true,
        },
        temper_worker_domain::tooling::Kind { bound: close_bound(), verb: b"close".as_slice().into(), delivers: true },
        temper_worker_domain::tooling::Kind {
            bound: finish_bound(),
            verb: b"finish".as_slice().into(),
            delivers: false,
        },
        temper_worker_domain::tooling::Kind { bound: head_bound(), verb: b"head".as_slice().into(), delivers: true },
        temper_worker_domain::tooling::Kind { bound: write_bound(), verb: b"write".as_slice().into(), delivers: true },
        temper_worker_domain::tooling::Kind {
            bound: publish_ways_bound(),
            verb: b"publish ways".as_slice().into(),
            delivers: true,
        },
        temper_worker_domain::tooling::Kind { bound: trial_bound(), verb: b"trial".as_slice().into(), delivers: false },
        temper_worker_domain::tooling::Kind { bound: land_bound(), verb: b"land".as_slice().into(), delivers: true },
        temper_worker_domain::tooling::Kind { bound: warm_bound(), verb: b"warm".as_slice().into(), delivers: false },
    ])
}
