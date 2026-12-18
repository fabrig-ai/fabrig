//! Root forge stories with its durable store and the independent fake Forgejo.
use crate as temper_engine_domain_world;
use crate::forge_routes as paths;
use crate::journal_limits as journal;
use crate::oracle::config::fixture_checks;
use crate::starting;
use jig_domain_authority as authority;
use jig_domain_core::documents;
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::test_access;
use jig_domain_host as host;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Time, Token, Wall};
use skein_world::inspect::Inspection;
use std::collections::{BTreeMap, VecDeque};
use temper_engine_domain as engine;
use temper_engine_domain::{Delivery, Key, Record};
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::protocol::{self, Protocol};
use temper_engine_domain_world::{store::Store, walking};
use temper_engine_forge_world::{self as forge_world, translate};
use temper_protocol_worker_wire::v1::{self as worker_wire, Record as WorkerRecord};

#[path = "restarts.rs"]
pub mod restarts;
mod work_path;

// The world models one reconnecting peer. Its declaration survives the engine,
// but its hosted attempts are taken from the current cut, not the old hello.
struct OraclePeer {
    channel: Token,
    worker: u32,
    hello: jig_domain_link::Hello,
}

impl OraclePeer {
    fn reconnect(&self, hosting: Box<[jig_domain_link::Hosting]>) -> engine::Event {
        engine::Event::Worker(engine::WorkerInput::Link {
            channel: self.channel,
            link: engine::Link::Hello { worker: self.worker, hello: reconnect_hello(&self.hello, hosting) },
        })
    }
}

fn reconnect_hello(hello: &jig_domain_link::Hello, hosting: Box<[jig_domain_link::Hosting]>) -> jig_domain_link::Hello {
    jig_domain_link::Hello {
        jobs: hello.jobs.clone(),
        reads_usage: hello.reads_usage,
        models: hello.models,
        bounds: hello.bounds.clone(),
        stop_bound: hello.stop_bound,
        slots: hello.slots,
        workstreams: hello.workstreams.clone(),
        hosting,
        fresh: false,
        application: Box::new([]),
    }
}

// in the connector's fixture output cohorts.
const FORGE_OUTPUT: u32 = 80;

// A live result's label is 17 bytes, its separator 2, and its two task numbers at most 20 each.
const RESULT_MESSAGE_BYTES: u32 = 59;

// Writes for the forge change world with no landing members.
const EMPTY_LANDING_WRITES: u32 = 8_696;

// Writes for the twelve-task forge change and landing worlds.
const CHANGE_WRITES: u32 = 8_698;

// Writes for the twelve-task forge change world with eight fleet slots.
const EIGHT_SLOT_FORGE_WRITES: u32 = 8_730;

// Writes for the forge worlds using the deployment's effective limits.
const DEPLOYMENT_FORGE_WRITES: u32 = 12_288;

// The world's existing bound for a durable round trip (until).
const STEPS: u32 = 200;

// Writes for the stock forge world before deployment limits are applied.
const STOCK_FORGE_WRITES: u32 = 9_754;

// Holds the stock goal agent's instructions, four parts and resolved model.
const STOCK_RUN_BYTES: u32 = 32_768;

/// The world's own charter for the settings family, distinct from the stock charters.
pub const SETTINGS_CHARTER: u32 = 19;

/// The settings family's tools run on a world's charter (temper/docs/design/testing/checks.md, 4).
pub fn add_settings_charter(defaults: &mut jig_domain_core::settings::Defaults) {
    const SETTINGS_TEMPLATE: u32 = 12;
    let mut charter = defaults.charters[0].clone();
    charter.number = SETTINGS_CHARTER;
    charter.name = None;
    charter.policy.tools = tasks::Tools(1_920);
    charter.policy.instructions = b"Read and propose settings.".as_slice().into();
    let mut charters = defaults.charters.clone().into_vec();
    charters.push(charter);
    defaults.charters = charters.into_boxed_slice();
    let mut template = defaults.templates[0].clone();
    template.number = SETTINGS_TEMPLATE;
    template.name = None;
    template.shown = b"settings".as_slice().into();
    template.executor = people::TemplateExecutor::Charter(SETTINGS_CHARTER);
    let mut templates = defaults.templates.clone().into_vec();
    templates.push(template);
    defaults.templates = templates.into_boxed_slice();
    let policy = &mut defaults.policies.get_mut(&1).expect("world's policy 1").policy;
    for authority in std::iter::once(&mut defaults.rules.ceiling)
        .chain(std::iter::once(&mut policy.ceiling))
        .chain(policy.roles.iter_mut().map(|role| &mut role.authority))
    {
        if authority.delegation.tasks != 0 {
            let mut kinds = authority.delegation.kinds.clone().into_vec();
            // The settings agent takes the standing role's unused authority place in this world.
            kinds.retain(|kind| *kind != authority::Executor::Charter(13));
            kinds.push(authority::Executor::Charter(SETTINGS_CHARTER));
            authority.delegation.kinds = kinds.into_boxed_slice();
        }
    }
}

/// Which outward write’s decoded answer the story retains.
#[derive(Clone, Copy)]
pub enum HoldWrite {
    All,
    Merge,
    Update,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CallError {
    pub call: Box<[u8]>,
    pub text: Box<[u8]>,
}

#[expect(clippy::struct_excessive_bools, reason = "independent outside fault and observation switches remain explicit")]
pub struct World {
    /// Seeded engine faults; absent in all existing stories.
    pub restarts: Option<restarts::Injector>,
    pub(crate) workload_deadlines: Option<crate::outcome::Deadlines>,
    restart_calls: Option<Vec<(fake::Event, fake::Config)>>,
    checks: crate::checks::Checks,
    inspection: Inspection,
    /// Optional bounds sweep, sampled at every checked quiet point.
    pub(crate) bounds: Option<(Vec<skein_world::faults::Kind>, skein_world::faults::FaultLedger)>,
    iteration: u64,
    /// Off, a quiet point is not inspected (`quiet_checks`).
    checks_on: bool,
    pub ends: crate::ends::Ends,
    idle_revision: Option<(u64, Option<Time>)>,
    // Root revision, last valid time (no bound if None), and landing hold.
    checked_quiet: Option<(u64, Option<Time>, bool)>,
    auto_prepare: bool,
    restart_config: engine::Config,
    landing_files: BTreeMap<u32, crate::oracle::config::ProjectFiles>,
    /// Delivered forge documents, including updates to a live watch.
    pub oracle_documents: Vec<(Token, forge_top::Document)>,
    /// Ways documents delivered to the same watch as the home's method moves.
    pub ways_documents: Vec<(Token, engine::ways::WaysDocument)>,
    pub watch_ends: Option<Vec<(Token, jig_domain_views::End)>>,
    pub watch_refusals: Option<Vec<(Token, jig_domain_core::WatchRefusal)>>,
    /// Delivered deployment forge rows, including updates to a live watch.
    pub forges_documents: Vec<(Token, forge_top::Forges)>,
    /// Delivered deployment worker bases, including updates to a live watch.
    pub bases_documents: Vec<(Token, Box<[engine::BaseRow]>)>,
    /// Core query documents, including parts-watch updates.
    pub documents: Vec<(Token, jig_domain_core::documents::Document)>,
    /// Answers to milestone totals reads at the party boundary.
    pub milestone_reads: Vec<Option<forge_top::MilestoneTotals>>,
    pub need_reads: Vec<(ReplyTo, Box<temper_client_protocol_wire::v1::NeedPart>)>,
    pub finding_reads: Vec<Option<Box<forge_top::FindingAnswer>>>,
    copy_reads: Vec<(ReplyTo, Option<Box<forge_top::CopyView>>)>,
    pub chats_reads: Vec<(ReplyTo, forge_top::Chats)>,
    pub view_reads: Vec<(ReplyTo, Box<engine::ways::View>)>,
    pub documents_reads: Vec<(ReplyTo, engine::ForgeReadAnswer)>,
    pub handed_file_reads: Vec<(ReplyTo, engine::HandedFileResult)>,
    pub held_file_reads: Option<Vec<engine::Event>>,
    oracle_watcher: u64,
    broken: bool,
    oracle_running: bool,
    oracle_peer: Option<OraclePeer>,
    creating: jig_test_profile::fixtures::Creating,
    pub root: engine::Domain,
    pub env: Env<engine::Limits>,
    pub out: Queue<engine::Request>,
    pub events: VecDeque<engine::Event>,
    /// Let a story inspect and fault note answers before they reach the root.
    pub defer_note_answers: bool,
    /// A story can withhold application note pages while a procedure reads its report.
    pub held_application_notes: Option<Vec<engine::Event>>,
    pub store: Store,
    /// Task row keys saved by the most recent tick's durable transaction.
    pub changed_tasks: Vec<Key>,
    pub fake: fake::Domain,
    pub fake_env: Env<fake::Config>,
    /// The GitHub forges' setup, over the fake forge's Apps (`forge_setup`).
    pub setup: Box<crate::forge_setup::ForgeSetup>,
    fake_out: Queue<fake::Request>,
    branch_hooks: bool,
    primary_pull_news: bool,
    pub pending: BTreeMap<Token, skein_forge::api::Op>,
    pending_repositories: BTreeMap<Token, Box<[u8]>>,
    /// Physical reply rights are never reused, even when a process restarts.
    wire_calls: BTreeMap<Token, Token>,
    pub(crate) located_names: BTreeMap<u32, Box<[u8]>>,
    run_repositories: BTreeMap<Token, Box<[u8]>>,
    pub forge_calls: u32,
    pub forge_reads: Option<Vec<(Token, skein_forge::api::Read)>>,
    pub scripted_forge_reads: Vec<(skein_forge::api::Read, Result<skein_forge::api::Answer, skein_forge::api::Error>)>,
    /// Attempt times for persistent scripted read faults, when a story observes retry spacing.
    pub scripted_forge_attempts: Option<Vec<(Time, skein_forge::api::Read)>>,
    pub adopted: Vec<forge_top::ApplicationOutcome>,
    pub links: crate::link::Links,
    pub link_answers: Vec<(Token, forge_top::LinkAccountAnswer)>,
    pub work_answers: Option<Vec<(Token, engine::ApplicationAnswer)>>,
    pub ways_reads: Vec<engine::WorkWays>,
    pub ways_batches: Vec<(ReplyTo, Box<engine::WaysBatchAnswer>)>,
    /// Durable limit-setting words at the service face.
    pub limit_settings: Vec<engine::Request>,
    pub follow_answers: Vec<Option<Box<[u8]>>>,
    pub finding_triages: Vec<forge_top::TriageFindingAnswer>,
    pub signed_in: Option<u64>,
    pub web_replies: Vec<people::Reply>,
    pub assigned: Vec<engine::Assignment>,
    /// Assignments queued at the engine boundary, not yet received by a worker.
    pub held_assignments: Option<Vec<engine::Assignment>>,
    pub jobs: Vec<host::JobAssignment>,
    /// The channel each job assignment was delivered on, by its run.
    pub job_channels: std::collections::BTreeMap<u64, Token>,
    push_answers: BTreeMap<u64, host::AskAnswer>,
    pub job_workspaces: BTreeMap<u64, engine::ForgeWorkspace>,
    /// Inbox messages delivered after an assignment, as a real worker receives them.
    pub delivered_messages: BTreeMap<(u64, u64), Vec<u64>>,
    pub answers: Vec<temper_engine_domain::CallAnswer>,
    /// Error text received by the scripted worker, paired with its call name.
    pub call_errors: Vec<CallError>,
    /// Notices appended to the fake renderer's ordinary successful answer.
    pub call_notices: Vec<Box<[u8]>>,
    pub reads: Vec<(ReplyTo, jig_domain_core::reads::Answer)>,
    pub panels: Vec<(Token, forge_top::Panel)>,
    pub approvals: Vec<(Token, engine::Approvals)>,
    pub protocol: Protocol,
    pub immediate: VecDeque<engine::Event>,
    /// The funding period sent to this process's root, once it is ready.
    period: Option<u64>,
    period_budget: u64,
    pub fail_job_reads: bool,
    comparisons_too_large: bool,
    fail_tree_reads: bool,
    fail_temper_reads: bool,
    /// Refuse the named section reads while a repair is preparing.
    pub fail_brief_reads: Option<(bool, bool, skein_forge::api::Error)>,
    /// Lose access on each repair brief's item read and reconnect before other reads.
    pub interrupt_repair_briefs: bool,
    slow_brief_reads: bool,
    /// Refuse pull file sides at the client answer bound.
    pub files_too_large: bool,
    /// Delay comparisons independently of the other brief reads.
    pub comparison_delay: Option<Duration>,
    /// A branch whose reads take twenty seconds, each decided when it is sent.
    pub slow_branch: Option<Box<[u8]>>,
    pub slow_branch_latency: Duration,
    /// Delay the review diff independently of the change's fresh checks.
    pub review_files_delay: Option<Duration>,
    /// Delay each failed job's log independently of checks and pull reads.
    pub job_read_delay: Option<Duration>,
    /// Delay checks only while a repair is preparing, not while discovering its failure.
    pub repair_checks_delay: Option<Duration>,
    gate: paths::Gate,
    pub held_reads: Option<Vec<engine::Request>>,
    /// Pause a preliminary accept after its landing checkpoint is durable.
    pub held_milestone_starts: Option<Vec<engine::Event>>,
    pub hold_reads_at_any_step: bool,
    /// Hold one admitted forge read belonging to this change's step.
    pub hold_read_for: Option<u64>,
    pub busy_reads: bool,
    /// Answer every engine forge call before it reaches the peer.
    pub unavailable: bool,
    pub unavailable_calls: Vec<skein_forge::api::Op>,
    /// Fail every issue-creation find; ordinary fresh listings still answer.
    pub fail_issue_finds: bool,
    pub failed_issue_finds: u32,
    /// Source comparisons withheld before their terminal, including across a cold restart.
    pub held_comparisons: Option<Vec<engine::Request>>,
    /// An unusable comparison must conservatively keep a source landing.
    pub fail_comparisons: bool,
    pub merges: u32,
    pub writes: Vec<skein_forge::api::Write>,
    pub repository_writes: Vec<(skein_forge::api::Repository, skein_forge::api::Write)>,
    /// Hold decoded write answers after the independent forge has made the effect.
    pub hold_write_answers: Option<HoldWrite>,
    /// Lose the indicated issue closure before it reaches the fake forge.
    pub lose_issue_close: Option<u64>,
    pub lost_issue_close: Option<skein_forge::api::Write>,
    pub held_write_answers: Vec<engine::Event>,
    /// Serve a lagging pull head while the branch reads remain current.
    pub lagging_pull_head: Option<skein_forge::api::Commit>,
    /// Hold final ancestry answers across the root's settling boundary.
    pub hold_ancestry_answers: bool,
    pub held_ancestry_answers: Vec<engine::Event>,
    /// Timeouts before dispatch: the caller cannot know the write was never made.
    pub lose_writes: u32,
    pub lose_issue_write: Option<Box<[u8]>>,
    /// Lose only merges in transit while other trains and projections continue.
    pub lose_merges: u32,
    /// Pause a merge before it reaches the forge, to race a goal's delivery.
    pub held_merge_calls: Option<Vec<engine::Request>>,
    /// Forgejo answers divergent fast-forward-only merges 500, a lost answer.
    pub forgejo_merge_divergence: bool,
    pub fail_issue_writes: bool,
    pub fail_open_writes: bool,
    /// Limit the permanent open refusal to one repository; None means every one.
    pub fail_open_in: Option<skein_forge::api::Repository>,
    pub issue_write_times: Vec<Wall>,
    /// The durable commit number observed when the root drained.
    pub drained: Option<u64>,
    /// Each restart notice paired with the durable decision observed before it.
    pub restarting: Vec<(Duration, u64)>,
    pub unsettled: Vec<engine::Unsettled>,
    pub busy_calls: u32,
    /// Time per normal tick; short-stall stories can drive reads with less shell latency.
    pub tick_interval: Duration,
    forge_resume_on_tick: bool,
    /// Opt-in worker answer acknowledgements for settlement stories.
    pub acknowledgements: Option<Vec<(u64, u64)>>,
    /// Scripted worker terminals retained until the engine acknowledges them.
    worker_answers: BTreeMap<(u64, u64), (Token, tasks::End)>,
}

/// What differs between a fresh world and a fork of one; the rest is the same everywhere.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the world's own independent switches, carried to its one field list"
)]
struct Parts {
    restart_config: engine::Config,
    landing_files: BTreeMap<u32, crate::oracle::config::ProjectFiles>,
    limits: engine::Limits,
    now: Time,
    wall: Wall,
    store: Store,
    fake: fake::Domain,
    fake_env: Env<fake::Config>,
    branch_hooks: bool,
    primary_pull_news: bool,
    auto_prepare: bool,
    gate: paths::Gate,
    period_budget: u64,
    checks_on: bool,
}

/// A quiet world's durable state: `World::snapshot` keeps it, `World::from_snapshot` opens a world over it.
/// It holds no world, so it crosses threads.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the world's own independent switches, carried to its one field list"
)]
pub struct Snapshot {
    restart_config: engine::Config,
    landing_files: BTreeMap<u32, crate::oracle::config::ProjectFiles>,
    limits: engine::Limits,
    now: Time,
    wall: Wall,
    store: crate::store::Snapshot,
    fake_image: Box<[u8]>,
    fake_now: Time,
    fake_wall: Wall,
    fake_config: fake::Config,
    branch_hooks: bool,
    primary_pull_news: bool,
    auto_prepare: bool,
    gate: paths::Gate,
    period_budget: u64,
    checks_on: bool,
}

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Snapshot>();
};

/// Room for a goal, its changes and their foremen (domain/forge/change/questions.md, 1).
#[derive(Clone, Copy)]
pub struct GoalQuestionRoom {
    pub tasks: u32,
    pub inbox_bytes: u32,
    pub dependencies: Option<u32>,
}

#[derive(Clone, Default)]
#[expect(clippy::struct_excessive_bools, reason = "stories independently configure landing rules, kind and authority")]
pub struct StoryLimits {
    /// The workload's independent scheduling stream, before the fake forge is seeded.
    pub scheduling_seed: Option<u64>,
    /// Deliver the home forge's branch webhooks instead of leaving news to the script.
    pub branch_hooks: bool,
    /// Gather startup edits before constructing either the store or the root.
    pub second_project: bool,
    /// The machine's places, where a story makes GitHub forges (`Making::New`).
    pub machine: Option<forge_top::Machine>,
    pub forge_entries: Option<u32>,
    pub forge_holds: Option<u32>,
    pub task_holdings: Option<u32>,
    pub forge_pending: Option<u32>,
    pub sign_ins: Option<u32>,
    pub forge_calls: Option<u32>,
    pub forge_rate: Option<u32>,
    pub forge_rows: Option<u32>,
    pub decided_per_project: Option<u32>,
    pub forge_resources: Option<u32>,
    pub forge_repositories: Option<u32>,
    pub forge_resources_per_task: Option<u32>,
    pub forge_tasks: Option<u32>,
    /// Workers configured before startup; individual hellos still admit them.
    pub worker_settings: Option<Box<[jig_domain_core::settings::WorkerSetting]>>,
    pub close_kind: Option<bool>,
    pub prepare_job: bool,
    pub head_job: bool,
    pub land_job: bool,
    pub write_job: bool,
    pub publish_job: bool,
    pub trial_job: bool,
    pub warm_job: bool,
    /// Expose the stock ways through the world's small scripted charters and templates.
    pub scripted_ways: bool,
    /// A scripted goal's method is present at the fake home's first revision.
    pub goal_files: &'static [(&'static [u8], &'static [u8])],
    pub goal_report_words: Option<u32>,
    pub goal_closer: bool,
    pub goal_question_room: Option<GoalQuestionRoom>,
    /// Ceiling for a scripted change tree deeper than the default four levels.
    pub delegation_depth: Option<u32>,
    pub landing_attempts: Option<u8>,
    pub landing_deployment: Option<Box<[engine::LandingRule]>>,
    /// Leave the home without the fixture's landing file so it reads the stock rules.
    pub omit_landing_fixture: bool,
    pub project_landing: Option<(u32, temper_landing_fixtures::ProjectLanding)>,
    pub project_policy: Option<jig_domain_core::ConfiguredPolicy>,
    pub settings_owner: Option<people::IdentityKey>,
    pub forge_pages: Option<&'static [u8]>,
    /// Scripted task trees may dispatch workflow checks without an authority proposal.
    pub workflow_dispatch: bool,
    /// Opened changes make their own branch from a person's pushed source.
    pub create_branches: bool,
    /// Tool families granted by the deployment and project for this story.
    pub tools: Option<u64>,
    /// Scalar note scopes and a resource scope held by the parent in narrowing stories.
    pub notes: Option<authority::Scopes>,
    /// The chat may delegate to its owner's role before goal narrowing.
    pub person_executor: bool,
    /// Additional project roles the world's delegation ceilings can address.
    pub person_roles: &'static [u32],
    /// The project policy includes maintainer and member roles, without adding landing rules.
    pub collaborator_roles: bool,
    /// An external procedure makes a change through its committed batch.
    pub procedure_batch: bool,
    pub tier: Option<crate::tier_runs::Tier>,
    pub turn: bool,
    pub omit_prepare: bool,
    pub omit_landing_grant: Option<u16>,
    pub refuse_prepare: bool,
    pub dispatch_passes: Option<u32>,
    /// A dispatch fails the test ids listed in this file at its candidate.
    pub dispatch_tests: Option<&'static [u8]>,
    pub dispatch_by_test: bool,
    pub across: bool,
    pub library_gate_latency: Option<Duration>,
    pub landing_gate_latency: Option<Duration>,
    /// Zero stages a waiting batch under the operator hold, with a one-member engine limit.
    pub landing_members: Option<u32>,
    pub landings: Option<u32>,
    pub batch: Option<u16>,
    pub slots: Option<u32>,
    /// How many workers the fleet configures.
    pub workers: Option<u32>,
    pub tasks: Option<u32>,
    /// Cached party requests retained while a full live-task room is exercised.
    pub party_requests: Option<u32>,
    /// Keep a story's party receipts across its cold reads.
    pub request_retention: Option<Duration>,
    pub authority_batch: Option<u32>,
    pub authority_segments: Option<u32>,
    pub tasks_batch: Option<u32>,
    pub tasks_dependencies: Option<u32>,
    pub task_delegates: Option<u32>,
    pub tree_tasks: Option<u32>,
    pub inbox_messages: Option<u32>,
    pub inbox_bytes: Option<u32>,
    /// Larger diagnostics use the runtime task and authority bounds in the store codec too.
    pub message_bytes: Option<u32>,
    /// News fixtures size the task's result without enlarging the transcript carrier.
    pub message_result_bytes: Option<u32>,
    pub message_inbox_bytes: Option<u32>,
    pub subscriptions: Option<u32>,
    pub inbox_recipients: Option<u32>,
    pub call_records: Option<u32>,
    pub brief: Option<engine::BriefLimits>,
    pub stall: Option<Duration>,
    pub runner_wait: Option<Duration>,
    pub news: Option<Duration>,
    pub question_wait: Option<Duration>,
    pub spec_bytes: Option<u32>,
    pub result_bytes: Option<u32>,
    pub forge_charter: Option<u32>,
    pub applications: Option<u32>,
    pub forge_commits: Option<u32>,
    /// Files accumulated by the workload's disjoint edits on main.
    pub forge_files: Option<u32>,
    /// Collaborators admitted by the fake repository at setup.
    pub forge_users: Option<u32>,
    /// A complete CI diagnostic and its metadata may exceed the tiny client's answer.
    pub forge_answer_bytes: Option<u32>,
    /// The peer's pull bodies may exceed the issue-projection bound in landing stories.
    pub forge_body_bytes: Option<u32>,
    /// Saved and delivered producer branches may coexist with landing branches.
    pub forge_branches: Option<u32>,
    pub forge_statuses: Option<u32>,
    pub forge_peer_repositories: Option<u32>,
    pub forge_peer_calls: Option<u32>,
    /// CI contexts whose real fake-forge jobs run at every pushed head.
    pub ci_contexts: Option<&'static [&'static [u8]]>,
    /// The primary repository sends its pull news rather than waiting on the poll.
    pub primary_pull_news: bool,
    pub kinds: bool,
    pub follow_ways: bool,
    /// Two stock standing roles with the world's scripted model, beside a tier.
    pub standing_roles: bool,
    pub questions: Option<u32>,
    pub merge_kind: bool,
    pub merge_spec_bytes: Option<u32>,
    pub resolutions: Option<u32>,
    pub repairs: Option<u32>,
    pub merge_authority: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Until {
    Ready,
    /// The root can park and the fake has no answer still scheduled.
    ForgeReplies,
    SignedIn,
    Adopted,
    Assigned,
    Subscribed,
    News,
    Read,
    Effect,
    Delegated,
    SecondAssignment,
}

fn declare_close_kind(config: &mut engine::Config, limits: &mut engine::Limits, authority: bool) {
    // Make room for the contract and the inbox's reserved delegate results,
    // without changing what the workers advertise for placement.
    limits.tasks.spec_bytes = 16_384;
    let result = limits.tasks.result_bytes.max(temper_engine_service_vocabulary::limits::CLOSE_RESULT_BYTES);
    let growth = result - limits.tasks.result_bytes;
    limits.tasks.result_bytes = result;
    limits.tasks.inbox_bytes += growth * limits.tasks.inbox_messages;
    limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(result);
    limits.journal.result_bytes = limits.journal.result_bytes.max(result);
    let mut jobs = config.core.jobs.to_vec();
    jobs.push(temper_engine_service_vocabulary::limits::close_bound());
    config.core.jobs = jobs.into_boxed_slice();
    if authority {
        let kinds = &mut config.core.defaults.rules.ceiling.delegation.kinds;
        let mut extended = kinds.to_vec();
        if !extended.contains(&authority::Executor::Job(forge_top::CLOSE_KIND)) {
            extended.push(authority::Executor::Job(forge_top::CLOSE_KIND));
        }
        let count = u32::try_from(extended.len()).expect("fixture executor count");
        limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(count);
        limits.authority.executors = limits.authority.executors.max(count);
        *kinds = extended.into_boxed_slice();
        for project in &mut config.core.seed_projects {
            project.policy.policy.ceiling.delegation.kinds.clone_from(kinds);
            project.policy.policy.roles[0].authority.delegation.kinds.clone_from(kinds);
        }
    }
    limits.documents = paths::document_limits(limits.documents, limits);
}

pub fn configure_change_job(
    config: &mut engine::Config,
    limits: &mut engine::Limits,
    bound: jig_domain_link::JobBound,
) {
    limits.tasks.spec_bytes = limits.tasks.spec_bytes.max(bound.spec);
    let result = limits.tasks.result_bytes.max(bound.result);
    let growth = result - limits.tasks.result_bytes;
    limits.tasks.result_bytes = result;
    limits.tasks.inbox_bytes += growth * limits.tasks.inbox_messages;
    limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(result);
    limits.journal.result_bytes = limits.journal.result_bytes.max(result);
    let mut jobs = config.core.jobs.to_vec();
    jobs.push(bound);
    config.core.jobs = jobs.into_boxed_slice();
    let kinds = &mut config.core.defaults.rules.ceiling.delegation.kinds;
    let mut extended = kinds.to_vec();
    if !extended.contains(&authority::Executor::Job(bound.kind.0)) {
        extended.push(authority::Executor::Job(bound.kind.0));
    }
    if bound.kind.0 == forge_top::TRIAL_KIND {
        extended.push(authority::Executor::Procedure(forge_top::FLAKE_TRIALS_CODE));
    }
    if bound.kind.0 == forge_top::WARM_KIND {
        extended.push(authority::Executor::Procedure(forge_top::WARM_CODE));
    }
    let count = u32::try_from(extended.len()).expect("fixture executors");
    limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(count);
    limits.authority.executors = limits.authority.executors.max(count);
    *kinds = extended.into_boxed_slice();
    for project in &mut config.core.seed_projects {
        project.policy.policy.ceiling.delegation.kinds.clone_from(kinds);
        project.policy.policy.roles[0].authority.delegation.kinds.clone_from(kinds);
    }
    limits.documents = paths::document_limits(limits.documents, limits);
}

fn configures_trial_jobs(config: &engine::Config) -> bool {
    config.core.jobs.iter().any(|bound| bound.kind.0 == forge_top::TRIAL_KIND)
}

pub fn fit_close_carriers(limits: &mut engine::Limits) {
    let carrier = u32::try_from(engine::row_bound(limits).expect("close task row bound"))
        .expect("close task row fits a fixture carrier")
        .max(65_536);
    limits.journal.transcript_bytes = limits.journal.transcript_bytes.max(carrier);
    limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(carrier);
    limits.loads.bytes = limits.loads.bytes.max(carrier);
    limits.loads.reply_bytes = limits.loads.reply_bytes.max(limits.loads.bytes);
}

fn configure_goal_closer(config: &mut engine::Config, limits: &mut engine::Limits) {
    // The closer's report and new work reserve words beside the goal's landing news.
    limits.tasks.inbox_bytes = limits.tasks.inbox_bytes.max(24_576);
    limits.journal.transcript_bytes = limits.journal.transcript_bytes.max(131_072);
    limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(131_072);
    limits.loads.bytes = limits.loads.bytes.max(131_072);
    limits.loads.reply_bytes = limits.loads.reply_bytes.max(131_072);
    let kinds = &mut config.core.defaults.rules.ceiling.delegation.kinds;
    let mut extended = kinds.to_vec();
    if !extended.contains(&authority::Executor::Procedure(6)) {
        extended.push(authority::Executor::Procedure(6));
    }
    let count = u32::try_from(extended.len()).expect("fixture executor count");
    limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(count);
    limits.authority.executors = limits.authority.executors.max(count);
    *kinds = extended.into_boxed_slice();
    for project in &mut config.core.seed_projects {
        project.policy.policy.ceiling.delegation.kinds.clone_from(kinds);
        project.policy.policy.roles[0].authority.delegation.kinds.clone_from(kinds);
    }
    limits.documents = paths::document_limits(limits.documents, limits);
}

fn configure_question_room(config: &mut engine::Config, limits: &mut engine::Limits, room: GoalQuestionRoom) {
    let GoalQuestionRoom { tasks, inbox_bytes, dependencies } = room;
    // Keep the question story's report room beside its live result label.
    limits.tasks.result_bytes += RESULT_MESSAGE_BYTES;
    limits.journal.result_bytes = limits.journal.result_bytes.max(limits.tasks.result_bytes);
    limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(limits.tasks.result_bytes);
    limits.tasks.tasks = tasks;
    limits.tasks.project_tasks = tasks;
    limits.tasks.tree_tasks = tasks;
    limits.tasks.inbox_bytes = inbox_bytes;
    limits.tasks.batch = 2;
    if let Some(dependencies) = dependencies {
        limits.tasks.dependencies = dependencies;
    }
    limits.people.inbox_tasks = tasks * 2;
    limits.forge.tasks = tasks;
    limits.forge.client.resources = tasks * limits.forge.resources_per_task;
    limits.brief.budgets.task = 2048;
    // Task, Waiting, transcript tail, Recipes and Home fit beside one another.
    limits.brief.sections = 5;
    limits.forge.brief_sections = limits.forge.brief_sections.max(limits.brief.briefs * limits.brief.sections * 2);
    limits.brief.brief_bytes = 4096;
    config.core.defaults.rules.ceiling.delegation.tasks = tasks;
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.tasks = tasks;
    policy.roles[0].authority.delegation.tasks = tasks;
}

fn question_codec(limits: &engine::Limits) -> engine::Limits {
    let mut codec = crate::store::widest();
    codec.tasks = limits.tasks;
    codec.forge.client.op_bytes = limits.forge.client.op_bytes;
    codec.people.spec_bytes = limits.tasks.spec_bytes;
    codec.authority = limits.authority;
    codec.people.words = limits.people.words;
    codec
}

fn configure_landing_deployment(config: &mut engine::Config, rules: &[engine::LandingRule]) {
    let replacement = engine::landing_stock(rules, &skein_lib::Map::with_capacity(0), 1, 4);
    let mut stock = skein_lib::List::uncapped();
    for item in replacement {
        if item.kind == 1 {
            stock.push(item).expect("uncapped replacement landing rules");
        }
    }
    for item in &config.kinds_stock {
        if item.kind != 1 {
            stock.push(item.clone()).expect("uncapped project rules and charters");
        }
    }
    config.kinds_stock = stock.into_boxed();
}

impl World {
    #[must_use]
    pub fn new() -> Self {
        Self::configured(false, false)
    }

    #[must_use]
    pub fn configured(with_read: bool, with_change: bool) -> Self {
        Self::configured_ci(with_read, with_change, false)
    }

    #[must_use]
    pub fn configured_ci(with_read: bool, with_change: bool, silent_ci: bool) -> Self {
        Self::configured_checks(with_read, with_change, silent_ci, 1000)
    }

    #[must_use]
    pub fn configured_checks(with_read: bool, with_change: bool, silent_ci: bool, passes: u32) -> Self {
        Self::configured_policy(with_read, with_change, silent_ci, passes, paths::Gate::default(), None)
    }

    #[must_use]
    pub fn configured_policy(
        with_read: bool,
        with_change: bool,
        silent_ci: bool,
        passes: u32,
        gate: paths::Gate,
        documents: Option<jig_domain_core::documents::DocumentLimits>,
    ) -> Self {
        Self::configured_brief(with_read, with_change, silent_ci, passes, gate, documents, None)
    }

    #[must_use]
    pub fn configured_brief(
        with_read: bool,
        with_change: bool,
        silent_ci: bool,
        passes: u32,
        gate: paths::Gate,
        documents: Option<jig_domain_core::documents::DocumentLimits>,
        brief: Option<engine::BriefLimits>,
    ) -> Self {
        Self::configured_limits(
            with_read,
            with_change,
            silent_ci,
            passes,
            gate,
            documents,
            StoryLimits { brief, ..StoryLimits::default() },
        )
    }

    /// Stock settings and model, with room for B2's advisor and two repaired changes.
    #[must_use]
    pub fn configured_stock(defaults: &jig_domain_core::settings::Defaults, model: &engine::Model) -> Self {
        Self::configured_settings(
            true,
            true,
            true,
            1000,
            paths::Gate { agent: true, ..paths::Gate::default() },
            None,
            &StoryLimits::default(),
            Some((defaults, model, None)),
            &[],
        )
    }

    /// Stock settings under exactly the deployment's effective limits.
    #[must_use]
    pub fn configured_stock_limits(
        defaults: &jig_domain_core::settings::Defaults,
        model: &engine::Model,
        limits: &engine::Limits,
    ) -> Self {
        Self::configured_stock_limits_with(defaults, model, limits, StoryLimits::default())
    }

    /// Stock settings with all startup edits gathered before construction.
    #[must_use]
    #[expect(clippy::needless_pass_by_value, reason = "world constructors accept owned scenario settings")]
    pub fn configured_stock_limits_with(
        defaults: &jig_domain_core::settings::Defaults,
        model: &engine::Model,
        limits: &engine::Limits,
        timing: StoryLimits,
    ) -> Self {
        Self::configured_settings(
            true,
            true,
            true,
            1000,
            paths::Gate { agent: true, ..paths::Gate::default() },
            None,
            &timing,
            Some((defaults, model, Some(limits))),
            &[],
        )
    }

    /// Stock templates and policies with a scripted landing train.
    #[must_use]
    pub fn configured_stock_turn(
        defaults: &jig_domain_core::settings::Defaults,
        model: &engine::Model,
        limits: &engine::Limits,
    ) -> Self {
        Self::configured_stock_turn_with(defaults, model, limits, StoryLimits::default())
    }

    /// Stock landing stories with scenario-specific peer bounds and batch size.
    #[must_use]
    pub fn configured_stock_turn_with(
        defaults: &jig_domain_core::settings::Defaults,
        model: &engine::Model,
        limits: &engine::Limits,
        timing: StoryLimits,
    ) -> Self {
        Self::configured_settings(
            true,
            true,
            false,
            1000,
            paths::Gate { agent: true, ..paths::Gate::default() },
            None,
            &StoryLimits { turn: true, ..timing },
            Some((defaults, model, Some(limits))),
            &[],
        )
    }

    /// Give the workload's two people independent owner identities at bootstrap.
    #[must_use]
    pub fn with_workload_parties(mut self) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.restart_config.core.owners =
            Box::new([7, 8].map(|user| people::InitialOwner { project: 1, identity: forge_top::user_key(1, user) }));
        let mut bootstrap = crate::oracle::config::copy(&self.restart_config);
        bootstrap.core.kinds = Box::new([]);
        self.store = crate::fixtures::restored_over(self.store.fresh(&self.env.limits), bootstrap, &self.env.limits);
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("workload owners");
        self
    }

    /// Bootstrap with the given project copy, before the running release brings delegation.
    #[must_use]
    pub fn with_project_policy(mut self, policy: jig_domain_core::ConfiguredPolicy) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.restart_config.core.seed_projects[0].policy = policy;
        let mut bootstrap = crate::oracle::config::copy(&self.restart_config);
        bootstrap.core.defaults.brought = Box::new([]);
        bootstrap.core.kinds = Box::new([]);
        self.store = crate::fixtures::restored_over(self.store.fresh(&self.env.limits), bootstrap, &self.env.limits);
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("project policy");
        self
    }

    /// Open the world's store with the given build's owner sets before writing its first-start rows.
    #[must_use]
    pub fn with_owner_sets(mut self, sets: jig_protocol_store::OwnerSets) -> Self {
        assert_eq!(self.iteration, 0, "owner sets precede the world's first tick");
        let first = self.events.front_mut().expect("startup event");
        assert!(matches!(first, engine::Event::Restart { .. }), "owner sets precede startup");
        self.store = self.store.with_owner_sets(sets);
        *first = engine::Event::Restart { pending: self.store.pending_generation };
        self
    }

    /// Start a story from a kept deployment that judges spend.
    #[must_use]
    pub fn with_budgets_on(mut self) -> Self {
        assert_eq!(self.iteration, 0, "seed budgets before the first tick");
        self.store.seed_budgets_on();
        self
    }

    /// Configure the stop before either root starts.
    #[must_use]
    pub fn with_restart_wait(mut self, wait: Duration, workers_in_process: bool) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.fleet.restart_wait = wait;
        self.restart_config.core.workers_in_process = workers_in_process;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("restart wait configuration");
        self
    }

    /// Branch and pull holds for the world's changes and all four batch prefixes.
    #[must_use]
    pub fn with_forge_holds(mut self, holds: u32) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.forge.holds = holds;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("hold room");
        self
    }

    /// A story's outbox bound, chosen before its root starts.
    #[must_use]
    pub fn with_forge_entries(mut self, entries: u32) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.forge.entries = entries;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("outbox room");
        self
    }

    #[must_use]
    #[expect(clippy::needless_pass_by_value, reason = "preserve the public constructor's owned scenario settings")]
    pub fn configured_limits(
        with_read: bool,
        with_change: bool,
        silent_ci: bool,
        passes: u32,
        gate: paths::Gate,
        documents: Option<jig_domain_core::documents::DocumentLimits>,
        timing: StoryLimits,
    ) -> Self {
        Self::configured_settings(with_read, with_change, silent_ci, passes, gate, documents, &timing, None, &[])
    }

    /// Charter documents through the core's plan, root binding and forge gather
    /// (temper/docs/design/testing/checks.md, 4).
    #[must_use]
    pub fn configured_documents(documents: &[jig_domain_core::Document]) -> Self {
        Self::configured_settings(
            true,
            false,
            true,
            1000,
            paths::Gate::default(),
            None,
            &StoryLimits::default(),
            None,
            documents,
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one builder derives bootstrap and runtime policy configurations for root forge stories"
    )]
    fn configurations(
        with_read: bool,
        with_change: bool,
        gate: paths::Gate,
        documents: Option<jig_domain_core::documents::DocumentLimits>,
        timing: &StoryLimits,
        stock: Option<(&jig_domain_core::settings::Defaults, &engine::Model, Option<&engine::Limits>)>,
        charter_documents: &[jig_domain_core::Document],
    ) -> ([(engine::Config, engine::Limits); 2], BTreeMap<u32, crate::oracle::config::ProjectFiles>) {
        let mut files = BTreeMap::<u32, crate::oracle::config::ProjectFiles>::new();
        // Sizes subscription/hold notifications and workspace-resource bookkeeping
        let StoryLimits {
            workflow_dispatch,
            create_branches,
            tools,
            notes,
            person_executor,
            procedure_batch,
            brief,
            stall,
            runner_wait,
            news,
            question_wait,
            spec_bytes,
            result_bytes,
            authority_batch,
            tasks_batch,
            task_delegates,
            tree_tasks,
            inbox_messages,
            inbox_bytes,
            forge_charter,
            applications,
            forge_commits: _,
            forge_answer_bytes,
            forge_body_bytes: _,
            forge_branches: _,
            ci_contexts: _,
            kinds,
            follow_ways,
            standing_roles,
            questions,
            merge_kind,
            merge_authority,
            resolutions,
            repairs,
            turn,
            omit_prepare,
            omit_landing_grant,
            refuse_prepare,
            dispatch_passes: _,
            dispatch_tests: _,
            dispatch_by_test,
            landing_members,
            batch,
            slots,
            tasks,
            across,
            library_gate_latency: _,
            tier,
            ..
        } = *timing;
        let paths::Gate { approval, agent: agent_gate, owner: owner_gate, freshness } = gate;
        let (mut bootstrap, mut limits) = {
            let mut limits = walking::limits();
            if let Some(questions) = questions {
                limits.forge.change_policy.questions = questions;
            }
            limits.people.amendment_bytes = jig_protocol_config_fixtures::small().core.people.amendment_bytes;
            limits.people.people = 4;
            limits.people.holdings = 4;
            limits.journal.writes = journal::WALKING_WRITES;
            let mut config = walking::config(71);
            let mut landings = skein_lib::Map::with_capacity(limits.authority.projects);
            let mut landing_rules =
                engine::LandingRules { deployment: Box::default(), projects: skein_lib::Map::with_capacity(1) };
            if approval.is_some() || agent_gate || owner_gate || timing.collaborator_roles {
                limits.authority.roles = 3;
            }
            if documents.is_some() {
                limits.authority.roles = 2;
            }
            if with_change {
                limits.authority.requirements = 8;
                limits.authority.facts = 8;
            }
            if with_change {
                // One adoption, three chat creations and two Says survive the restart cut.
                limits.people.requests = timing.party_requests.unwrap_or(6);
                if let Some(retention) = timing.request_retention {
                    limits.people.request_retention = retention;
                }
                // Adoption stories ask in 128 bytes of words.
                limits.people.words = 128;
                limits.tasks.message_bytes = if batch.unwrap_or(1) > 1 { 256 } else { 128 };
                limits.call_records = 4;
                limits.brief.gather = Duration::from_secs(5);
                limits.brief.read_bytes = 4096;
                // Change delegates gather the larger CI and pull fixtures below.
                limits.brief.budgets.task = 2048;
                limits.brief.budgets.pull = 384;
                limits.brief.budgets.ci = 384;
                limits.brief.brief_bytes = 4096;
                limits.tasks.tasks = tasks.unwrap_or(12);
                limits.forge.tasks = limits.tasks.tasks;
                if tasks.is_some() {
                    // Concurrent chats and changes keep all of their workspace watches.
                    limits.forge.client.resources = limits.tasks.tasks * limits.forge.resources_per_task;
                    limits.forge.output = FORGE_OUTPUT;
                }
                limits.tasks.project_tasks = if authority_batch.is_some() { tasks.unwrap_or(12) } else { 12 };
                limits.tasks.delegates = task_delegates.unwrap_or(4);
                limits.tasks.tree_tasks = tree_tasks.unwrap_or(12);
                limits.tasks.depth = 4;
                limits.tasks.parameters = 8;
                // Every agent delegate keeps its required change context beside its own words.
                limits.tasks.spec_bytes = 4096;
                limits.tasks.executor_kinds = 5;
                limits.tasks.charters = 4;
                let mut producer = walking::charter();
                producer.number = 2;
                let mut reviewer = walking::charter();
                reviewer.number = 4;
                reviewer.policy.modify = false;
                reviewer.policy.agents = false;
                config.core.defaults.charters = Box::new([walking::charter(), producer, reviewer]);
                limits.tasks.authority_grants = 11 + u32::from(workflow_dispatch) + u32::from(create_branches);
                limits.journal.run_bytes = 8192;
                limits.tasks.authority_segments = 9;
                limits.tasks.authority_bytes = 512;
                limits.tasks.contract_choices = 3;
                limits.tasks.inbox_messages = inbox_messages.unwrap_or(8);
                limits.tasks.inbox_bytes =
                    inbox_bytes.unwrap_or(limits.tasks.inbox_messages * limits.tasks.message_bytes);
                limits.authority.executors = 5;
                limits.authority.batch = authority_batch.unwrap_or(2);
                limits.authority.grants = 11 + u32::from(workflow_dispatch) + u32::from(create_branches);
                limits.authority.segments = 8;
                limits.authority.segment_bytes = 64;
                limits.authority.writes = 2.max(u32::from(batch.unwrap_or(1)));
                limits.journal.writes += 64;
                // The tasks child's whole route grew with jig's task families.
                limits.journal.writes = 8192;
                limits.journal.deliveries = 256;
                limits.journal.held = 1024;
                limits.journal.result_bytes = 4096;
                limits.journal.transcript_bytes = 32_768;
                limits.brief.briefs = slots.unwrap_or(2);
                limits.fleet.attempts = slots.unwrap_or(2);
                limits.fleet.slots = slots.unwrap_or(2);
                limits.fleet.workstreams = slots.unwrap_or(2);
                // The core's inbox census and waiting entries cover every live task.
                limits.people.inbox_tasks = if authority_batch.is_some() { limits.tasks.tasks * 2 } else { 24 };
                limits.people.inbox_recipients = 32.max(limits.tasks.inbox_messages * 2 + 8);
            }
            if with_read {
                limits.tasks.inbox_bytes = limits.tasks.inbox_bytes.max(256);
                if !with_change {
                    limits.authority.grants = 4;
                }
                limits.authority.segments = 8;
                limits.authority.segment_bytes = 64;
                if !with_change {
                    limits.tasks.authority_grants = 2;
                }
                limits.tasks.authority_segments = 9;
                if !with_change {
                    limits.tasks.authority_bytes = 64;
                }
                let grant = authority::Grant {
                    connector: 0,
                    kind: 1,
                    pattern: if with_change {
                        authority::Pattern {
                            segments: Box::new([
                                Box::from(b"forge".as_slice()),
                                Box::from(b"forge.example".as_slice()),
                            ]),
                            last: authority::Last::Open(Box::new([])),
                        }
                    } else {
                        authority::Pattern {
                            segments: Box::new([
                                Box::from(&b"forge"[..]),
                                Box::from(&b"forge.example"[..]),
                                Box::from(&b"org"[..]),
                            ]),
                            last: authority::Last::Open(Box::from(&b"repo"[..])),
                        }
                    },
                };
                let effect_grant = authority::Grant { kind: 8, ..grant.clone() };
                let mut rules = config.core.defaults.rules.clone();
                if with_change {
                    // The chat's 100-unit allotment must retain room for its 20-unit delegate
                    // after the run reserves its capped allowance at claim.
                    rules.maximum_run_spend = 60;
                }
                rules.ceiling.tools = authority::Tools(tools.unwrap_or(1023));
                let grants: Box<[authority::Grant]> = if with_change {
                    Box::new([
                        grant.clone(),
                        effect_grant.clone(),
                        authority::Grant { kind: 2, ..grant.clone() },
                        authority::Grant { kind: 3, ..grant.clone() },
                        authority::Grant { kind: 4, ..grant.clone() },
                        authority::Grant { kind: 10, ..grant.clone() },
                        authority::Grant { kind: 11, ..grant.clone() },
                        authority::Grant { kind: 12, ..grant.clone() },
                        authority::Grant { kind: 17, ..grant.clone() },
                    ])
                } else {
                    Box::new([grant.clone(), effect_grant.clone()])
                };
                let grants = if workflow_dispatch || create_branches {
                    let mut grants = grants.into_vec();
                    if workflow_dispatch {
                        grants.push(authority::Grant { kind: 16, ..grant.clone() });
                    }
                    if create_branches {
                        grants.push(authority::Grant { kind: 9, ..grant.clone() });
                    }
                    grants.into_boxed_slice()
                } else {
                    grants
                };
                let mut ceiling_grants = List::with_capacity(limits.authority.grants);
                for grant in &grants {
                    ceiling_grants.push(grant.clone()).expect("configured task grants");
                }
                ceiling_grants.push(authority::Grant { kind: 7, ..grant.clone() }).expect("projection comments");
                ceiling_grants.push(authority::Grant { kind: 13, ..grant.clone() }).expect("projection issue sets");
                rules.ceiling.grants = ceiling_grants.into_boxed();
                if approval.is_some() || agent_gate || owner_gate {
                    let landing: Box<[engine::LandingRule]> = Box::new([engine::LandingRule {
                        sets: Box::new([]),
                        connector: 0,
                        kind: 4,
                        enforce: true,
                        pattern: authority::Pattern {
                            segments: Box::new([
                                Box::from(&b"forge"[..]),
                                Box::from(&b"forge.example"[..]),
                                Box::from(&b"org"[..]),
                                Box::from(&b"repo"[..]),
                                Box::from(&b"branch"[..]),
                            ]),
                            last: authority::Last::Exact(Box::from(&b"main"[..])),
                        },
                        ci: true,
                        up_to_date: true,
                        pull_request: true,
                        gates: if agent_gate || owner_gate {
                            Box::new([engine::Gate {
                                number: 1,
                                blocking: true,
                                freshness: freshness.unwrap_or(engine::Freshness::Exact),
                            }])
                        } else {
                            Box::new([])
                        },
                        approvals: match approval {
                            Some(freshness) => Box::new([engine::Approval { role: 2, people: 1, freshness }]),
                            None => Box::new([]),
                        },
                    }]);
                    if !owner_gate {
                        landing_rules.deployment.clone_from(&landing);
                    }
                    assert!(landing_rules.projects.insert(1, landing).is_ok());
                }
                if with_change {
                    rules.ceiling.delegation.kinds = Box::new([
                        authority::Executor::Charter(1),
                        authority::Executor::Charter(2),
                        authority::Executor::Charter(4),
                        authority::Executor::Procedure(2),
                    ]);
                    rules.ceiling.delegation.tasks = tree_tasks.unwrap_or(12);
                    rules.ceiling.delegation.depth = timing.delegation_depth.unwrap_or(4);
                }
                let mut policy = config.core.seed_projects[0].policy.policy.clone();
                policy.ceiling.tools = authority::Tools(tools.unwrap_or(1023));
                policy.ceiling.grants.clone_from(&rules.ceiling.grants);
                policy.projections.clone_from(&rules.ceiling.grants);
                if approval.is_some() || agent_gate || owner_gate || timing.collaborator_roles {
                    let mut maintainer = policy.roles[0].clone();
                    maintainer.number = 1;
                    let mut member = maintainer.clone();
                    member.number = 2;
                    policy.roles = Box::new([policy.roles[0].clone(), maintainer, member]);
                }
                policy.roles[0].authority.tools = authority::Tools(tools.unwrap_or(1023));
                policy.roles[0].authority.grants.clone_from(&grants);
                if with_change {
                    policy.ceiling.delegation = rules.ceiling.delegation.clone();
                    policy.roles[0].authority.delegation = rules.ceiling.delegation.clone();
                }
                if documents.is_some() {
                    paths::add_reader(&mut policy);
                }
                if across {
                    limits.fleet.slots = 3;
                    limits.fleet.attempts = 3;
                    limits.fleet.workstreams = 3;
                }
                if turn || tier.is_some() {
                    limits.authority.grants = 15;
                    limits.tasks.authority_grants = 15;
                    // The closer procedure and close job add two executor places.
                    limits.authority.executors = 10;
                    // The closer procedure and close job add two executor places.
                    limits.tasks.executor_kinds = 10;
                    // Verification evidence has 256 bytes beside the live result label.
                    limits.tasks.result_bytes = 256 + RESULT_MESSAGE_BYTES;
                    limits.tasks.inbox_bytes += limits.tasks.inbox_messages * RESULT_MESSAGE_BYTES;
                    limits.journal.run_bytes = 32768;
                    if let Some(slots) = timing.landings {
                        limits.forge.landings = slots;
                    }
                    if let Some(slots) = landing_members {
                        limits.forge.landing_members = slots.max(1);
                        limits.tasks.holdings = limits.tasks.holdings.max(slots.max(1));
                    }
                    let mut grants = List::with_capacity(15);
                    for grant in &rules.ceiling.grants {
                        grants.push(grant.clone()).expect("ceiling grants");
                    }
                    for kind in [6, 9, 15, 16] {
                        if !grants.as_slice().iter().any(|grant| grant.kind == kind) {
                            grants.push(authority::Grant { kind, ..grant.clone() }).expect("landing grants");
                        }
                    }
                    rules.ceiling.grants = grants.into_boxed();
                    // The world's charters are independent of stock's job, procedure and role entries.
                    let stock_kinds = temper_engine_service_stock::stock::DELEGATED_EXECUTORS.iter().copied().filter(
                        |kind| match kind {
                            authority::Executor::Charter(_) => false,
                            authority::Executor::Role(number) => *number == 0,
                            authority::Executor::Job(number) if *number == 1 => !refuse_prepare,
                            authority::Executor::Procedure(_) | authority::Executor::Job(_) => true,
                        },
                    );
                    rules.ceiling.delegation.kinds =
                        [1, 2, 4].into_iter().map(authority::Executor::Charter).chain(stock_kinds).collect();
                    limits.authority.executors = crate::kinds::STOCK_EXECUTORS;
                    limits.tasks.executor_kinds = crate::kinds::STOCK_EXECUTORS;
                    policy.ceiling = rules.ceiling.clone();
                    let rule = engine::LandingRule {
                        sets: Box::new([]),
                        connector: 0,
                        kind: 4,
                        enforce: true,
                        pattern: authority::Pattern {
                            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"]
                                .map(Box::from)
                                .into(),
                            last: authority::Last::Exact(b"main".as_slice().into()),
                        },
                        ci: true,
                        up_to_date: true,
                        pull_request: true,
                        gates: if agent_gate || owner_gate {
                            Box::new([engine::Gate {
                                number: 1,
                                blocking: true,
                                freshness: freshness.unwrap_or(engine::Freshness::Exact),
                            }])
                        } else {
                            Box::new([])
                        },
                        approvals: Box::new([]),
                    };
                    if across {
                        let mut lib = rule.clone();
                        lib.pattern.segments[3] = b"lib".as_slice().into();
                        landing_rules.deployment = Box::new([rule.clone(), lib.clone()]);
                        landing_rules.projects.insert(1, Box::new([rule.clone(), lib])).expect("two repository rules");
                    } else {
                        landing_rules.deployment = Box::new([rule.clone()]);
                        landing_rules.projects.insert(1, Box::new([rule])).expect("turn landing requirements");
                    }
                    landings
                        .insert(
                            1,
                            temper_landing_fixtures::ProjectLanding {
                                gate_retries: 2,
                                batch: if landing_members == Some(0) { 1 } else { batch.unwrap_or(1) },
                                combine_main: engine::Combine::Merge,
                                combine_other: engine::Combine::Squash,
                                gate_timeout: skein_lib::Duration::from_millis(3_600_000),
                                landing_attempts: engine::LANDING_ATTEMPTS,
                                tier_retries: 2,
                                verification_bound_ms: tier.map_or(7_200_000, |tier| tier.bound_ms),
                                wait: tier.map_or(temper_engine_domain_forge_change::Wait::Cleared, |tier| tier.wait),
                                by: if turn {
                                    temper_landing_fixtures::Way::Turn
                                } else {
                                    temper_landing_fixtures::Way::Queue
                                },
                                repositories: Box::new([temper_landing_fixtures::RepositoryChecks {
                                    tiers: match tier {
                                        Some(tier) => crate::tier_runs::checks(tier),
                                        None => Box::new([]),
                                    },
                                    repository: forge_world::REPO,
                                    gates: if turn {
                                        Box::new([temper_landing_fixtures::GateCheck {
                                            name: b"gate".as_slice().into(),
                                            workflow: b"gate.yml".as_slice().into(),
                                            ignored: Box::new([b"docs".as_slice().into()]),
                                            blocking: true,
                                            base: false,
                                            report: dispatch_by_test.then(|| {
                                                temper_engine_domain_forge_landing::GateReport {
                                                    artifact: b"failed".as_slice().into(),
                                                    format: temper_engine_domain_forge_tiers::Format::Lines,
                                                    fuzzy: None,
                                                    matched: None,
                                                    rest: None,
                                                }
                                            }),
                                        }])
                                    } else {
                                        Box::new([])
                                    },
                                }]),
                            },
                        )
                        .expect("one turn project");
                    if across {
                        let landing = landings.get_mut(&1).expect("turn project");
                        let mut lib = landing.repositories[0].clone();
                        lib.repository = skein_forge::api::Repository { forge: 1, repository: 4 };
                        landing.repositories = Box::new([landing.repositories[0].clone(), lib]);
                    }
                }
                if let Some(scopes) = notes {
                    let resources: Box<[authority::ResourceScope]> =
                        Box::new([authority::ResourceScope { connector: 0, pattern: grant.pattern.clone() }]);
                    for authority in [&mut rules.ceiling, &mut policy.ceiling, &mut policy.roles[0].authority] {
                        authority.notes = scopes;
                        authority.note_resources.clone_from(&resources);
                    }
                }
                if person_executor || !timing.person_roles.is_empty() {
                    let owners: &[u32] = if person_executor { &[0] } else { &[] };
                    for &role in owners.iter().chain(timing.person_roles) {
                        let executor = authority::Executor::Role(role);
                        for entry in [&mut rules.ceiling, &mut policy.ceiling, &mut policy.roles[0].authority] {
                            if !entry.delegation.kinds.contains(&executor) {
                                entry.delegation.kinds = [entry.delegation.kinds.as_ref(), &[executor]].concat().into();
                            }
                        }
                    }
                    let executors = u32::try_from(rules.ceiling.delegation.kinds.len()).expect("fixture kinds fit");
                    limits.authority.executors = limits.authority.executors.max(executors);
                    limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(executors);
                }
                if procedure_batch {
                    let grants = rules.ceiling.grants.clone();
                    for authority in [&mut rules.ceiling, &mut policy.ceiling, &mut policy.roles[0].authority] {
                        authority.grants.clone_from(&grants);
                        authority.delegation.kinds =
                            [authority.delegation.kinds.as_ref(), &[authority::Executor::Procedure(1)]].concat().into();
                    }
                    limits.authority.executors = limits.authority.executors.max(10);
                    limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(10);
                }
                for authority in [&mut rules.ceiling, &mut policy.ceiling, &mut policy.roles[0].authority] {
                    authority.grants = authority
                        .grants
                        .clone()
                        .into_vec()
                        .into_iter()
                        .filter(|grant| Some(grant.kind) != omit_landing_grant)
                        .collect();
                }
                policy.projections = policy
                    .projections
                    .into_vec()
                    .into_iter()
                    .filter(|grant| Some(grant.kind) != omit_landing_grant)
                    .collect();
                let mut domain = authority::Domain::new(rules, limits.authority).expect("read authority rules");
                let mut facts = Queue::uncapped();
                authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut facts);
                assert_eq!(facts.pop(), Some(authority::PolicyFact::Added { project: 1 }));
                // A chat's authority is its role's, one level shallower.
                config.core.seed_projects[0].policy.policy = domain.policy(1).expect("configured seed policy").clone();
                config.core.defaults.rules = domain.rules().clone();
            }
            if let Some((defaults, model, _)) = stock {
                const TREE_TASKS: u32 = 12; // Stock lifetime ceiling, including the root.
                const LANDED_CHANGES: u32 = 2;
                const RETAINED_HOLDINGS: u32 = 1 + LANDED_CHANGES * 2;
                const TREE_ISSUE_BYTES: u32 = 8192;
                const TREE_MILESTONES: u32 = 64;
                const MILESTONE_BYTES: u32 = 1024; // A 512-byte result plus its lifecycle heading.
                const TREE_FORGE_BYTES: u32 = TREE_ISSUE_BYTES + 1024;
                const RESULT_INBOX_BYTES: u32 = 4096;
                // Keep policy 1, the run limits, charters and templates exactly as supplied.
                config.core.defaults.brought.clone_from(&defaults.brought);
                config.core.defaults.rules = defaults.rules.clone();
                config.core.defaults.charters.clone_from(&defaults.charters);
                config.core.defaults.templates.clone_from(&defaults.templates);
                config
                    .core
                    .defaults
                    .policies
                    .insert(1, defaults.policies.get(&1).expect("stock policy 1").clone())
                    .expect("one stock policy");
                config.core.seed_projects[0].policy = defaults.policies.get(&1).expect("stock policy 1").clone();
                config.core.settings.models = Box::new([model.clone()]);
                config.core.settings.endpoints = Box::new([jig_domain_core::EndpointFacts {
                    direct: Box::new([]),
                    providers: Box::new([]),
                    number: model.endpoint,
                    dialect: model.dialect,
                    program: model.program.clone(),
                }]);

                config.core.connectors = Box::new([1]);
                for rule in &mut landing_rules.deployment {
                    rule.connector = 1;
                    for gate in &mut rule.gates {
                        gate.freshness = engine::Freshness::Clean;
                    }
                }
                landing_rules.projects = skein_lib::Map::with_capacity(1);
                // Count the supplied stock and any charters of the world's own.
                limits.tasks.charters = u32::try_from(defaults.charters.len()).expect("fixture charters fit");
                limits.tasks.executor_kinds =
                    u32::try_from(defaults.rules.ceiling.delegation.kinds.len()).expect("fixture executor kinds fit");
                limits.authority.executors = limits.tasks.executor_kinds;
                // B2 retains eleven tasks (chat, work, advisor, two procedures and six agents).
                limits.tasks.funders = TREE_TASKS;
                limits.tasks.project_goals = TREE_TASKS;
                // The root retains its run branch and both landed changes' branch/pull pairs.
                limits.tasks.holdings = RETAINED_HOLDINGS;
                // Names for every task's permitted workspace resources can coexist in watches.
                limits.forge.client.resources = TREE_TASKS * limits.forge.resources_per_task;
                limits.forge.output = FORGE_OUTPUT;
                // The tracked work's issue renders every descendant's spec and lifecycle.
                // Twelve 512-byte specs plus headings fit in 8 KiB, rather than the tiny
                // fixture's 512-byte body. Milestones are retained for the whole walk:
                // eleven task endings, both changes' state transitions and W's wakes.
                limits.forge.issue_policy.plan_items = TREE_TASKS;
                limits.forge.issue_policy.milestones = TREE_MILESTONES;
                limits.forge.issue_policy.body_bytes = TREE_ISSUE_BYTES;
                limits.forge.issue_policy.comment_bytes = MILESTONE_BYTES;
                // The forge client carries that body plus its title, purpose key and framing.
                limits.forge.client.op_bytes = TREE_FORGE_BYTES;
                limits.forge.client.answer_bytes = TREE_FORGE_BYTES;
                // Reports use jig's deployment result bound.
                limits.tasks.result_bytes = jig_protocol_config_fixtures::small().core.tasks.result_bytes;
                limits.tasks.inbox_bytes = RESULT_INBOX_BYTES;
                limits.loads.bytes = limits.loads.bytes.max(RESULT_INBOX_BYTES);
                limits.loads.reply_bytes = limits.loads.reply_bytes.max(RESULT_INBOX_BYTES);
            }
            if let Some(bytes) = forge_answer_bytes {
                limits.forge.client.answer_bytes = bytes;
            }
            if let Some(brief) = brief {
                limits.brief = brief;
                // A shipped brief brings its own room: results hold it, forge sections read it.
                limits.journal.result_bytes = limits.journal.result_bytes.max(brief.brief_bytes);
                limits.forge.brief_bytes = limits.forge.brief_bytes.max(brief.read_bytes);
            }
            if let Some(batch) = tasks_batch {
                limits.tasks.batch = batch;
            }
            if let Some(dependencies) = timing.tasks_dependencies {
                limits.tasks.dependencies = dependencies;
            }
            if let Some(bytes) = result_bytes {
                // A task row owns three result texts and its inbox beside the fixture's carrier.
                let growth = bytes.saturating_sub(limits.tasks.result_bytes).saturating_mul(4);
                limits.journal.transcript_bytes += growth;
                limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(limits.journal.transcript_bytes);
                limits.loads.bytes = limits.loads.bytes.max(limits.journal.transcript_bytes);
                limits.loads.reply_bytes = limits.loads.reply_bytes.max(limits.journal.transcript_bytes);
                limits.tasks.result_bytes = bytes;
                limits.tasks.inbox_bytes = limits.tasks.inbox_bytes.max(bytes);
                limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(bytes);
                limits.journal.result_bytes = limits.journal.result_bytes.max(bytes);
            }
            if let Some(spec_bytes) = spec_bytes {
                limits.tasks.spec_bytes = spec_bytes;
            }
            if turn || timing.prepare_job {
                limits.tasks.spec_bytes = spec_bytes.unwrap_or(16_384);
                limits.tasks.result_bytes = limits.tasks.result_bytes.max(4_096);
                limits.tasks.inbox_bytes =
                    limits.tasks.inbox_bytes.max(limits.tasks.inbox_messages * limits.tasks.result_bytes);
                limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(limits.tasks.result_bytes);
                limits.journal.result_bytes = limits.journal.result_bytes.max(4_096);
                let mut bound = protocol::prepare_bound();
                bound.spec = bound.spec.min(limits.tasks.spec_bytes);
                bound.result = bound.result.min(limits.tasks.result_bytes);
                config.core.jobs = if omit_prepare { Box::new([]) } else { Box::new([bound]) };
            }
            if merge_authority {
                let kinds = &mut config.core.defaults.rules.ceiling.delegation.kinds;
                let mut extended = kinds.to_vec();
                extended.push(authority::Executor::Job(3));
                let executors = u32::try_from(extended.len()).expect("fixture executor count fits");
                limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(executors);
                limits.authority.executors = limits.authority.executors.max(executors);
                *kinds = extended.into_boxed_slice();
                for project in &mut config.core.seed_projects {
                    let policy = &mut project.policy.policy;
                    policy.ceiling.delegation.kinds.clone_from(kinds);
                    policy.roles[0].authority.delegation.kinds.clone_from(kinds);
                }
            }
            if let Some(repairs) = repairs {
                limits.forge.change_policy.repairs = repairs;
            }
            if let Some(resolutions) = resolutions {
                limits.forge.change_policy.resolutions = resolutions;
            }
            if let Some(stall) = stall {
                limits.forge.change_policy.stall = stall;
            }
            if let Some(runner_wait) = runner_wait {
                limits.forge.change_policy.runner_wait = runner_wait;
            }
            if let Some(news) = news {
                limits.waits.news = news;
            }
            if let Some(question_wait) = question_wait {
                limits.waits.question = question_wait;
            }
            limits.notes.scopes = 3 + limits.authority.grants;
            if stock.is_some() {
                // The larger resource route needs its full declared journal-write burst.
                limits.journal.writes = STOCK_FORGE_WRITES;
                limits.journal.run_bytes = limits.journal.run_bytes.max(STOCK_RUN_BYTES);
                limits.loads.bytes = limits.loads.bytes.max(STOCK_RUN_BYTES);
                limits.loads.reply_bytes = limits.loads.reply_bytes.max(STOCK_RUN_BYTES);
                limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(STOCK_RUN_BYTES);
            }
            if let Some((_, _, Some(deployment))) = stock {
                limits = *deployment;
                // A story that fills the live tasks asks for a smaller room than the deployment's.
                if let Some(tasks) = tasks {
                    limits.tasks.tasks = tasks;
                    limits.tasks.exemptions = limits.tasks.exemptions.min(tasks);
                    limits.tasks.project_tasks = limits.tasks.project_tasks.min(tasks);
                    limits.tasks.tree_tasks = limits.tasks.tree_tasks.min(tasks);
                    limits.people.operations = limits.people.operations.min(tasks);
                    limits.forge.tasks = tasks;
                }
                // The deployment's own limits leave the story's question bound standing.
                if let Some(questions) = questions {
                    limits.forge.change_policy.questions = questions;
                }
                if let Some(resolutions) = resolutions {
                    limits.forge.change_policy.resolutions = resolutions;
                }
                if let Some(stall) = stall {
                    limits.forge.change_policy.stall = stall;
                }
                if let Some(runner_wait) = runner_wait {
                    limits.forge.change_policy.runner_wait = runner_wait;
                }
                // The forge connector adopts the repositories its makings end with.
                limits.people.act_grants = limits.people.act_grants.max(1);
                config.core.grants = Box::new([people::ActGrant {
                    connector: *config.core.connectors.first().expect("forge connector"),
                    may: Box::new([people::ActKind::Adopt]),
                }]);
            }
            if timing.scripted_ways {
                for charter in &mut config.core.defaults.charters {
                    let name: &[u8] = match charter.number {
                        1 => b"goal",
                        2 => b"implementer",
                        4 => b"reviewer",
                        _ => continue,
                    };
                    charter.name = Some(name.into());
                }
                let mut shapes = config.core.defaults.templates.into_vec();
                let goal = shapes.iter_mut().find(|row| row.number == 2).expect("goal shape");
                // The repair closer must be able to keep its report with the goal's finish.
                let words =
                    timing.goal_report_words.or(timing.message_result_bytes).unwrap_or(limits.tasks.result_bytes);
                goal.contract = tasks::Contract::Report { words };
                let mut gathering = goal.clone();
                gathering.number = 8;
                gathering.shown = b"milestone".as_slice().into();
                shapes.push(gathering);
                config.core.defaults.templates = shapes.into_boxed_slice();
            }
            if standing_roles {
                let model = walking::charter().policy.model;
                let defaults = temper_engine_service_stock::stock::with_models(
                    Box::new([jig_domain_core::settings::CatalogueModel {
                        number: 1,
                        model,
                        first_read: None,
                        shown: None,
                        description: None,
                        picker: true,
                        withdrawn: false,
                        source: jig_domain_core::settings::ModelSource::Stock,
                        estimated: false,
                    }]),
                    limits.tasks.result_bytes,
                );
                let mut charters = config.core.defaults.charters.into_vec();
                // Keep the standing template's default charter (13) as well as the two roles that use it.
                for mut charter in
                    defaults.charters.into_vec().into_iter().filter(|row| [13, 14, 15].contains(&row.number))
                {
                    // Small scripted runs retain the stock instructions, parts and wakes.
                    let scripted = walking::charter();
                    charter.spend = scripted.spend;
                    charter.policy.turns = scripted.policy.turns;
                    charter.policy.time = scripted.policy.time;
                    charter.policy.reserve_turns = scripted.policy.reserve_turns;
                    charter.policy.reserve_time = scripted.policy.reserve_time;
                    charters.push(charter);
                }
                config.core.defaults.charters = charters.into_boxed_slice();
                let mut templates = config.core.defaults.templates.into_vec();
                templates.push(
                    defaults
                        .templates
                        .into_vec()
                        .into_iter()
                        .find(|row| row.number == 7)
                        .expect("stock standing template"),
                );
                config.core.defaults.templates = templates.into_boxed_slice();
                limits.tasks.charters = crate::kinds::STOCK_CHARTER_NUMBER;
                limits.authority.executors += 2;
                limits.tasks.executor_kinds += 2;
                let rules = &mut config.core.defaults.rules;
                rules.period_spend = 2000;
                let policy = &mut config.core.seed_projects[0].policy.policy;
                policy.period_spend = 2000;
                for role in &mut policy.roles {
                    role.period_spend = 2000;
                }
                for authority in std::iter::once(&mut rules.ceiling)
                    .chain(std::iter::once(&mut policy.ceiling))
                    .chain(policy.roles.iter_mut().map(|role| &mut role.authority))
                {
                    let mut kinds = authority.delegation.kinds.clone().into_vec();
                    kinds.extend([authority::Executor::Charter(14), authority::Executor::Charter(15)]);
                    authority.delegation.kinds = kinds.into_boxed_slice();
                    authority.notes = authority::Scopes::GOAL;
                }
            }
            if !charter_documents.is_empty() {
                // Core sections and the two documents admitted by these stories
                // (jig/docs/design/domain/engine/settings.md, 9).
                const CHARTER_DOCUMENTS: u32 = 2;
                const DOCUMENT_SECTIONS: u32 = jig_domain_core::CORE_SECTIONS + CHARTER_DOCUMENTS;
                limits.brief.sections = DOCUMENT_SECTIONS;
                limits.tasks.charter_documents = CHARTER_DOCUMENTS;
                let mut charter = walking::charter();
                charter.documents = charter_documents.into();
                config.core.defaults.charters[0] = charter;
            }
            // A brief override carries its section count into the forge's fetch room.
            if let Some(applications) = applications {
                limits.people.requests = applications;
                limits.forge.applications = applications;
            }
            limits.forge.brief_sections =
                limits.forge.brief_sections.max(limits.brief.briefs * limits.brief.sections * 2);
            config.kinds_stock = engine::landing_stock(
                &landing_rules.deployment,
                &skein_lib::Map::with_capacity(0),
                if stock.is_some() { 2 } else { forge_charter.unwrap_or(1) },
                4,
            );
            if follow_ways {
                // The scripted agents keep their policies and use the stock ways' names and task shapes.
                let catalogue = jig_domain_core::settings::CatalogueModel {
                    number: 1,
                    model: walking::charter().policy.model,
                    first_read: None,
                    shown: None,
                    description: None,
                    picker: true,
                    withdrawn: false,
                    source: jig_domain_core::settings::ModelSource::Stock,
                    estimated: false,
                };
                let defaults =
                    temper_engine_service_stock::stock::with_models(Box::new([catalogue]), limits.tasks.result_bytes);
                for charter in &mut config.core.defaults.charters {
                    if let Some(stock) = defaults.charters.iter().find(|row| row.number == charter.number) {
                        charter.name.clone_from(&stock.name);
                    }
                }
                let mut templates = config.core.defaults.templates.into_vec();
                templates.retain(|row| ![2, 8].contains(&row.number));
                templates.extend(defaults.templates.into_vec().into_iter().filter(|row| [2, 8].contains(&row.number)));
                templates.sort_by_key(|row| row.number);
                config.core.defaults.templates = templates.into_boxed_slice();
            }
            if kinds {
                // The story changes whole rules through the settings entrance.
                limits.people.amendment_bytes = 2048;
            }
            if let Some(policy) = &timing.project_policy {
                config.core.seed_projects[0].policy = policy.clone();
            }
            if timing.second_project {
                second_project(&mut config, &mut limits);
            }
            if let Some(machine) = &timing.machine {
                config.machine = Some(machine.clone());
            }
            for (project, rules) in &landing_rules.projects {
                files.entry(*project).or_default().rules.clone_from(rules);
            }
            for (project, landing) in &landings {
                files.entry(*project).or_default().set_landing(landing.clone());
            }
            if let Some((project, landing)) = &timing.project_landing {
                files.entry(*project).or_default().set_landing(landing.clone());
            }
            if let Some(identity) = &timing.settings_owner {
                settings_owner(&mut config, &limits, identity);
                config.core.kinds = Box::new([]);
            }
            if let Some(pages) = timing.forge_pages {
                config.forges[0].web = Some(pages.into());
            }
            if let Some(authority) = timing.close_kind {
                declare_close_kind(&mut config, &mut limits, authority);
            }
            if merge_kind {
                let mut bound = protocol::merge_bound();
                bound.spec = bound.spec.min(limits.tasks.spec_bytes).min(timing.merge_spec_bytes.unwrap_or(u32::MAX));
                bound.result = bound.result.min(limits.tasks.result_bytes);
                let mut jobs = config.core.jobs.to_vec();
                jobs.push(bound);
                jobs.sort_by_key(|job| job.kind.0);
                config.core.jobs = jobs.into_boxed_slice();
            }
            if timing.goal_closer {
                configure_goal_closer(&mut config, &mut limits);
            }
            if let Some(bound) = timing.landing_attempts {
                files.entry(1).or_default().landing.landing_attempts = bound;
            }
            if let Some(entries) = timing.forge_entries {
                limits.forge.entries = entries;
            }
            if let Some(holds) = timing.forge_holds {
                limits.forge.holds = holds;
            }
            if let Some(sign_ins) = timing.sign_ins {
                limits.people.sign_ins = sign_ins;
            }
            if let Some(pending) = timing.forge_pending {
                limits.forge.client.pending = pending;
            }
            if let Some(calls) = timing.forge_calls {
                limits.forge.client.calls = calls;
            }
            if let Some(rate) = timing.forge_rate {
                limits.forge.client.rate = rate;
            }
            if let Some(rows) = timing.forge_rows {
                limits.forge.client.rows = rows;
            }
            if let Some(rows) = timing.decided_per_project {
                limits.forge.decided_per_project = rows;
            }
            if let Some(resources) = timing.forge_resources {
                limits.forge.client.resources = resources;
            }
            if let Some(repositories) = timing.forge_repositories {
                limits.forge.client.repositories = repositories;
            }
            if let Some(holdings) = timing.task_holdings {
                limits.tasks.holdings = holdings;
            }
            if let Some(resources) = timing.forge_resources_per_task {
                limits.forge.resources_per_task = resources;
            }
            if let Some(tasks) = timing.forge_tasks {
                limits.forge.tasks = tasks;
            }
            if let Some(bytes) = timing.message_bytes {
                limits.tasks.message_bytes = bytes;
            }
            if let Some(bytes) = timing.message_result_bytes {
                limits.tasks.result_bytes = bytes;
            }
            if let Some(bytes) = timing.message_inbox_bytes {
                limits.tasks.inbox_bytes = bytes;
            }
            if let Some(subscriptions) = timing.subscriptions {
                limits.tasks.subscriptions = subscriptions;
            }
            if let Some(recipients) = timing.inbox_recipients {
                limits.people.inbox_recipients = recipients;
            }
            if let Some(records) = timing.call_records {
                limits.call_records = records;
            }
            if let Some(workers) = &timing.worker_settings {
                config.core.defaults.workers.clone_from(workers);
            }
            if let Some(workers) = timing.workers {
                limits.fleet.configured_workers = workers;
                limits.fleet.workers = workers;
                limits.people.program_hosts = limits.people.program_hosts.max(workers + 1);
                limits.accounts.program_hosts = limits.accounts.program_hosts.max(workers + 1);
            }
            for worker in &mut config.core.defaults.workers {
                worker.places = limits.fleet.slots;
            }
            if let Some(segments) = timing.authority_segments {
                limits.authority.segments = limits.authority.segments.max(segments);
                limits.tasks.authority_segments = limits.tasks.authority_segments.max(segments);
                limits.forge.authority_segments = limits.forge.authority_segments.max(segments);
            }
            config.core.parts = forge_top::parts::kinds(*config.core.connectors.first().expect("forge connector"));
            (config, limits)
        };
        let mut runtime = crate::oracle::config::copy(&bootstrap);
        if kinds || timing.settings_owner.is_some() || timing.scripted_ways {
            declare_forge_settings(&mut runtime, &limits);
        }
        if let Some(room) = timing.goal_question_room {
            configure_question_room(&mut runtime, &mut limits, room);
            bootstrap = crate::oracle::config::copy(&runtime);
        }
        if let Some(rules) = &timing.landing_deployment {
            configure_landing_deployment(&mut runtime, rules);
        }
        if turn || timing.prepare_job {
            let members = limits.forge.landing_members;
            limits.authority.writes = limits.authority.writes.max(members);
            limits.tasks.holdings = limits.tasks.holdings.max(members);
            if timing.forge_holds.is_none() {
                limits.forge.holds = limits.forge.holds.max(limits.forge.landings * members);
            }
            if timing.forge_resources_per_task.is_none() {
                limits.forge.resources_per_task = limits.forge.resources_per_task.max(members + 1);
                limits.forge.client.resources =
                    limits.forge.client.resources.max(limits.tasks.tasks * limits.forge.resources_per_task);
            }
        }
        if timing.close_kind.is_some() || turn || timing.prepare_job {
            fit_close_carriers(&mut limits);
        }
        if with_change && (!timing.scripted_ways || timing.goal_closer || turn || tier.is_some()) {
            let home = files.entry(1).or_default();
            if home.rules.is_empty() {
                // The scripted procedure stories give their requirements explicitly.
                home.rules = Box::new([engine::LandingRule {
                    connector: 0,
                    kind: 4,
                    enforce: false,
                    pattern: authority::Pattern {
                        segments: Box::new([b"branch".as_slice().into()]),
                        last: authority::Last::Exact(b"fixture-uncovered".as_slice().into()),
                    },
                    ci: false,
                    up_to_date: false,
                    pull_request: true,
                    gates: Box::default(),
                    approvals: Box::default(),
                    sets: Box::default(),
                }]);
            }
        }
        ([(bootstrap, limits), (runtime, limits)], files)
    }

    fn store_limits(
        limits: &engine::Limits,
        timing: &StoryLimits,
        stock: bool,
        deployment: Option<&engine::Limits>,
    ) -> engine::Limits {
        let StoryLimits { turn, tier, .. } = *timing;
        // Keep the world's broad page bounds and align its message codec with the root.
        let mut store_limits = deployment.copied().unwrap_or_else(crate::store::widest);
        if turn || tier.is_some() {
            store_limits.tasks.executor_kinds = limits.tasks.executor_kinds;
            store_limits.tasks.authority_grants = limits.tasks.authority_grants;
            store_limits.authority.grants = limits.authority.grants;
            store_limits.authority.executors = limits.authority.executors;
            store_limits.tasks.result_bytes = limits.tasks.result_bytes;
        }
        if let Some(batch) = timing.batch {
            store_limits.forge.landing_members = store_limits.forge.landing_members.max(u32::from(batch));
            store_limits.tasks.holdings = store_limits.tasks.holdings.max(u32::from(batch));
        }
        store_limits.tasks.holdings = store_limits.tasks.holdings.max(limits.tasks.holdings);
        store_limits.tasks.authority_grants = store_limits.tasks.authority_grants.max(limits.tasks.authority_grants);
        store_limits.authority.grants = store_limits.authority.grants.max(limits.authority.grants);
        store_limits.people.words = limits.people.words;
        store_limits.tasks.message_bytes = limits.tasks.message_bytes;
        store_limits.tasks.spec_bytes = limits.tasks.spec_bytes;
        store_limits.people.spec_bytes = limits.tasks.spec_bytes;
        store_limits.tasks.result_bytes = limits.tasks.result_bytes;
        store_limits.tasks.inbox_bytes = limits.tasks.inbox_bytes;
        store_limits.tasks.executor_kinds = limits.tasks.executor_kinds;
        store_limits.authority.executors = limits.authority.executors;
        store_limits.tasks.charters = limits.tasks.charters;
        store_limits.tasks.contract_choices = limits.tasks.contract_choices;
        if timing.authority_batch.is_some() {
            store_limits.authority.batch = limits.authority.batch;
            store_limits.tasks.tasks = limits.tasks.tasks;
            store_limits.tasks.project_tasks = limits.tasks.project_tasks;
            store_limits.tasks.tree_tasks = limits.tasks.tree_tasks;
            store_limits.tasks.delegates = limits.tasks.delegates;
            store_limits.tasks.batch = limits.tasks.batch;
            store_limits.tasks.inbox_messages = limits.tasks.inbox_messages;
        }
        if timing.result_bytes.is_some() {
            store_limits.forge.client.op_bytes = limits.forge.client.op_bytes;
        }
        if stock {
            store_limits.forge.issue_policy = limits.forge.issue_policy;
            store_limits.forge.client.op_bytes = limits.forge.client.op_bytes;
            store_limits.forge.client.answer_bytes = limits.forge.client.answer_bytes;
            store_limits.forge.client.resources = limits.forge.client.resources;
            store_limits.forge.output = limits.forge.output;
            store_limits.tasks.holdings = limits.tasks.holdings;
            store_limits.journal.writes = limits.journal.writes;
        }
        if timing.second_project
            || timing.project_policy.is_some()
            || timing.settings_owner.is_some()
            || timing.close_kind.is_some()
            || timing.goal_closer
            || timing.landing_attempts.is_some()
        {
            store_limits = *limits;
        }
        if timing.message_bytes.is_some() {
            // Diagnostic fixtures retain broad history pages with the runtime's task codec.
            store_limits = temper_engine_domain_world::store::widest();
            store_limits.tasks = limits.tasks;
            store_limits.authority = limits.authority;
            store_limits.people.words = limits.people.words;
        }
        if timing.inbox_recipients.is_some() {
            store_limits.people.inbox_recipients = limits.people.inbox_recipients;
        }
        if timing.call_records.is_some() {
            store_limits.call_records = limits.call_records;
        }
        if timing.goal_question_room.is_some() {
            store_limits = question_codec(limits);
        }
        if timing.head_job
            || timing.write_job
            || timing.publish_job
            || timing.trial_job
            || timing.land_job
            || timing.warm_job
        {
            store_limits = *limits;
        }
        store_limits
    }

    fn plain_store(limits: &engine::Limits, with_read: bool, with_change: bool) -> Store {
        use crate::store::Layout;
        use std::sync::OnceLock;

        // Reuse only the admitted codec sizing of the fixed forge fixtures.
        // A variant with different bounds still goes through full admission.
        static LAYOUTS: [[OnceLock<Layout>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];
        let layout = LAYOUTS[usize::from(with_read)][usize::from(with_change)].get_or_init(|| {
            let timing = StoryLimits::default();
            let ([(_, root), _], _) =
                Self::configurations(with_read, with_change, paths::Gate::default(), None, &timing, None, &[]);
            Layout::admit(&Self::store_limits(&root, &timing, false, None))
        });
        if layout.matches(limits) { Store::with_layout(layout, true) } else { Store::with_limits(limits) }
    }

    /// The stock change world's restart inputs without bootstrapping its store or peers.
    #[must_use]
    pub fn stock_restart_inputs(
        defaults: &jig_domain_core::settings::Defaults,
        model: &engine::Model,
        limits: &engine::Limits,
    ) -> (engine::Config, engine::Limits) {
        let timing = StoryLimits::default();
        let stock = Some((defaults, model, Some(limits)));
        let ([(_, mut limits), (mut config, _)], _) = Self::configurations(
            true,
            true,
            paths::Gate { agent: true, ..paths::Gate::default() },
            None,
            &timing,
            stock,
            &[],
        );
        Self::fit_fixture_limits(&mut limits, true, None, &timing, stock);
        declare_forge_settings(&mut config, &limits);
        (config, limits)
    }

    fn fit_fixture_limits(
        limits: &mut engine::Limits,
        with_change: bool,
        documents: Option<jig_domain_core::documents::DocumentLimits>,
        timing: &StoryLimits,
        stock: Option<(&jig_domain_core::settings::Defaults, &engine::Model, Option<&engine::Limits>)>,
    ) {
        let StoryLimits { tasks, slots, landing_members, .. } = *timing;
        // Match production's derived document bounds to the admitted authorities.
        limits.documents = paths::document_limits(documents.unwrap_or(limits.documents), limits);
        // Keep each forge scenario's complete decision in one journal cohort.
        limits.journal.writes = if stock.is_some_and(|(_, _, deployment)| deployment.is_some()) {
            DEPLOYMENT_FORGE_WRITES
        } else if stock.is_some() {
            STOCK_FORGE_WRITES
        } else if tasks == Some(8) {
            journal::TREE_WRITES
        } else if !with_change {
            journal::WALKING_WRITES
        } else if landing_members == Some(0) {
            EMPTY_LANDING_WRITES
        } else if slots == Some(8) {
            EIGHT_SLOT_FORGE_WRITES
        } else {
            CHANGE_WRITES
        };
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "one fixture configures the policy, fake, and bounds for root forge stories"
    )]
    fn configured_settings(
        with_read: bool,
        with_change: bool,
        silent_ci: bool,
        passes: u32,
        gate: paths::Gate,
        documents: Option<jig_domain_core::documents::DocumentLimits>,
        timing: &StoryLimits,
        stock: Option<(&jig_domain_core::settings::Defaults, &engine::Model, Option<&engine::Limits>)>,
        charter_documents: &[jig_domain_core::Document],
    ) -> Self {
        let ([(mut bootstrap, mut limits), (mut config, _)], landing_files) =
            Self::configurations(with_read, with_change, gate, documents, timing, stock, charter_documents);
        let StoryLimits { turn, tier, across, library_gate_latency, landing_members, .. } = *timing;
        let mut fake_config = forge_world::fake_config();
        fake_config.limits.repositories = timing.forge_peer_repositories.unwrap_or(2);
        if let Some(commits) = timing.forge_commits {
            fake_config.limits.commits = commits;
        }
        if let Some(files) = timing.forge_files {
            fake_config.limits.files = files;
        }
        if let Some(users) = timing.forge_users {
            fake_config.limits.users = users;
        }
        if let Some(branches) = timing.forge_branches {
            fake_config.limits.branches = branches;
        }
        if stock.is_some() {
            // The peer accepts the same whole issue bodies and retained comments.
            fake_config.limits.body_bytes = limits.forge.issue_policy.body_bytes;
            fake_config.limits.title_bytes = limits.forge.issue_policy.title_bytes;
            fake_config.limits.comments = limits.forge.issue_policy.milestones;
        }
        if let Some(bytes) = timing.forge_body_bytes {
            fake_config.limits.body_bytes = bytes;
        }
        if let Some(statuses) = timing.forge_statuses {
            fake_config.limits.statuses = statuses;
        }
        if let Some(calls) = timing.forge_peer_calls {
            fake_config.limits.calls = calls;
        }
        if turn {
            fake_config.limits.branches = fake_config.limits.branches.max(2 * u32::from(timing.batch.unwrap_or(1)) + 2);
            fake_config.limits.workflows = 1;
            fake_config.limits.workflow_runs = 8;
        }
        if tier.is_some() {
            // The baseline, range, rerun and probes coexist with ordinary CI runs.
            fake_config.limits.workflows = 2;
            fake_config.limits.workflow_runs = 16;
            fake_config.limits.branches = fake_config.limits.branches.max(16);
            // Four live changes retain producer and merge statuses beside the baseline.
            fake_config.limits.statuses = 16;
            // The two failed test cases and JUnit wrapper exceed a source file's 128 bytes.
            fake_config.limits.content_bytes = 512;
        }
        if !timing.goal_files.is_empty() {
            let files = u32::try_from(timing.goal_files.len()).expect("goal fixture's method file count");
            // Its method files coexist with the story's ordinary edits.
            fake_config.limits.files += files;
            for (_, bytes) in timing.goal_files {
                fake_config.limits.content_bytes =
                    fake_config.limits.content_bytes.max(u32::try_from(bytes.len()).expect("goal method file"));
            }
        }
        let mut tree: Vec<_> = timing
            .goal_files
            .iter()
            .map(|(path, content)| raw::File { path: (*path).into(), content: (*content).into() })
            .collect();
        let mut library = tree.clone();
        for (project, files) in &landing_files {
            if *project == 1 && !timing.omit_landing_fixture {
                tree.push(raw::File {
                    path: temper_protocol_temper_dir::LANDING_TOML.into(),
                    content: files.landing_file(),
                });
            }
            for checks in &files.checks {
                if checks.repository == forge_world::REPO {
                    fixture_checks(&mut tree, checks);
                } else if across && checks.repository.repository == 4 {
                    fixture_checks(&mut library, checks);
                }
            }
        }
        for tree in [&tree, &library] {
            let added = u32::try_from(tree.len().saturating_sub(timing.goal_files.len())).expect("fixture file count");
            fake_config.limits.files += added;
            for file in tree {
                fake_config.limits.content_bytes =
                    fake_config.limits.content_bytes.max(u32::try_from(file.content.len()).expect("fixture bytes"));
            }
        }
        if tier.is_some_and(|tier| tier.long_job_names) {
            // Admit the overflow story's jobs in the fake, not in the task spec.
            fake_config.limits.contexts = crate::tier_runs::LONG_JOB_COUNT;
            fake_config.limits.name_bytes =
                fake_config.limits.name_bytes.max(crate::tier_runs::LONG_JOB_NAME_BYTES + 11);
        }
        let mut fake = fake::Domain::new(&fake_config, timing.scheduling_seed.unwrap_or(71));
        let setup = raw::Setup {
            workflows: crate::tier_runs::workflows(
                tier,
                if turn {
                    Box::new([raw::Workflow {
                        requirements: Box::new([]),
                        fails: Box::new([]),
                        flaky: Box::new([]),
                        report: timing.dispatch_by_test.then(|| raw::Report {
                            artifact: b"failed".as_slice().into(),
                            format: raw::ReportFormat::Lines,
                            deflate: false,
                        }),
                        select: timing.dispatch_by_test.then(|| b"temper_tests".as_slice().into()),
                        file: b"gate.yml".as_slice().into(),
                        jobs: Box::new([b"test".as_slice().into()]),
                        latency_min: timing.landing_gate_latency.unwrap_or(Duration::from_secs(1)),
                        latency_max: timing.landing_gate_latency.unwrap_or(Duration::from_secs(1)),
                        silent: 0,
                        passes: timing.dispatch_passes.unwrap_or(1000),
                        cue: timing.dispatch_tests.map(|path| raw::Cue::Tests { path: path.into() }),
                    }])
                } else {
                    Box::new([])
                },
            ),
            id: 2,
            name: Box::from(&b"org/repo"[..]),
            default: Box::from(&b"main"[..]),
            tree: tree.into_boxed_slice(),
            labels: Box::new([]),
            checks: raw::Checks {
                sequence: None,
                head_pace: Box::new([]),
                cues: Box::new([]),
                contexts: if let Some(contexts) = timing.ci_contexts {
                    contexts.iter().map(|context| Box::from(*context)).collect()
                } else if turn {
                    Box::new([])
                } else {
                    Box::new([Box::from(&b"build"[..])])
                },
                latency_min: Duration::ZERO,
                latency_max: Duration::ZERO,
                silent: if silent_ci { 1000 } else { 0 },
                passes,
                reruns: 0,
                cue: None,
            },
            protection: None,
            hooked: timing.primary_pull_news || timing.branch_hooks,
        };
        fake::repository(&mut fake, &fake_config, setup.clone());
        if across {
            let mut setup = setup;
            setup.hooked = false;
            if let Some(latency) = library_gate_latency {
                for workflow in &mut setup.workflows {
                    workflow.latency_min = latency;
                    workflow.latency_max = latency;
                }
            }
            fake::repository(
                &mut fake,
                &fake_config,
                raw::Setup { id: 4, name: b"org/lib".as_slice().into(), tree: library.into_boxed_slice(), ..setup },
            );
            fake::grant(&mut fake, b"org/lib", 1, raw::Permission::Admin);
            fake::grant(&mut fake, b"org/lib", 2, raw::Permission::Write);
            fake::grant(&mut fake, b"org/lib", 7, raw::Permission::Read);
        }
        fake::grant(&mut fake, b"org/repo", 1, raw::Permission::Admin);
        fake::grant(&mut fake, b"org/repo", 2, raw::Permission::Write);
        fake::grant(&mut fake, b"org/repo", 7, raw::Permission::Read);
        if turn {
            fake::manual_merges(
                &mut fake,
                b"org/repo",
                raw::ManualMerges { allow_manual_merge: true, autodetect_manual_merge: true },
            );
            if across {
                fake::manual_merges(
                    &mut fake,
                    b"org/lib",
                    raw::ManualMerges { allow_manual_merge: true, autodetect_manual_merge: true },
                );
            }
        }
        let fake_env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: fake_config };
        Self::fit_fixture_limits(&mut limits, with_change, documents, timing, stock);
        if timing.trial_job {
            configure_change_job(&mut config, &mut limits, temper_engine_service_vocabulary::limits::trial_bound());
        }
        if timing.warm_job {
            configure_change_job(&mut config, &mut limits, temper_engine_service_vocabulary::limits::warm_bound());
        }
        if timing.land_job {
            // Lost land answers exercise write readback, not a resubmitted lease.
            limits.tasks.retries.lost.retries = 0;
            configure_change_job(&mut config, &mut limits, temper_engine_service_vocabulary::limits::land_bound());
        }
        if timing.head_job {
            configure_change_job(&mut config, &mut limits, temper_engine_service_vocabulary::limits::head_bound());
        }
        if timing.write_job {
            configure_change_job(&mut config, &mut limits, temper_engine_service_vocabulary::limits::write_bound());
        }
        if timing.publish_job {
            configure_change_job(
                &mut config,
                &mut limits,
                temper_engine_service_vocabulary::limits::publish_ways_bound(),
            );
        }
        if timing.head_job
            || timing.write_job
            || timing.publish_job
            || timing.trial_job
            || timing.land_job
            || timing.warm_job
        {
            fit_close_carriers(&mut limits);
            // The job fixture opens from the same configuration as its cold root.
            bootstrap = if timing.write_job || timing.publish_job {
                forge_bootstrap(&config)
            } else {
                crate::oracle::config::copy(&config)
            };
        }
        let deployment = stock.and_then(|(_, _, deployment)| deployment);
        let store_limits = Self::store_limits(&limits, timing, stock.is_some(), deployment);
        let store = if stock.is_some() {
            Store::with_limits(&store_limits)
        } else {
            Self::plain_store(&store_limits, with_read, with_change)
        };
        let store = crate::fixtures::restored_over(store.stage_bootstrap(), bootstrap, &limits);
        if with_change {
            declare_forge_settings(&mut config, &limits);
        }
        if landing_members == Some(0) {
            config.landing_held = true;
        }
        let period_budget = config.core.defaults.rules.period_spend;
        Self::assemble(Parts {
            restart_config: config,
            landing_files,
            limits,
            now: Time::ZERO,
            wall: Wall::EPOCH,
            store,
            fake,
            fake_env,
            branch_hooks: timing.branch_hooks,
            primary_pull_news: timing.primary_pull_news,
            auto_prepare: turn,
            gate,
            period_budget,
            checks_on: true,
        })
    }

    /// The one field list of a world, from the parts that differ between a fresh one and a fork.
    #[expect(clippy::too_many_lines, reason = "the world's one field list")]
    fn assemble(parts: Parts) -> Self {
        let setup = Box::new(crate::forge_setup::ForgeSetup::new(&parts.fake_env.limits));
        let Parts {
            restart_config,
            landing_files,
            limits,
            now,
            wall,
            store,
            fake,
            fake_env,
            branch_hooks,
            primary_pull_news,
            auto_prepare,
            gate,
            period_budget,
            checks_on,
        } = parts;
        let checks = crate::checks::Checks::new(restart_config.core.seed);
        let mut ends = crate::ends::Ends::new(restart_config.core.seed, crate::ends::OPENING);
        ends.restarted(now);
        Self {
            restarts: None,
            workload_deadlines: None,
            restart_calls: None,
            checks,
            inspection: Inspection::new("engine", temper_engine_inspect::KINDS),
            bounds: None,
            iteration: 0,
            checks_on,
            ends,
            landing_files,
            setup,
            idle_revision: None,
            checked_quiet: None,
            oracle_documents: Vec::new(),
            ways_documents: Vec::new(),
            watch_ends: None,
            watch_refusals: None,
            forges_documents: Vec::new(),
            bases_documents: Vec::new(),
            documents: Vec::new(),
            milestone_reads: Vec::new(),
            need_reads: Vec::new(),
            finding_reads: Vec::new(),
            copy_reads: Vec::new(),
            chats_reads: Vec::new(),
            view_reads: Vec::new(),
            documents_reads: Vec::new(),
            handed_file_reads: Vec::new(),
            held_file_reads: None,
            oracle_watcher: 0x4e33,
            broken: false,
            oracle_running: false,
            oracle_peer: None,
            creating: jig_test_profile::fixtures::Creating::new(&restart_config.core, limits.tasks.tree_tasks),
            root: engine::Domain::new(crate::oracle::config::copy(&restart_config), &limits)
                .expect("valid engine configuration"),
            restart_config,
            env: Env { now, wall, limits },
            out: Queue::uncapped(),
            events: VecDeque::from([engine::Event::Restart { pending: store.pending_generation }]),
            store,
            changed_tasks: Vec::new(),
            fake,
            fake_env,
            fake_out: Queue::uncapped(),
            branch_hooks,
            primary_pull_news,
            pending: BTreeMap::new(),
            pending_repositories: BTreeMap::new(),
            wire_calls: BTreeMap::new(),
            located_names: BTreeMap::new(),
            run_repositories: BTreeMap::new(),
            forge_calls: 0,
            forge_reads: None,
            scripted_forge_reads: Vec::new(),
            scripted_forge_attempts: None,
            adopted: Vec::new(),
            links: crate::link::Links::default(),
            link_answers: Vec::new(),
            work_answers: None,
            ways_reads: Vec::new(),
            ways_batches: Vec::new(),
            limit_settings: Vec::new(),
            follow_answers: Vec::new(),
            finding_triages: Vec::new(),
            signed_in: None,
            web_replies: Vec::new(),
            assigned: Vec::new(),
            held_assignments: None,
            jobs: Vec::new(),
            job_channels: std::collections::BTreeMap::new(),
            push_answers: BTreeMap::new(),
            job_workspaces: BTreeMap::new(),
            auto_prepare,
            delivered_messages: BTreeMap::new(),
            answers: Vec::new(),
            call_errors: Vec::new(),
            call_notices: Vec::new(),
            reads: Vec::new(),
            panels: Vec::new(),
            approvals: Vec::new(),
            protocol: Protocol::default(),
            immediate: VecDeque::new(),
            defer_note_answers: false,
            held_application_notes: None,
            period: None,
            period_budget,
            fail_job_reads: false,
            comparisons_too_large: false,
            fail_tree_reads: false,
            fail_temper_reads: false,
            fail_brief_reads: None,
            interrupt_repair_briefs: false,
            slow_brief_reads: false,
            files_too_large: false,
            comparison_delay: None,
            slow_branch: None,
            slow_branch_latency: Duration::from_secs(20),
            review_files_delay: None,
            job_read_delay: None,
            repair_checks_delay: None,
            gate,
            held_reads: None,
            held_milestone_starts: None,
            hold_reads_at_any_step: false,
            hold_read_for: None,
            busy_reads: false,
            unavailable: false,
            unavailable_calls: Vec::new(),
            fail_issue_finds: false,
            failed_issue_finds: 0,
            held_comparisons: None,
            fail_comparisons: false,
            hold_write_answers: None,
            lose_issue_close: None,
            lost_issue_close: None,
            held_write_answers: Vec::new(),
            lagging_pull_head: None,
            hold_ancestry_answers: false,
            held_ancestry_answers: Vec::new(),
            lose_writes: 0,
            lose_issue_write: None,
            lose_merges: 0,
            held_merge_calls: None,
            forgejo_merge_divergence: false,
            fail_issue_writes: false,
            fail_open_writes: false,
            fail_open_in: None,
            issue_write_times: Vec::new(),
            drained: None,
            restarting: Vec::new(),
            unsettled: Vec::new(),
            busy_calls: 0,
            tick_interval: Duration::from_millis(100),
            forge_resume_on_tick: false,
            acknowledgements: None,
            worker_answers: BTreeMap::new(),
            merges: 0,
            writes: Vec::new(),
            repository_writes: Vec::new(),
        }
    }

    /// The configured pages base, before a multi-project fixture rebuilds startup.
    #[must_use]
    pub fn with_forge_pages(mut self, pages: &[u8]) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.restart_config.forges[0].web = Some(pages.into());
        self
    }

    /// Keep a scripted watch session valid across a simulated tier workflow.
    #[must_use]
    pub fn with_sign_in_lifetime(mut self, lifetime: Duration) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.people.sign_in_lifetime = lifetime;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid sign-in configuration");
        self
    }

    /// Set the transient retry cadence before startup.
    #[must_use]
    pub fn with_transient_retry(mut self, retry: tasks::Retry) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.tasks.retries.transient = retry;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid transient retry configuration");
        self
    }

    /// Set the infrastructure retry cadence before startup.
    #[must_use]
    pub fn with_infrastructure_retry(mut self, retry: tasks::Retry) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.tasks.retries.infrastructure = retry;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid infrastructure retry configuration");
        self
    }

    /// A second project with the same owner and policy, before startup.
    #[must_use]
    pub fn with_second_project(mut self) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "project configuration precedes startup");
        second_project(&mut self.restart_config, &mut self.env.limits);
        self.creating =
            jig_test_profile::fixtures::Creating::new(&self.restart_config.core, self.env.limits.tasks.tree_tasks);
        let mut bootstrap = crate::oracle::config::copy(&self.restart_config);
        bootstrap.core.kinds = Box::new([]);
        self.store = crate::fixtures::restored_over(self.store.fresh(&self.env.limits), bootstrap, &self.env.limits);
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid two-project configuration");
        self
    }

    /// Start with a smaller batch and member bound, keeping the provider and store's room for a later restart.
    #[must_use]
    pub fn with_landing_batch(mut self, batch: u16) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.env.limits.forge.landing_members = u32::from(batch);
        if self.landing_files.entry(1).or_default().landing.batch != batch {
            self.landing_files.get_mut(&1).expect("landing fixture").landing.batch = batch;
            self.write_fixture_landing(1);
        }
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("initial batch configuration");
        self
    }

    /// Configure an additional project's verification policy before startup.
    #[must_use]
    pub fn with_project_landing(mut self, project: u32, landing: temper_landing_fixtures::ProjectLanding) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.landing_files.entry(project).or_default().set_landing(landing);
        self.write_fixture_landing(project);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("project verification configuration");
        self
    }

    /// Give a repair or idle-time story its home file before adoption.
    pub fn configure_landing_file(&mut self, project: u32, landing: forge_top::settings::ProjectLanding) {
        assert_eq!(self.env.now, Time::ZERO);
        self.landing_files.entry(project).or_default().landing = landing;
        self.write_fixture_landing(project);
    }

    /// Let Jig send the deployment's settings facts to the forge before catch-up.
    pub fn declare_settings_kinds(&mut self) {
        assert_eq!(self.env.now, Time::ZERO, "settings kinds precede startup");
        assert!(!self.root.ready(), "settings kinds precede startup");
        if self.restart_config.core.kinds.is_empty() {
            declare_forge_settings(&mut self.restart_config, &self.env.limits);
            self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
                .expect("valid settings kinds");
        }
    }

    /// Choose the settings owner's identity and admit settings kinds before the world's first input.
    #[must_use]
    pub fn with_settings_owner(self, identity: &people::IdentityKey) -> Self {
        self.with_settings_owner_configured(identity, |_| {})
    }

    /// Edit a settings story's configuration before its one owner bootstrap.
    #[must_use]
    pub fn with_settings_owner_configured(
        mut self,
        identity: &people::IdentityKey,
        configure: impl FnOnce(&mut engine::Config),
    ) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "owner identity precedes startup");
        configure(&mut self.restart_config);
        settings_owner(&mut self.restart_config, &self.env.limits, identity);
        let mut bootstrap = crate::oracle::config::copy(&self.restart_config);
        bootstrap.core.kinds = Box::new([]);
        self.store = crate::fixtures::restored_over(self.store.fresh(&self.env.limits), bootstrap, &self.env.limits);
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid owner identity");
        self
    }

    /// The next restart's root is a box's: it offers an owned forge's set up.
    pub fn under_the_box(&mut self) {
        self.restart_config.under_box = true;
    }

    /// An owned forge on a box, before bootstrap (temper/docs/design/testing/checks.md, 4).
    #[must_use]
    pub fn with_box_setup(mut self) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "box setup precedes startup");
        self.restart_config.under_box = true;
        self.restart_config.forges[0].mode = forge_top::Mode::Owned;
        let owner = self.restart_config.core.owners[0].identity.clone();
        let mut owners = self.restart_config.core.owners.into_vec();
        owners.push(people::InitialOwner { project: people::DEPLOYMENT, identity: owner });
        self.restart_config.core.owners = owners.into_boxed_slice();
        let mut bootstrap = crate::oracle::config::copy(&self.restart_config);
        bootstrap.core.kinds = Box::new([]);
        self.store = crate::fixtures::restored_over(self.store.fresh(&self.env.limits), bootstrap, &self.env.limits);
        self.store.seed(
            Box::new([Record::Forge {
                row: Box::new(forge_top::Stored::Forge(forge_top::ForgeRecord {
                    link_client: None,
                    number: 1,
                    kind: forge_top::Kind::Forgejo,
                    mode: forge_top::Mode::Owned,
                    state: forge_top::ForgeState::Kept,
                    place: forge_top::Place {
                        api: forge_top::Address { host: b"forge.example".as_slice().into(), port: 443, tls: None },
                        git: Box::new([]),
                        web: None,
                    },
                    read_only: false,
                    bot: forge_top::Bot { login: b"temper".as_slice().into(), name: Box::new([]), email: Box::new([]) },
                    asked: false,
                    first: None,
                    git_program: None,
                    person: None,
                })),
            }]),
            Box::new([]),
        );
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid box setup");
        self
    }

    /// Start with only the offered sign-in provider, without a seeded deployment payer.
    #[must_use]
    pub fn with_personal_plan(mut self, provider: jig_domain_accounts::Provider) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "plan provider precedes world startup");
        let config = &mut self.restart_config;
        config.core.settings.llm_providers.providers = Box::new([provider]);
        config.core.defaults.providers = jig_test_profile::fixtures::provider_references(&config.core.settings);
        self.store = crate::fixtures::first_start_over(
            self.store.fresh(&self.env.limits),
            forge_bootstrap(config),
            &self.env.limits,
        );
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(config), &self.env.limits)
            .expect("valid plan provider configuration");
        self
    }

    /// Replace the forge client's admission bounds before the world's first input.
    /// The bootstrap rows and scripted worker retain their configured policy.
    #[must_use]
    pub fn with_forge_client(mut self, limits: skein_forge_client::Limits) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "client limits precede world startup");
        assert!(!self.root.ready(), "client limits precede bootstrap");
        self.env.limits.forge.client = limits;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid client admission bounds");
        self
    }

    /// Give history reads the same settings bounds as the root before startup.
    #[must_use]
    pub fn with_settings_history(mut self) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "history bounds precede world startup");
        assert!(!self.root.ready(), "history bounds precede bootstrap");
        let rows = self.store.rows.values().cloned().collect();
        self.store = self.store.fresh(&self.env.limits);
        self.store.seed(rows, Box::new([]));
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self
    }

    /// Configure a second model, allowed by charter 2 alone, before the world's first input.
    #[must_use]
    pub fn with_producer_model(mut self, name: &[u8]) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "models precede world startup");
        assert!(!self.root.ready(), "models precede bootstrap");
        let settings = &mut self.restart_config.core.settings;
        let mut second = settings.models[0].clone();
        second.name = name.into();
        settings.models = Box::new([settings.models[0].clone(), second.clone()]);

        let producer = self
            .restart_config
            .core
            .defaults
            .charters
            .iter_mut()
            .find(|charter| charter.number == 2)
            .expect("producer charter 2");
        producer.policy.alternatives = Box::new([second]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid producer model configuration");
        self
    }

    /// Add models on the scripted model's source, before the world's first input.
    #[must_use]
    pub fn with_extra_models(mut self, names: &[&[u8]]) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "models precede world startup");
        assert!(!self.root.ready(), "models precede bootstrap");
        let settings = &mut self.restart_config.core.settings;
        let main = &settings.models[0];
        settings.models = std::iter::once(main.clone())
            .chain(names.iter().map(|name| engine::Model { name: (*name).into(), ..main.clone() }))
            .collect();
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid test model catalogue");
        self
    }

    /// Give the engine a clean prepare outcome as the scripted worker gives it.
    pub fn prepare_tick(&mut self) {
        self.tick();
    }
    pub fn manual_prepare_jobs(&mut self) {
        self.auto_prepare = false;
    }
    pub fn automatic_prepare_jobs(&mut self) {
        self.auto_prepare = true;
    }
    fn complete_prepare(&mut self) {
        let Some(index) = self.jobs.iter().position(|job| job.kind == jig_domain_link::JobKind(1)) else { return };
        let result = self.push_prepare();
        let job = self.jobs.remove(index);
        let event = self.protocol.answer_job(
            Token::new(7),
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } },
        );
        self.send(event);
    }

    /// Push the worker's prefixes without answering, for a lost or delayed answer.
    pub fn push_prepare(&mut self) -> Box<[u8]> {
        let job = self.jobs.iter().find(|job| job.kind == jig_domain_link::JobKind(1)).expect("prepare job");
        let attempt = (Token::new(7), job.run.raw(), job.attempt.raw());
        let workspace = self.job_workspaces.get(&job.run.raw()).expect("typed prepare items").clone();
        let item = &workspace.repositories[0];
        let landing = job.workspace.as_ref().expect("prepare workspace").workstream;
        let spec = job.spec.clone();
        let row = self
            .store
            .rows
            .values()
            .find_map(|record| match record {
                Record::Forge { row } => match row.as_ref() {
                    forge_top::Stored::Landing(row) if row.landing.task == landing => Some(row.clone()),
                    _ => None,
                },
                Record::Core(_) => None,
            })
            .expect("job's landing");
        let spec = temper_protocol_worker_wire::v1::JobSpec::decode(
            &temper_protocol_worker_wire::v1::CEILINGS,
            &mut skein_lib::Reader::new(&spec),
        )
        .expect("prepare spec");
        assert_eq!(spec.command.as_ref(), b"");
        let request: serde_json::Value = serde_json::from_slice(&spec.request).expect("prepare request");
        assert_eq!(request["hooks"], true);
        let engine::ForgeStart::Commit(from) = item.start else { panic!("immutable stack start") };
        assert_eq!(request["from"], String::from_utf8(engine::commit_text(&from).into_vec()).expect("from hex"));
        let mut base = fake::commit_count(&from).expect("fake base");
        let members = request["members"].as_array().expect("stack members");
        assert_eq!(
            item.prefixes.as_ref(),
            members
                .iter()
                .map(|member| Box::<[u8]>::from(member["prefix"].as_str().expect("prefix branch").as_bytes()))
                .collect::<Vec<_>>()
        );
        assert!(item.push.is_none());
        assert!(item.save.is_none());
        let mut combined = Vec::new();
        for member in members {
            let position = usize::try_from(member["number"].as_u64().expect("member number")).expect("position") - 1;
            let saved = &row.landing.members[position];
            let head = fake::commit_count(&saved.head.expect("member head")).expect("fake head");
            let files = forge_world::landings::stack_files(&self.fake, base, head, self.fake_env.limits.limits.commits);
            let brings = row.landing.round.upstream.is_some_and(|upstream| {
                let text = forge_top::commit_text(&upstream);
                assert_eq!(request["train_upstream"], core::str::from_utf8(&text).expect("upstream text"));
                let upstream = fake::commit_count(&upstream).expect("fake upstream");
                let raw::Answer::Commits { commits } = self.external_at(
                    if item.provider.repository == 2 { b"org/repo" } else { b"org/lib" },
                    1,
                    raw::Op::Read(raw::Read::Commits { before: base, after: upstream }),
                ) else {
                    panic!("upstream commits")
                };
                commits.iter().any(|commit| self.fake.is_ancestor(commit.id, head))
            });
            let combine = member.get("combine").unwrap_or(&request["combine"]);
            let squash = combine == "squash" && !brings;
            let message = member[if squash { "squash" } else { "message" }].as_str().expect("member message");
            let candidate = fake::commit_tree(
                &mut self.fake,
                &self.fake_env.limits,
                Some(base),
                if squash { None } else { Some(head) },
                files,
                message.as_bytes(),
            )
            .expect("prepared commit");
            let repository = if item.provider.repository == 2 { b"org/repo".as_slice() } else { b"org/lib".as_slice() };
            if let Some(existing) = self.fake.branch(repository, &saved.branch) {
                assert_eq!(
                    self.fake.object(existing).expect("existing prefix").tree.iter().collect::<Vec<_>>(),
                    self.fake.object(candidate).expect("rebuilt prefix").tree.iter().collect::<Vec<_>>(),
                    "reuse the whole tree"
                );
                assert!(self.fake.is_ancestor(base, existing), "prefix contains the one below");
                assert!(squash || self.fake.is_ancestor(head, existing), "merge prefix contains the member");
                base = existing;
            } else {
                self.worker_push(attempt, item, &saved.branch, candidate, 1);
                base = candidate;
            }
            combined.push(serde_json::json!({"member": position + 1, "by": if squash { "squash" } else { "merge" }}));
        }
        serde_json::to_vec(&serde_json::json!({"combined": combined})).expect("result").into()
    }

    /// Let the engine commit the ask before this scripted worker moves a branch.
    pub fn ask_push(
        &mut self,
        attempt: (Token, u64, u64),
        tag: u64,
        branch: &[u8],
        expected: Option<u64>,
        commit: u64,
    ) -> Option<worker_wire::Answer> {
        self.ask_admission(
            attempt,
            worker_wire::Admit {
                merge_base: None,
                finish_hook: false,
                documents_parent: None,
                claims: None,
                documents: None,
                offer: None,
                rewind: false,
                tag,
                branch: branch.into(),
                expected: expected.map(translate::commit),
                commit: translate::commit(commit),
            },
        )
    }

    pub fn ask_admission(
        &mut self,
        attempt: (Token, u64, u64),
        ask: worker_wire::Admit,
    ) -> Option<worker_wire::Answer> {
        self.ask_worker(attempt, &worker_wire::Ask::Admit(Box::new(ask)))
    }

    pub fn ask_worker(&mut self, attempt: (Token, u64, u64), ask: &worker_wire::Ask) -> Option<worker_wire::Answer> {
        self.ask_worker_bytes(attempt, temper_protocol_worker_wire::ask(ask))
    }

    pub fn ask_worker_bytes(&mut self, attempt: (Token, u64, u64), bytes: Box<[u8]>) -> Option<worker_wire::Answer> {
        let (number, event) = self.protocol.ask_worker_bytes(attempt, bytes);
        self.send(event);
        for _ in 0..STEPS {
            if let Some(answer) = self.push_answers.remove(&number) {
                return match answer {
                    host::AskAnswer::Bytes(bytes) => Some(
                        worker_wire::Answer::decode(&worker_wire::CEILINGS, &mut skein_lib::Reader::new(&bytes))
                            .expect("encoded push answer"),
                    ),
                    host::AskAnswer::Refused => None,
                };
            }
            // Drain the ready store and link steps without moving the clock or
            // re-entering the prepare job that may be waiting on this answer.
            self.iteration += 1;
            self.changed_tasks.clear();
            self.tick_at_now(None, true, false);
        }
        panic!("push ask {number} for {attempt:?} did not answer");
    }

    /// A worker push is leased on the head it just read, including absence.
    pub fn worker_push(
        &mut self,
        attempt: (Token, u64, u64),
        item: &engine::ForgeRepository,
        branch: &[u8],
        commit: u64,
        user: u64,
    ) {
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let expected = self.fake.branch(&repository, branch);
        assert_eq!(
            self.ask_push(attempt, item.tag, branch, expected, commit),
            Some(worker_wire::Answer::Admitted),
            "push to {branch:?} for {attempt:?}"
        );
        let op = if expected.is_some() {
            raw::Git::Push { branch: branch.into(), commit, expected }
        } else {
            raw::Git::PushNew { branch: branch.into(), commit }
        };
        let answer = self.external_at(&repository, user, raw::Op::Git(op));
        assert_eq!(
            answer,
            if expected.is_some() {
                raw::Answer::Pushed(raw::Pushed::Pushed)
            } else {
                raw::Answer::PushNew { existing: None }
            }
        );
    }

    /// Push to the named branch of this run's only checkout.
    pub fn run_push(&mut self, run: &engine::Assignment, branch: &[u8], commit: u64, user: u64) {
        self.worker_push((Token::new(7), run.task, run.attempt), &run.workspace.repositories[0], branch, commit, user);
    }

    /// Edit one file at the tip of an existing branch and push it as this run.
    pub fn run_push_edit(
        &mut self,
        run: &engine::Assignment,
        branch: &[u8],
        path: &[u8],
        content: &[u8],
        user: u64,
    ) -> u64 {
        let item = &run.workspace.repositories[0];
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let parent = self.fake.branch(&repository, branch).expect("branch to edit");
        let commit = self.worker_commit(parent, path, content);
        self.run_push(run, branch, commit, user);
        commit
    }

    /// The hosted job's only writable repository, from its assignment.
    pub fn job_push(&mut self, channel: Token, job: &host::JobAssignment, branch: &[u8], commit: u64, user: u64) {
        let item = self.job_workspaces.get(&job.run.raw()).expect("job items").repositories[0].clone();
        self.worker_push((channel, job.run.raw(), job.attempt.raw()), &item, branch, commit, user);
    }

    /// Keep unrelated files when the story scripts a worker's tree.
    #[must_use]
    pub fn files_with(&self, parent: u64, edits: &[(&[u8], &[u8])]) -> Box<[raw::File]> {
        let tree = &self.fake.object(parent).expect("parent of the delivery").tree;
        let mut files: Vec<_> = tree
            .iter()
            .filter(|(path, _)| !edits.iter().any(|(edit, _)| *edit == path.as_ref()))
            .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
            .collect();
        files
            .extend(edits.iter().map(|(path, content)| raw::File { path: (*path).into(), content: (*content).into() }));
        files.into_boxed_slice()
    }

    /// Store a commit as checkout does before asking to move its destination.
    pub fn worker_commit(&mut self, parent: u64, path: &[u8], content: &[u8]) -> u64 {
        let files = self.files_with(parent, &[(path, content)]);
        fake::commit_tree(&mut self.fake, &self.fake_env.limits, Some(parent), None, files, b"added")
            .expect("worker commit fits")
    }

    /// Set the project's flake policy before restoring its settings.
    #[must_use]
    pub fn with_flakes(mut self, flakes: forge_top::settings::Flakes) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "flake policy precedes startup");
        self.landing_files.entry(1).or_default().landing.flakes = Some(flakes);
        self.write_fixture_landing(1);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid flake policy configuration");
        self
    }

    /// Set the deployment's hook ceiling, in milliseconds, before startup.
    #[must_use]
    pub fn with_hook_ceiling(mut self, millis: u32) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "hook ceiling precedes startup");
        self.env.limits.forge.hook_timeout_max_ms = millis;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid hook ceiling configuration");
        self
    }

    /// Install the finish kind before testing a worker's declaration and placement.
    #[must_use]
    pub fn with_finish_job(mut self) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        let mut jobs = self.restart_config.core.jobs.to_vec();
        let finish = temper_engine_service_vocabulary::limits::finish_bound();
        if !jobs.iter().any(|bound| bound.kind == finish.kind) {
            jobs.push(finish);
        }
        self.restart_config.core.jobs = jobs.into_boxed_slice();
        let bootstrap = forge_bootstrap(&self.restart_config);
        self.store = crate::fixtures::restored_over(self.store.fresh(&self.env.limits), bootstrap, &self.env.limits);
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid finish job configuration");
        self
    }

    /// Set a goal closer's attempt bound before startup.
    #[must_use]
    pub fn with_landing_attempts(mut self, bound: u8) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "attempt configuration precedes startup");
        self.landing_files.entry(1).or_default().landing.landing_attempts = bound;
        self.write_fixture_landing(1);
        self.store = crate::fixtures::restored_over(
            self.store.fresh(&self.env.limits),
            forge_bootstrap(&self.restart_config),
            &self.env.limits,
        );
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid attempt configuration");
        self
    }

    /// Give these stories the goal closer's procedure without changing other fixtures.
    #[must_use]
    pub fn with_goal_closer(mut self) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "closer authority precedes startup");
        configure_goal_closer(&mut self.restart_config, &mut self.env.limits);
        self.creating =
            jig_test_profile::fixtures::Creating::new(&self.restart_config.core, self.env.limits.tasks.tree_tasks);
        let mut codec = self.env.limits;
        codec.tasks = self.env.limits.tasks;
        codec.authority = self.env.limits.authority;
        let mut bootstrap = crate::oracle::config::copy(&self.restart_config);
        bootstrap.core.kinds = Box::new([]);
        self.store = crate::fixtures::restored_over(self.store.fresh(&codec), bootstrap, &self.env.limits);
        self.events = VecDeque::from([engine::Event::Restart { pending: self.store.pending_generation }]);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid closer configuration");
        self
    }

    /// Replace the deployment's landing rules before the world's first input.
    #[must_use]
    #[expect(clippy::needless_pass_by_value, reason = "the world builder takes ownership of its startup rule inputs")]
    pub fn with_landing_deployment(mut self, rules: Box<[engine::LandingRule]>) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "landing rules precede world startup");
        assert!(!self.root.ready(), "landing rules precede bootstrap");
        configure_landing_deployment(&mut self.restart_config, &rules);
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("valid deployment landing rules");
        self
    }

    #[must_use]
    pub fn chat(&self, project: u32, words: &[u8]) -> jig_domain_people::PartyIntent {
        walking::configured_chat(&self.creating, &self.store.rows, self.env.limits.tasks.tree_tasks, project, words)
    }

    /// Fill stock template 7 with the scripted person's chosen charter and period budget.
    #[must_use]
    pub fn standing(&self, project: u32, charter: u32, budget: u64, words: &[u8]) -> jig_domain_people::PartyIntent {
        let template =
            self.restart_config.core.defaults.templates.iter().find(|row| row.number == 7).expect("standing template");
        let intent = self.chat(project, words);
        let project = intent.project();
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
            intent.ops.into_boxed().into_iter().next()
        else {
            panic!("creation fixture")
        };
        let tasks::Contract::Report { words } = template.contract else { panic!("standing report") };
        batch[0].executor = people::TaskExecutor::Agent { charter };
        batch[0].contract = people::Contract::Report { words };
        batch[0].flags = people::Flags {
            ended_by: people::EndedBy::Standing,
            conversation: template.flags.conversation,
            listed: template.flags.listed,
            retention: people::Retention::Kept,
        };
        batch[0].label = template.label;
        batch[0].tracked = template.tracked;
        batch[0].budget = people::Budget::Named;
        batch[0].authority.spend = budget;
        // Immediate news isolates routing from the standing charter's batching policy.
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        )
    }

    /// Restrict a scripted charter before the world starts.
    #[must_use]
    pub fn with_read_only_charter(mut self, number: u32) -> Self {
        assert_eq!(self.env.now, Time::ZERO, "set fixture charter before startup");
        let charter = self
            .restart_config
            .core
            .defaults
            .charters
            .iter_mut()
            .find(|row| row.number == number)
            .expect("scripted charter");
        charter.policy.tools = tasks::Tools(jig_domain_core::ToolFamilies::JIG.read.0);
        charter.policy.inspect = false;
        charter.policy.modify = false;
        charter.policy.shell = false;
        charter.policy.agents = false;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("read-only charter configuration");
        self
    }

    /// Keep forge owner continuations in the tick, rather than letting an
    /// immediate activation pass run them between scripted inputs.
    pub fn pace_forge_resume_on_tick(&mut self) {
        self.forge_resume_on_tick = true;
    }

    pub fn send(&mut self, event: engine::Event) {
        let event = self.protocol.arrival(event, &self.root, &self.env.limits);
        if let engine::Event::Worker(engine::WorkerInput::Link { channel, link: engine::Link::Hello { worker, hello } }) =
            &event
            && self.oracle_peer.as_ref().is_none_or(|peer| peer.channel != *channel)
        {
            // A channel's repeated hello is dropped by the fleet; it does
            // not replace the declaration its worker opened with.
            self.oracle_peer =
                Some(OraclePeer { channel: *channel, worker: *worker, hello: reconnect_hello(hello, Box::new([])) });
        }
        if let engine::Event::Worker(engine::WorkerInput::Link { channel, link: engine::Link::Lost }) = &event
            && self.oracle_peer.as_ref().is_some_and(|peer| peer.channel == *channel)
        {
            self.oracle_peer = None;
        }
        if crate::waits_for_start(&self.root, &event) {
            self.events.push_back(event);
            return;
        }
        self.immediate.push_back(event);
        self.flush();
        // Inputs and an immediately due activation use the same supplied clocks,
        // but the activation takes its own decision after input hand-offs.
        for _ in 0..self.env.limits.tasks.tasks {
            if (self.forge_resume_on_tick && self.root.forge_work_ready())
                || self.events.iter().any(|event| matches!(event, engine::Event::Released(_)))
                || test_access::core(self.root.test_engine()).due(self.env.now, self.env.wall)
                    != Some(jig_domain_core::Timer::Activate)
            {
                break;
            }
            let before = self.root.backlog();
            self.immediate.push_back(engine::Event::Resume);
            self.flush();
            if self.root.backlog() == before {
                break;
            }
        }
    }

    fn offer_forge_call(&mut self, event: fake::Event, delay: Option<Duration>) {
        if delay.is_none() && self.restart_calls.is_none() {
            fake::step(&mut self.fake, &self.fake_env, event, &mut self.fake_out);
            return;
        }
        let mut limits = self.fake_env.limits.clone();
        if let Some(delay) = delay {
            limits.latency_min = delay;
            limits.latency_max = delay;
        }
        if let Some(calls) = &mut self.restart_calls {
            calls.push((event, limits));
        } else {
            fake::step(&mut self.fake, &self.fake_env.with(limits), event, &mut self.fake_out);
        }
    }

    /// Step every input waiting at once: the one sent, then what the
    /// protocol layer answered at once, as the root's door gives them.
    pub fn flush(&mut self) {
        while let Some(event) = self.immediate.pop_front() {
            let restart = matches!(&event, engine::Event::Restart { .. });
            if let Err(event) = engine::try_step(&mut self.root, &self.env, event) {
                self.events.push_back(event);
            } else if restart {
                for configured in &self.restart_config.forges {
                    if let Some(event) = crate::fixtures::connection(&self.restart_config, configured.number) {
                        self.events.push_back(event);
                    }
                }
            }
            engine::release(&mut self.root, &self.env, &mut self.out);
            self.collect();
            self.root.reclaim();
        }
    }

    /// Lose the process while retaining only the store, external forge and
    /// worker's hosted attempt. Outstanding API terminals belong to the old
    /// process; startup has to rediscover the outbox by its durable key.
    pub fn restart(&mut self, with_read: bool, with_change: bool) {
        self.restart_with_charter(with_read, with_change, None);
    }

    /// Restart with a different deployment charter while retaining the change rows.
    pub fn restart_with_charter(&mut self, with_read: bool, with_change: bool, forge_charter: Option<u32>) {
        assert!(self.store.pending.is_empty(), "the chosen cut resolves store uncertainty first");
        assert!(self.pending.is_empty(), "old API terminals are drained at this cut");
        let ([_bootstrap, (mut config, _limits)], _) = Self::configurations(
            with_read,
            with_change,
            self.gate,
            None,
            &StoryLimits {
                brief: Some(self.env.limits.brief),
                forge_charter,
                questions: Some(self.env.limits.forge.change_policy.questions),
                applications: Some(self.env.limits.forge.applications),
                stall: Some(self.env.limits.forge.change_policy.stall),
                runner_wait: Some(self.env.limits.forge.change_policy.runner_wait),
                ..StoryLimits::default()
            },
            None,
            &[],
        );
        if with_change {
            declare_forge_settings(&mut config, &self.env.limits);
        }
        self.restart_domain(config, with_change);
    }

    /// Supply the operator's hold as a construction fact, before the first input.
    #[must_use]
    pub fn with_landing_held(mut self, held: bool) -> Self {
        assert_eq!(self.env.now, Time::ZERO);
        self.restart_config.landing_held = held;
        self.root = engine::Domain::new(crate::oracle::config::copy(&self.restart_config), &self.env.limits)
            .expect("held start");
        self
    }
    /// Drive forming before observing quiescence after a story releases its start hold.
    pub fn release_landings(&mut self) {
        self.root.hold_landings(false);
        engine::fire(&mut self.root, &self.env);
        engine::release(&mut self.root, &self.env, &mut self.out);
        self.collect();
        self.flush();
    }

    pub fn restart_with_landing_held(&mut self, held: bool) {
        self.restart_config.landing_held = held;
        self.restart_same();
    }
    /// Choose whether the next restart constructs the connector under a box.
    #[must_use]
    pub fn with_restart_under_box(mut self, under_box: bool) -> Self {
        self.restart_config.under_box = under_box;
        self
    }

    /// Restart with the same tier and project configuration, retaining only durable rows.
    pub fn restart_with_batch(&mut self, batch: u16) {
        self.env.limits.forge.landing_members = u32::from(batch);
        self.env.limits.forge.resources_per_task = self.env.limits.forge.resources_per_task.max(u32::from(batch) + 1);
        self.env.limits.forge.client.resources = self.env.limits.tasks.tasks * self.env.limits.forge.resources_per_task;
        self.env.limits.authority.writes = self.env.limits.authority.writes.max(u32::from(batch));
        self.env.limits.tasks.holdings = self.env.limits.tasks.holdings.max(u32::from(batch));
        if self.landing_files.entry(1).or_default().landing.batch != batch {
            self.landing_files.get_mut(&1).expect("landing fixture").landing.batch = batch;
            self.write_fixture_landing(1);
        }
        self.restart_same();
    }
    /// Restart a staged batch after removing the operator's landing hold.
    pub fn restart_with_unheld_batch(&mut self, batch: u16) {
        self.restart_config.landing_held = false;
        self.restart_with_batch(batch);
    }

    /// Restart with a project's new landing configuration, retaining only durable rows.
    pub fn restart_with_project_landing(&mut self, project: u32, landing: temper_landing_fixtures::ProjectLanding) {
        self.landing_files.entry(project).or_default().set_landing(landing);
        self.write_fixture_landing(project);
        self.restart_same();
    }

    /// Legacy rows have no registered wait; they take their restored home's wait.
    pub fn restart_with_change_wait(&mut self, wait: temper_engine_domain_forge_change::Wait, legacy: &[u64]) {
        let rows: Vec<_> = legacy
            .iter()
            .map(|task| {
                let mut row = self.store.change(*task).expect("the legacy change");
                row.landing_wait = None;
                engine::Record::Forge { row: Box::new(forge_top::Stored::Change(Box::new(row))) }
            })
            .collect();
        self.store.seed(rows.into_boxed_slice(), Box::default());
        self.landing_files.entry(1).or_default().landing.wait = wait;
        self.write_fixture_landing(1);
        self.restart_same();
    }

    pub fn restart_with_landing_file(&mut self, project: u32, body: &[u8]) {
        self.drain_cut();
        self.stage_fixture_landing(project, body.into());
        self.restart_same();
    }

    /// Install a home file with explicitly written rules before adoption.
    pub fn configure_home_landing_file(&mut self, project: u32, body: &[u8]) {
        assert_eq!(self.env.now, Time::ZERO);
        assert!(self.root.forge().home(project).is_none(), "the home file precedes adoption");
        self.stage_fixture_landing(project, body.into());
    }

    fn write_fixture_landing(&mut self, project: u32) {
        let body = self.landing_files.get(&project).expect("project files").landing_file();
        self.stage_fixture_landing(project, body);
    }

    /// Advance the fake base and seed its file read when a story cuts directly to a restart.
    fn stage_fixture_landing(&mut self, project: u32, body: Box<[u8]>) {
        let path = temper_protocol_temper_dir::LANDING_TOML;
        let mut tree = vec![raw::File { path: path.into(), content: body }];
        if let Some(files) = self.landing_files.get(&project)
            && let Some(checks) = files.checks.iter().find(|checks| checks.repository == forge_world::REPO)
        {
            fixture_checks(&mut tree, checks);
        }
        self.fake_env.limits.limits.files += u32::try_from(tree.len()).expect("fixture files");
        let home = self.root.forge().home(project).cloned();
        let repo = home.as_ref().map_or_else(|| Box::from(b"org/repo".as_slice()), forge_top::routing::repository_name);
        let branch = home.as_ref().map_or_else(|| Box::from(b"main".as_slice()), |home| home.landing.clone());
        for file in &tree {
            self.fake_env.limits.limits.content_bytes = self
                .fake_env
                .limits
                .limits
                .content_bytes
                .max(u32::try_from(file.content.len()).expect("fixture bytes"));
            let tip = self.fake.branch(&repo, &branch).expect("fixture base");
            if self.fake.object(tip).expect("fixture tree").tree.get(file.path.as_ref()) != Some(&file.content) {
                fake::advance(&mut self.fake, &self.fake_env, &repo, &branch, &file.path, &file.content, 1)
                    .expect("advance fixture base");
            }
        }
        if let Some(home) = home {
            let tip = translate::commit(self.fake.branch(&repo, &branch).expect("fixture base"));
            let revision = self.root.project_temper_revision(project);
            let number = revision.map_or(1, |row| row.number + 1);
            let mut files = revision.map_or_else(Vec::new, |row| row.files.to_vec());
            files.retain(|file| file.path.as_ref() != path);
            files.push(forge_top::DotTemperFile { path: path.into(), bytes: tree[0].content.clone() });
            let mut rows = vec![engine::Record::Forge {
                row: Box::new(forge_top::Stored::DotTemperRevision(forge_top::DotTemperRevision {
                    home: home.provider,
                    project,
                    number,
                    commit: Some(tip),
                    method: revision.is_some_and(|row| row.method),
                    delivery_hook: revision.is_some_and(|row| row.delivery_hook),
                    files: files.into_boxed_slice(),
                    roles: Box::default(),
                    observed: self.env.wall.as_secs(),
                    refused: None,
                })),
            }];
            if let Some(ci) = tree.iter().find(|file| file.path.as_ref() == temper_protocol_temper_dir::CI_TOML) {
                rows.push(engine::Record::Forge {
                    row: Box::new(forge_top::Stored::RepositoryRevision(forge_top::RepositoryRevision {
                        repository: home.provider,
                        project,
                        number,
                        commit: Some(tip),
                        files: Box::new([forge_top::DotTemperFile {
                            path: ci.path.clone(),
                            bytes: ci.content.clone(),
                        }]),
                        observed: self.env.wall.as_secs(),
                        refused: None,
                    })),
                });
            }
            self.store.seed(rows.into_boxed_slice(), Box::default());
        }
    }

    /// The fixture's deployed configuration, for a story that moves its store to a different driver.
    #[must_use]
    pub fn restart_configuration(&self) -> engine::Config {
        crate::oracle::config::copy(&self.restart_config)
    }

    pub fn restart_same(&mut self) {
        self.restart_domain(crate::oracle::config::copy(&self.restart_config), true);
    }

    /// Set the host's charter allowance for the next start, without changing jig's limits.
    pub fn next_host_charter_allowance(&mut self, allowance: u64) {
        self.restart_config.host_part.allowance = allowance;
    }

    /// Reopen the same directory under another build, then restart the engine over that open.
    pub fn restart_with_owner_sets(&mut self, sets: jig_protocol_store::OwnerSets) {
        assert!(self.pending.is_empty(), "API answers precede a restart");
        self.store.restart_with_owner_sets(sets);
        self.restart_same();
    }

    /// Restart a release over the same store and peers, changing only its rules,
    /// policy 1 and brought list. The existing project's policy stays in the store.
    pub fn restart_with_delegation_defaults(&mut self, defaults: &jig_domain_core::settings::Defaults) {
        let mut config = crate::oracle::config::copy(&self.restart_config);
        config.core.defaults.rules = defaults.rules.clone();
        config.core.defaults.brought.clone_from(&defaults.brought);
        let policy = defaults.policies.get(&1).expect("stock policy 1");
        config.core.defaults.policies.insert(1, policy.clone()).expect("stock policy 1 fits");
        self.restart_domain(config, true);
    }

    /// Restart a release over the same store and peers with new charter defaults.
    pub fn restart_with_charter_defaults(&mut self, charters: Box<[jig_domain_core::Charter]>) {
        let mut config = crate::oracle::config::copy(&self.restart_config);
        config.core.defaults.charters = charters;
        self.restart_domain(config, true);
    }

    /// Restart at a committed landing cut with every job declaration but Prepare kept.
    pub fn crash_restart_without_prepare(&mut self, seed: u64) {
        let mut jobs = core::mem::take(&mut self.restart_config.core.jobs).into_vec();
        let count = jobs.len();
        jobs.retain(|bound| bound.kind != jig_domain_link::JobKind(1));
        assert_eq!(jobs.len() + 1, count, "the former root declared Prepare");
        self.restart_config.core.jobs = jobs.into_boxed_slice();
        self.crash_restart(seed);
    }

    /// Crash at a tick boundary, not a drained cut (draft/reconciling-start.md, 7).
    /// The independent forge keeps running; only this process's reply rights and
    /// uncommitted store work are lost. Hosted worker attempts survive as on `restart_same`.
    pub fn crash_restart(&mut self, seed: u64) {
        self.store.crash(seed);
        self.pending.clear();
        self.pending_repositories.clear();
        self.wire_calls.clear();
        self.run_repositories.clear();
        self.fake_out = Queue::uncapped();
        self.immediate.clear();
        for held in [&mut self.held_reads, &mut self.held_comparisons, &mut self.held_merge_calls].into_iter().flatten()
        {
            held.clear();
        }
        self.restart_same();
    }

    fn restart_domain(&mut self, mut config: engine::Config, with_change: bool) {
        for worker in &mut config.core.defaults.workers {
            worker.places = self.env.limits.fleet.slots;
        }
        assert!(self.store.pending.is_empty(), "store answers precede a restart");
        assert!(self.pending.is_empty(), "API answers precede a restart");
        self.idle_revision = None;
        self.checked_quiet = None;
        self.setup.restarted();
        self.root =
            engine::Domain::new(crate::oracle::config::copy(&config), &self.env.limits).expect("restart config");
        self.restart_config = config;
        self.ends.restarted(self.env.now);
        self.out = Queue::uncapped();
        self.events.clear();
        self.store.discard_engine_loads();
        self.held_write_answers.clear();
        self.held_ancestry_answers.clear();
        self.hold_ancestry_answers = false;
        self.lagging_pull_head = None;
        self.hold_write_answers = None;
        self.drained = None;
        self.unsettled.clear();
        self.answers.clear();
        self.call_errors.clear();
        self.call_notices.clear();
        self.adopted.clear();
        self.period = None;
        self.events.push_back(engine::Event::Restart { pending: self.store.pending_generation });
        if self.oracle_peer.is_some() || !self.assigned.is_empty() || !self.jobs.is_empty() {
            let hosting = self
                .assigned
                .iter()
                .map(|run| (run.task, run.attempt))
                .chain(self.jobs.iter().map(|job| (job.run.raw(), job.attempt.raw())))
                .filter(|&(task, attempt)| {
                    !self.worker_answers.contains_key(&(task, attempt)) && self.hosted_attempt(task, attempt)
                })
                .map(|(task, attempt)| protocol::hosting(task, attempt, jig_domain_link::Phase::Active))
                .chain(
                    self.worker_answers
                        .keys()
                        .map(|&(task, attempt)| protocol::hosting(task, attempt, jig_domain_link::Phase::Answered)),
                )
                .collect();
            let hello = if let Some(peer) = &self.oracle_peer {
                peer.reconnect(hosting)
            } else {
                let mut bounds = protocol::bounds();
                bounds.message_bytes = self.env.limits.tasks.message_bytes.max(self.env.limits.tasks.result_bytes);
                let mut jobs = vec![protocol::prepare_bound(), protocol::merge_bound()];
                let mut slots = if with_change { 2 } else { 1 };
                if configures_trial_jobs(&self.restart_config) {
                    jobs.push(temper_engine_service_vocabulary::limits::trial_bound());
                    slots = self.env.limits.fleet.slots;
                }
                if self.restart_config.core.jobs.iter().any(|bound| bound.kind.0 == forge_top::WARM_KIND) {
                    jobs.push(temper_engine_service_vocabulary::limits::warm_bound());
                }
                protocol::hello_with_jobs(Token::new(7), 0, slots, bounds, hosting, jobs.into_boxed_slice())
            };
            self.events.push_back(hello);
            self.replay_worker_answers();
        }
    }

    pub(crate) fn retain_worker_answer(&mut self, channel: Token, task: u64, attempt: u64, end: tasks::End) {
        assert!(self.worker_answers.insert((task, attempt), (channel, end.clone())).is_none(), "one worker terminal");
        let event = self.protocol.answer(channel, task, attempt, 0, end, engine::Parts::none());
        self.send(event);
    }

    fn replay_worker_answers(&mut self) {
        for (&(task, attempt), (channel, end)) in &self.worker_answers {
            let event = self.protocol.answer(*channel, task, attempt, 0, end.clone(), engine::Parts::none());
            self.events.push_back(event);
        }
    }

    fn hosted_attempt(&self, task: u64, attempt: u64) -> bool {
        matches!(
            self.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)))),
            Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                if row.phase == tasks::Phase::Active(tasks::Active::Running { attempt })
        )
    }

    /// Refuse full comparisons at the protocol body bound; ancestry reads still reach the fake.
    pub fn reject_comparisons(&mut self) {
        self.comparisons_too_large = true;
    }

    pub fn refuse_tree_reads(&mut self, refused: bool) {
        self.fail_tree_reads = refused;
    }

    /// Refuse the initial `.temper/` listing without refusing other tree reads.
    pub fn refuse_temper_reads(&mut self, refused: bool) {
        self.fail_temper_reads = refused;
    }

    pub fn external(&mut self, user: u64, op: raw::Op) -> raw::Answer {
        self.external_at(b"org/repo", user, op)
    }

    pub fn external_at(&mut self, repository: &[u8], user: u64, op: raw::Op) -> raw::Answer {
        let mut config = self.fake_env.limits.clone();
        config.latency_min = Duration::ZERO;
        config.latency_max = Duration::ZERO;
        let env = self.env.with(config);
        // A probe may reap already due replies for the engine too. Their
        // rights remain with the regular fake-output pass.
        let tag = Token::new(u64::MAX);
        let mut out = Queue::uncapped();
        fake::step(
            &mut self.fake,
            &env,
            fake::Event::Call { reply_to: ReplyTo::new(tag), user, repository: Box::from(repository), op },
            &mut out,
        );
        for _ in 0..8 {
            if self.fake.is_due(env.now) {
                fake::fire(&mut self.fake, &env, &mut out);
            }
            let mut reply = None;
            while let Some(output) = out.pop() {
                match output {
                    fake::Request::Reply { to, result } if to == ReplyTo::new(tag) => {
                        assert!(reply.replace(result).is_none(), "one external answer");
                    }
                    output => self.fake_out.push(output),
                }
            }
            if let Some(reply) = reply {
                return reply.expect("external fake call");
            }
        }
        panic!("external fake call did not return")
    }

    #[expect(clippy::too_many_lines, reason = "one exhaustive root output table")]
    pub fn collect(&mut self) {
        self.store.finish_bootstrap();
        for _ in 0..self.out.len() {
            let request = self.out.pop().expect("counted root output");
            let Some(request) = self.stored_read(request) else { continue };
            let request = match self.protocol.play(request) {
                // The protocol layer answers at once (testing-strategy.md, 4).
                Ok(events) => {
                    self.immediate.extend(events);
                    continue;
                }
                Err(request) => *request,
            };
            match request {
                engine::Request::ToChild(released) => {
                    if matches!(
                        temper_engine_domain_boundary::released_delivery(&released),
                        engine::Delivery::MilestoneNext { place: 0, .. }
                    ) && let Some(held) = &mut self.held_milestone_starts
                    {
                        held.push(engine::Event::Released(released));
                    } else {
                        self.events.push_back(engine::Event::Released(released));
                    }
                }
                engine::Request::Store(engine::StoreRequest::Catalogue { names }) => self.store.catalogue(names),
                engine::Request::Store(engine::StoreRequest::Switch) => {
                    let answer = self.store.switch();
                    self.events.push_back(engine::Event::Store(answer));
                }
                engine::Request::Store(engine::StoreRequest::Commit { number, writes }) => {
                    self.store.pending.push_back((number, writes));
                }
                engine::Request::Store(engine::StoreRequest::Load { owner, range, after, most, .. }) => {
                    let (rows, next) = self.store.page(&range, after.as_ref(), most);
                    self.events.extend(self.store.take_missing(owner).into_iter().map(engine::Event::Store));
                    let loaded = engine::Event::Store(engine::StoreInput::Loaded { owner, rows, next });
                    if matches!(range, engine::Range::Core(engine::CoreRange::ApplicationNotes(_)))
                        && let Some(held) = &mut self.held_application_notes
                    {
                        held.push(loaded);
                    } else if matches!(range, engine::Range::HandedPiece { .. })
                        && let Some(held) = &mut self.held_file_reads
                    {
                        held.push(loaded);
                    } else {
                        self.events.push_back(loaded);
                    }
                }
                engine::Request::Forge { call, repository, op } => {
                    if let skein_forge::api::Op::Write(write @ skein_forge::api::Write::Close { number }) = &op
                        && self.lose_issue_close == Some(*number)
                    {
                        self.lose_issue_close = None;
                        self.lost_issue_close = Some(write.clone());
                        continue;
                    }
                    if self.unavailable {
                        self.unavailable_calls.push(op);
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(skein_forge::api::Error::Unavailable),
                            },
                        ))));
                        continue;
                    }
                    if self.fail_issue_finds
                        && matches!(
                            op,
                            skein_forge::api::Op::Read(skein_forge::api::Read::Items {
                                kind: Some(skein_forge::api::Kind::Issue),
                                ..
                            })
                        )
                    {
                        self.failed_issue_finds += 1;
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(skein_forge::api::Error::Unavailable),
                            },
                        ))));
                        continue;
                    }
                    if self.busy_reads && matches!(op, skein_forge::api::Op::Read(_)) {
                        self.held_reads.get_or_insert_with(Vec::new).push(engine::Request::Forge {
                            call,
                            repository,
                            op,
                        });
                        continue;
                    }
                    if matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Compare { .. })) {
                        if let Some(reads) = &mut self.held_comparisons {
                            reads.push(engine::Request::Forge { call, repository, op });
                            continue;
                        }
                        if self.fail_comparisons {
                            self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                                skein_forge_client::Event::Answered {
                                    free: 0,
                                    rate: None,
                                    call,
                                    cost: 1,
                                    result: Err(skein_forge::api::Error::Forbidden),
                                },
                            ))));
                            continue;
                        }
                    }
                    if let Some(reads) = &mut self.held_reads
                        && matches!(op, skein_forge::api::Op::Read(_))
                        && match self.hold_read_for {
                            Some(task) => reads.is_empty() && self.root.forge().inspection_client().holders().iter().any(|holder| {
                                holder.repository == repository
                                    && matches!((&holder.call, &op),
                                        (skein_forge_client::Holding::Read(held), skein_forge::api::Op::Read(read)) if held == read)
                                    && matches!(holder.owner, skein_forge_client::CallOwner::Read(owner)
                                        if self.root.forge().inspection_read_task(owner) == Some(task)
                                            || self.root.forge().inspection_shared_read(owner, task))
                            }),
                            None => self.hold_reads_at_any_step || self.store.rows.values().any(|row| matches!(row,
                                Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(row)
                                    if matches!(row.change.state, temper_engine_domain_forge_change::State::Queued { .. } | temper_engine_domain_forge_change::State::First { .. })))),
                        }
                    {
                        reads.push(engine::Request::Forge { call, repository, op });
                        continue;
                    }
                    if let Some(calls) = &mut self.held_merge_calls
                        && matches!(op, skein_forge::api::Op::Write(skein_forge::api::Write::Merge { .. }))
                    {
                        calls.push(engine::Request::Forge { call, repository, op });
                        continue;
                    }
                    if matches!(op, skein_forge::api::Op::Write(skein_forge::api::Write::Merge { .. })) {
                        self.merges += 1;
                    }
                    if let skein_forge::api::Op::Write(write) = &op {
                        self.writes.push(write.clone());
                        self.repository_writes.push((repository, write.clone()));
                    }
                    if let (Some(reads), skein_forge::api::Op::Read(read)) = (&mut self.forge_reads, &op) {
                        reads.push((call, read.clone()));
                    }
                    self.forge_calls += 1;
                    if let skein_forge::api::Op::Read(read) = &op
                        && let Some((_, result)) = self.scripted_forge_reads.iter().find(|(asked, _)| asked == read)
                    {
                        if let Some(attempts) = &mut self.scripted_forge_attempts {
                            attempts.push((self.env.now, read.clone()));
                        }
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: result.clone(),
                            },
                        ))));
                        continue;
                    }
                    let issue_write = match &op {
                        skein_forge::api::Op::Write(skein_forge::api::Write::CreateIssue { .. }) => true,
                        skein_forge::api::Op::Write(
                            skein_forge::api::Write::Edit { number, .. }
                            | skein_forge::api::Write::Post { number, .. }
                            | skein_forge::api::Write::Close { number },
                        ) => self.store.rows.values().any(|row| {
                            matches!(row,
                                Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::Issue(issue)
                                    if issue.number == Some(*number)))
                        }),
                        _ => false,
                    };
                    if issue_write {
                        self.issue_write_times.push(self.env.wall);
                    }
                    let fail_open = self.fail_open_writes
                        && self.fail_open_in.is_none_or(|only| only == repository)
                        && matches!(op, skein_forge::api::Op::Write(skein_forge::api::Write::OpenPull { .. }));
                    if (self.fail_issue_writes && issue_write) || fail_open {
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(if fail_open {
                                    skein_forge::api::Error::Forbidden
                                } else {
                                    skein_forge::api::Error::Refused
                                }),
                            },
                        ))));
                        continue;
                    }

                    let lose_merge = self.lose_merges > 0
                        && matches!(
                            op,
                            skein_forge::api::Op::Write(skein_forge::api::Write::Merge {
                                how: skein_forge::api::MergeHow::FastForwardOnly,
                                ..
                            })
                        );
                    let lose_issue = matches!(&op, skein_forge::api::Op::Write(skein_forge::api::Write::CreateIssue { title, .. })
                        if self.lose_issue_write.as_deref() == Some(title.as_ref()));
                    if lose_merge
                        || lose_issue
                        || (self.lose_writes > 0 && matches!(op, skein_forge::api::Op::Write(_)))
                    {
                        if lose_merge {
                            self.lose_merges -= 1;
                        } else if lose_issue {
                            self.lose_issue_write = None;
                        } else {
                            self.lose_writes -= 1;
                        }
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(skein_forge::api::Error::Timeout),
                            },
                        ))));
                        continue;
                    }
                    // Nonparticipating keep-up reads Item after u64::MAX. The change
                    // finishes its fresh Checks before its repair enters Preparing.
                    let brief_failure = if self.interrupt_repair_briefs {
                        Some((true, false, skein_forge::api::Error::NotConnected))
                    } else {
                        self.fail_brief_reads
                    };
                    let preparing_repair =
                        (brief_failure.is_some() || self.slow_brief_reads || self.repair_checks_delay.is_some())
                            && self.store.rows.values().any(|row| {
                                matches!(row,
                            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                                if row.spec.words.starts_with(b"Repair ")
                                    && row.phase == tasks::Phase::Active(tasks::Active::Preparing))
                            });
                    if let Some((pull, checks, error)) = brief_failure
                        && preparing_repair
                        && ((pull
                            && matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Item { after: 0, .. })))
                            || (checks
                                && matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Checks { .. }))))
                    {
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 0,
                                result: Err(error),
                            },
                        ))));
                        if self.interrupt_repair_briefs {
                            // NotConnected records an outage until Connected, not until a call answers.
                            self.events.push_back(
                                crate::fixtures::connection(&self.restart_config, repository.forge)
                                    .expect("the interrupted brief's forge is configured"),
                            );
                        }
                        continue;
                    }
                    if self.files_too_large
                        && matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::PullFiles { .. }))
                    {
                        let limit = self.env.limits.forge.client.answer_bytes;
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::at_least(
                                    skein_forge::api::Bound::AnswerBytes,
                                    u64::from(limit),
                                    u64::from(limit).saturating_add(1),
                                ))),
                            },
                        ))));
                        continue;
                    }
                    if self.comparisons_too_large
                        && matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Compare { .. }))
                    {
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed())),
                            },
                        ))));
                        continue;
                    }
                    let temper_read = matches!(&op, skein_forge::api::Op::Read(skein_forge::api::Read::File { path, .. })
                        if path.as_ref() == b".temper");
                    if (self.fail_temper_reads && temper_read)
                        || (self.fail_tree_reads
                            && matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Tree { .. })))
                    {
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 1,
                                result: Err(skein_forge::api::Error::Forbidden),
                            },
                        ))));
                        continue;
                    }
                    if self.fail_job_reads
                        && matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Job { .. }))
                    {
                        self.events.push_back(engine::Event::Forge(Box::new(
                            temper_engine_domain_forge::Event::Client(skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 0,
                                result: Err(skein_forge::api::Error::Refused),
                            }),
                        )));
                        continue;
                    }
                    let located = translate::locate_name(&op);
                    let name: &[u8] = if let Some(name) = &located {
                        name
                    } else if let Some(name) = self.located_names.get(&repository.repository) {
                        name
                    } else if repository == forge_world::REPO {
                        b"org/repo"
                    } else if repository == (skein_forge::api::Repository { forge: 1, repository: 4 }) {
                        b"org/lib"
                    } else if repository == (skein_forge::api::Repository { forge: 1, repository: 3 }) {
                        b"org/extra"
                    } else {
                        panic!("unknown test repository {repository:?}");
                    };
                    // A GitHub forge's calls are gated by its installations: the fake is called as the App's bot.
                    let gated = crate::forge_setup::gate(self, repository.forge, name);
                    if let Some(Err(error)) = gated {
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Client(
                            skein_forge_client::Event::Answered {
                                free: 0,
                                rate: None,
                                call,
                                cost: 0,
                                result: Err(error),
                            },
                        ))));
                        continue;
                    }
                    let user = gated.and_then(Result::ok).unwrap_or(1);
                    let review_delay =
                        if matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::PullFiles { .. })) {
                            self.review_files_delay
                        } else {
                            None
                        };
                    let slow = (self.slow_brief_reads
                        && preparing_repair
                        && matches!(
                            op,
                            skein_forge::api::Op::Read(
                                skein_forge::api::Read::Checks { .. } | skein_forge::api::Read::Item { after: 0, .. }
                            )
                        ))
                        || matches!((&op, &self.slow_branch),
                            (skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch }), Some(slow))
                                if branch == slow);
                    let raw = translate::op(&op, &self.env.limits.forge.client);
                    if matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Run { .. })) {
                        self.run_repositories.insert(call, name.into());
                    }
                    let comparison_delay =
                        if matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Compare { .. })) {
                            self.comparison_delay
                        } else {
                            None
                        };
                    let ci_delay = match &op {
                        skein_forge::api::Op::Read(skein_forge::api::Read::Job { .. }) => self.job_read_delay,
                        skein_forge::api::Op::Read(skein_forge::api::Read::Checks { .. }) if preparing_repair => {
                            self.repair_checks_delay
                        }
                        _ => None,
                    };
                    self.pending.insert(call, op);
                    self.pending_repositories.insert(call, Box::from(name));
                    let wire = Token::new(u64::from(self.forge_calls));
                    assert!(self.wire_calls.insert(wire, call).is_none(), "unique physical reply right");
                    let event =
                        fake::Event::Call { reply_to: ReplyTo::new(wire), user, repository: Box::from(name), op: raw };
                    let delay =
                        review_delay.or(comparison_delay).or(ci_delay).or(slow.then_some(self.slow_branch_latency));
                    self.offer_forge_call(event, delay);
                }
                engine::Request::Worker(engine::WorkerRequest::Deliver(delivery))
                | engine::Request::Party(engine::PartyRequest::Deliver(delivery)) => match delivery {
                    Delivery::WebReply { reply, .. } if !matches!(reply, people::Reply::SignedIn { .. }) => {
                        self.web_replies.push(reply);
                    }
                    Delivery::WebReply { reply: people::Reply::SignedIn { sign_in, .. }, .. } => {
                        self.signed_in = Some(sign_in);
                    }
                    Delivery::Assigned { assignment, .. } => {
                        if let Some(held) = &mut self.held_assignments {
                            held.push(*assignment);
                        } else {
                            self.assigned.push(*assignment);
                        }
                    }
                    Delivery::AssignedJob { job, workspace, channel } => {
                        self.job_channels.insert(job.run.raw(), channel);
                        if let Some(workspace) = workspace {
                            self.job_workspaces.insert(job.run.raw(), workspace);
                        }
                        self.jobs.push(job);
                    }
                    Delivery::Read { reply, answer } => self.reads.push((reply, answer)),
                    Delivery::Document { watcher, document } => self.documents.push((watcher, *document)),
                    Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::HandedFile(result) } => {
                        self.handed_file_reads.push((reply, result));
                    }
                    Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::View(view) } => {
                        self.view_reads.push((reply, view));
                    }
                    Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::Chats(chats) } => {
                        self.chats_reads.push((reply, chats));
                    }
                    Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::Copy(copy) } => {
                        self.copy_reads.push((reply, copy));
                    }
                    Delivery::ForgeRead {
                        reply,
                        answer:
                            answer @ (engine::ForgeReadAnswer::TaskDetails(_)
                            | engine::ForgeReadAnswer::DocumentsShow(_)
                            | engine::ForgeReadAnswer::DocumentsVersions(_)
                            | engine::ForgeReadAnswer::CopyChanges(_)),
                    } => self.documents_reads.push((reply, answer)),
                    Delivery::ForgeRead { answer: engine::ForgeReadAnswer::Finding(finding), .. } => {
                        self.finding_reads.push(finding);
                    }
                    Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::Need(part) } => {
                        self.need_reads.push((reply, part));
                    }
                    Delivery::ForgeRead { answer: engine::ForgeReadAnswer::Milestone(totals), .. } => {
                        self.milestone_reads.push(totals);
                    }
                    Delivery::ForgeRead { answer: engine::ForgeReadAnswer::Ways(ways), .. } => {
                        self.ways_reads.push(*ways);
                    }
                    Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::WaysBatch(answer) } => {
                        self.ways_batches.push((reply, answer));
                    }
                    Delivery::Host(delivery) if let engine::HostDelivery::FileAskRefused { asking } = *delivery => {
                        let host::LinkDown::Asked { number, answer, .. } =
                            temper_engine_service_vocabulary::translate::refused_file_ask(
                                asking,
                                &worker_wire::CEILINGS,
                            )
                        else {
                            unreachable!("an addressed file refusal")
                        };
                        assert!(self.push_answers.insert(number, answer).is_none(), "one answer per ask");
                    }
                    Delivery::Link { down: host::LinkDown::Asked { number, answer, .. }, .. } => {
                        assert!(self.push_answers.insert(number, answer).is_none(), "one answer per ask");
                    }
                    Delivery::Link { down: host::LinkDown::Message { run, attempt, name, .. }, .. } => {
                        self.delivered_messages.entry((run.raw(), attempt.raw())).or_default().push(name.raw());
                    }
                    Delivery::Panel { watcher, panel } => self.panels.push((watcher, *panel)),
                    Delivery::Approvals { watcher, document } => {
                        self.approvals.push((watcher, *document));
                        self.events.push_back(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
                    }
                    Delivery::ForgeDocument { watcher, document } => self.oracle_documents.push((watcher, *document)),
                    Delivery::Ways { watcher, document } => {
                        self.ways_documents.push((watcher, *document));
                        self.events.push_back(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
                    }
                    Delivery::WatchEnded { watcher, why } => {
                        if let Some(ends) = &mut self.watch_ends {
                            ends.push((watcher, why));
                        }
                    }
                    Delivery::Forges { watcher, forges, .. } => self.forges_documents.push((watcher, forges)),
                    Delivery::Bases { watcher, rows } => {
                        self.bases_documents.push((watcher, rows));
                        self.events.push_back(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
                    }
                    Delivery::Link {
                        down: host::LinkDown::Relayed { call, answer: host::Relayed::Answer { error: true, text }, .. },
                        ..
                    } => self.call_errors.push(CallError { call, text }),
                    // The run has its answer once the hub relays it down; the
                    // world renders an answer as its first call's name, and a
                    // replayed call carries that same text. Names are binary;
                    // only a newline after the whole name introduces notices.
                    Delivery::Link {
                        down: host::LinkDown::Relayed { answer: host::Relayed::Answer { text, .. }, .. },
                        ..
                    } => {
                        let (answer, notice) = self
                            .protocol
                            .answers
                            .iter()
                            .rev()
                            .filter_map(|(name, answer)| {
                                let suffix = text.strip_prefix(name.as_ref())?;
                                let notice = if suffix.is_empty() { None } else { Some(suffix.strip_prefix(b"\n")?) };
                                Some((name.len(), answer, notice))
                            })
                            .max_by_key(|(length, ..)| *length)
                            .map(|(_, answer, notice)| (answer, notice))
                            .expect("the world rendered every relayed answer");
                        if let Some(notice) = notice {
                            self.call_notices.push(notice.into());
                        }
                        self.answers.push(answer.clone());
                    }
                    Delivery::Link { down: host::LinkDown::Acknowledge { run, attempt }, .. } => {
                        self.worker_answers.remove(&(run.raw(), attempt.raw()));
                        if let Some(acknowledgements) = &mut self.acknowledgements {
                            acknowledgements.push((run.raw(), attempt.raw()));
                        }
                    }
                    Delivery::Link { down: host::LinkDown::Relayed { answer: host::Relayed::Busy, .. }, .. } => {
                        self.busy_calls += 1;
                    }
                    Delivery::Application { to, outcome: Some(answer) }
                        if let Some(answers) = &mut self.work_answers
                            && matches!(
                                answer,
                                engine::ApplicationAnswer::Work(_)
                                    | engine::ApplicationAnswer::File(_)
                                    | engine::ApplicationAnswer::WaysRefused { .. }
                                    | engine::ApplicationAnswer::Attend(_)
                                    | engine::ApplicationAnswer::Adopt(
                                        forge_top::ApplicationOutcome::CoreRefused(_)
                                            | forge_top::ApplicationOutcome::OfferLanding { .. }
                                            | forge_top::ApplicationOutcome::OfferStarted { .. }
                                            | forge_top::ApplicationOutcome::LandRefused { .. }
                                    )
                            ) =>
                    {
                        answers.push((to.into_token(), answer));
                    }
                    Delivery::Application {
                        to,
                        outcome:
                            Some(
                                answer @ (engine::ApplicationAnswer::Connect(_)
                                | engine::ApplicationAnswer::Install(_)
                                | engine::ApplicationAnswer::Accept(_)
                                | engine::ApplicationAnswer::SetUp(_)
                                | engine::ApplicationAnswer::Make(_)
                                | engine::ApplicationAnswer::Dismiss(_)
                                | engine::ApplicationAnswer::Reachable(_)),
                            ),
                    } => self.setup.answers.push((to.into_token(), answer)),
                    Delivery::Application { to, outcome: Some(engine::ApplicationAnswer::LinkAccount(answer)) } => {
                        self.link_answers.push((to.into_token(), answer));
                    }
                    Delivery::Application { outcome, .. } => match outcome {
                        Some(engine::ApplicationAnswer::Adopt(outcome)) => self.adopted.push(outcome),
                        Some(engine::ApplicationAnswer::Follow(outcome)) => self.follow_answers.push(outcome),
                        Some(engine::ApplicationAnswer::TriageFinding(outcome)) => self.finding_triages.push(outcome),
                        Some(
                            engine::ApplicationAnswer::Looked(_)
                            | engine::ApplicationAnswer::FileFinding(_)
                            | engine::ApplicationAnswer::Tier(Ok(()))
                            | engine::ApplicationAnswer::Try(_),
                        ) => {}
                        answer => panic!("retained application answer: {answer:?}"),
                    },
                    _ => {}
                },
                request @ (engine::Request::ForgeKept(_)
                | engine::Request::Connect { .. }
                | engine::Request::Replace { .. }
                | engine::Request::WelcomeRepository { .. }
                | engine::Request::Reachable { .. }
                | engine::Request::Install { .. }
                | engine::Request::Manifest { .. }
                | engine::Request::Accept { .. }
                | engine::Request::SetUp { .. }
                | engine::Request::MakingCopied { .. }
                | engine::Request::EraseCarried { .. }) => crate::forge_setup::request(self, request),
                engine::Request::AdoptAccess { forge, request, owner, name, expected } => {
                    crate::forge_setup::access(self, forge, request, owner, name, expected);
                }
                request @ engine::Request::LimitSettingsCommitted { .. } => self.limit_settings.push(request),
                engine::Request::Party(engine::PartyRequest::WatchRefused { watcher, why }) => {
                    if let Some(refusals) = &mut self.watch_refusals {
                        refusals.push((watcher, why));
                    }
                }
                engine::Request::Worker(engine::WorkerRequest::Settings(_))
                | engine::Request::Account(_)
                | engine::Request::ForgeGone { .. }
                | engine::Request::ChoosePlace { .. }
                | engine::Request::BoxGroup { .. }
                | engine::Request::PlaygroundActs { .. }
                | engine::Request::ResetAct { .. }
                | engine::Request::BoxRemove { .. }
                | engine::Request::Bound { .. }
                | engine::Request::Setup { .. }
                | engine::Request::Party(_)
                | engine::Request::Store(_)
                | engine::Request::Busy(_)
                | engine::Request::Start { .. }
                | engine::Request::StartRefused { .. } => {}
                engine::Request::LinkStart { forge, request, client, place, .. } => {
                    self.link_start(forge, request, &client, &place);
                }
                engine::Request::LinkFinish { forge, person, request, code } => {
                    self.link_finish(forge, request, person, &code);
                }
                engine::Request::Unsettled(write) => {
                    assert!(self.drained.is_none(), "unfinished entries precede Drained");
                    self.unsettled.push(write);
                }
                engine::Request::Restarting { wait } => {
                    assert!(self.drained.is_none(), "the restart word precedes Drained");
                    self.restarting.push((wait, self.store.header().commits));
                }
                engine::Request::LayPlayground(_) => panic!("this world does not lay playgrounds"),
                engine::Request::Drained => {
                    assert!(self.drained.is_none(), "drained once");
                    self.drained = Some(self.store.header().commits);
                }
                engine::Request::Worker(other) => panic!("forge fixture received an unexpected request {other:?}"),
                engine::Request::Stop => panic!("root startup or store failure: {:?}", self.root.start_stop()),
            }
        }
    }

    /// Release the terminals this world held; the provider operation is not repeated.
    pub fn release_merge_calls(&mut self) {
        for request in self.held_merge_calls.take().expect("merge calls paused") {
            self.out.push(request);
        }
        self.collect();
    }

    pub fn release_write_answers(&mut self) {
        self.hold_write_answers = None;
        self.events.extend(self.held_write_answers.drain(..));
    }

    /// Read the messages offered to this run before its next scripted action.
    pub fn scripted_read_inbox(&mut self, run: &engine::Assignment) {
        let proof_key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(run.task)));
        let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) =
            self.store.rows.get(&proof_key)
        else {
            panic!("scripted run proof")
        };
        let Some(read) = proof.outstanding.last().copied() else { return };
        let task_key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task)));
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
            self.store.rows.get(&task_key)
        else {
            panic!("scripted reader is live")
        };
        let turn = row.turn() + 1;
        self.send(protocol::turn(
            Token::new(7),
            run.task,
            run.attempt,
            turn,
            0,
            Some(read),
            b"Read the offered messages",
        ));
        for _ in 0..STEPS {
            self.tick();
            if let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
                self.store.rows.get(&task_key)
                && row.turn() >= turn
                && self.store.pending.is_empty()
            {
                return;
            }
        }
        panic!("scripted reader commits turn {turn}");
    }

    /// Send a scripted agent's tool call and commit its turn's call evidence.
    pub fn scripted_call(&mut self, run: &engine::Assignment, number: u64, tool: engine::Tool) -> engine::CallAnswer {
        self.scripted_call_then_turn(run, number, tool, false)
    }

    /// Resend one named call before the caller commits the turn that carries its answer.
    pub(crate) fn scripted_call_with_replay(
        &mut self,
        run: &engine::Assignment,
        number: u64,
        tool: engine::Tool,
    ) -> engine::CallAnswer {
        self.scripted_call_then_turn(run, number, tool, true)
    }

    /// A scripted run reads by `see`: the answer as the root gave it, before it is rendered, which carries no
    /// `CallAnswer`.
    pub fn scripted_see(
        &mut self,
        run: &engine::Assignment,
        number: u64,
        tool: engine::Tool,
    ) -> Box<engine::SeeAnswer> {
        self.scripted_read_inbox(run);
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task)));
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) = self.store.rows.get(&key)
        else {
            panic!("scripted caller is live")
        };
        let turn = row.turn() + 1;
        let (seen, replies, errors) =
            (self.protocol.seen.len(), self.protocol.host_replies.len(), self.call_errors.len());
        let rendering = std::mem::replace(&mut self.protocol.host_calls, true);
        let body = engine::Call { completion: turn, position: 1, tool };
        let event = self.protocol.call(Token::new(7), run.task, run.attempt, number, body);
        self.send(event);
        for _ in 0..STEPS {
            self.tick();
            assert_eq!(self.call_errors.len(), errors, "scripted read {number}: {:?}", self.call_errors);
            if self.protocol.host_replies.len() > replies && self.protocol.seen.len() > seen {
                self.protocol.host_calls = rendering;
                let answer = self.protocol.seen.remove(seen);
                self.commit_scripted_turn(run, turn);
                return answer;
            }
        }
        panic!("scripted read {number} answered");
    }

    fn scripted_call_then_turn(
        &mut self,
        run: &engine::Assignment,
        number: u64,
        tool: engine::Tool,
        replay: bool,
    ) -> engine::CallAnswer {
        self.scripted_read_inbox(run);
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task)));
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) = self.store.rows.get(&key)
        else {
            panic!("scripted caller is live")
        };
        let turn = row.turn() + 1;
        let body = engine::Call { completion: turn, position: 1, tool };
        let answer = if replay {
            let first = self.scripted_call_at(run, number, body.clone());
            assert_eq!(self.scripted_call_at(run, number, body), first, "named call {number} replays its answer");
            first
        } else {
            self.scripted_call_at(run, number, body)
        };
        self.commit_scripted_turn(run, turn);
        answer
    }

    /// Commit the turn a scripted run's call evidence belongs to.
    fn commit_scripted_turn(&mut self, run: &engine::Assignment, turn: u32) {
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task)));
        let proof_key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(run.task)));
        let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) =
            self.store.rows.get(&proof_key)
        else {
            panic!("scripted run proof")
        };
        let read = proof.turn.as_ref().and_then(|turn| turn.read);
        self.send(protocol::turn(Token::new(7), run.task, run.attempt, turn, 0, read, b"Continue the agreed work"));
        for _ in 0..STEPS {
            self.tick();
            if let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
                self.store.rows.get(&key)
                && row.turn() >= turn
                && self.store.pending.is_empty()
            {
                return;
            }
        }
        panic!("scripted turn {turn} committed");
    }

    /// Send a call at an explicit completion and leave its turn uncommitted.
    pub fn scripted_call_at(
        &mut self,
        run: &engine::Assignment,
        number: u64,
        body: engine::Call,
    ) -> engine::CallAnswer {
        let before = self.answers.len();
        let errors = self.call_errors.len();
        let event = self.protocol.call(Token::new(7), run.task, run.attempt, number, body);
        self.send(event);
        for _ in 0..STEPS {
            self.tick();
            assert_eq!(self.call_errors.len(), errors, "scripted call {number}: {:?}", self.call_errors);
            if self.answers.len() > before && self.store.pending.is_empty() {
                return self.answers[before].clone();
            }
        }
        panic!("scripted call {number} answered: {:?}", self.answers);
    }

    /// A producer asks its change through the worker's message call.
    pub fn producer_question(&mut self, producer: &engine::Assignment, number: u64, words: &[u8]) -> u64 {
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(producer.task)));
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) = self.store.rows.get(&key)
        else {
            panic!("live producer")
        };
        let tasks::Party::Task(target) = row.requester else { panic!("producer's change") };
        let engine::CallAnswer::Sent { message, deferred: false, .. } = self.scripted_call(
            producer,
            number,
            engine::Tool::Message { target, form: engine::MessageForm::Question, words: words.into() },
        ) else {
            panic!("producer's question sent")
        };
        message
    }

    /// The goal answers the change's own question through its message call.
    pub fn goal_answer(&mut self, goal: &engine::Assignment, number: u64, change: u64, question: u64, words: &[u8]) {
        let answer = self.scripted_call(
            goal,
            number,
            engine::Tool::Message {
                target: change,
                form: engine::MessageForm::Answer { question },
                words: words.into(),
            },
        );
        assert!(matches!(answer, engine::CallAnswer::Sent { .. }), "goal answers question {question}: {answer:?}");
    }

    /// Drain the current terminals before choosing a committed restart cut.
    pub fn drain_cut(&mut self) {
        for _ in 0..STEPS {
            if self.store.idle() && self.pending.is_empty() && self.events.is_empty() {
                self.check_quiet();
                return;
            }
            self.tick();
        }
        assert!(
            self.store.idle() && self.pending.is_empty() && self.events.is_empty(),
            "restart cut drains within the fixture's bound"
        );
    }

    /// Restore a delegate question with its reserved answer room at a committed cut.
    pub fn restore_delegate_question(&mut self, delegate: u64, words: &[u8]) -> u64 {
        let question = self.seed_delegate_message(delegate, words, tasks::MessageKind::Question);
        self.restart(true, true);
        question
    }

    /// Restore a delegate's plain words in its change's inbox at a committed cut.
    pub fn restore_delegate_words(&mut self, delegate: u64, words: &[u8]) -> u64 {
        let message = self.seed_delegate_message(delegate, words, tasks::MessageKind::Words);
        self.restart(true, true);
        message
    }

    /// Add a delegate's message to the committed store for the next restart.
    pub fn seed_delegate_message(&mut self, delegate: u64, words: &[u8], kind: tasks::MessageKind) -> u64 {
        self.drain_cut();
        assert!(self.store.pending.is_empty());
        let mut header = self.store.header();
        header.messages += 1;
        header.commits += 1;
        let question = header.messages;
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(delegate)));
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(mut sender)))) =
            self.store.rows.get(&key).cloned()
        else {
            panic!("live delegate")
        };
        let tasks::Party::Task(change) = sender.requester else { panic!("delegate's requester") };
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(change)));
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(mut target)))) =
            self.store.rows.get(&key).cloned()
        else {
            panic!("live change")
        };
        assert!(target.delegates.contains(&delegate));
        sender.activity += 1;
        if kind == tasks::MessageKind::Question {
            let mut credits = sender.questions.into_vec();
            credits.push(tasks::QuestionCredit {
                number: question,
                answerer: tasks::Party::Task(change),
                asked: tasks::Party::Task(change),
                line: sender.activity,
                offer: None,
                passed: None,
            });
            sender.questions = credits.into_boxed_slice();
        }
        let mut inbox = target.inbox.into_vec();
        inbox.push(tasks::Word {
            forced: false,
            number: question,
            from: tasks::Party::Task(delegate),
            kind: kind.clone(),
            words: words.into(),
            at: self.env.wall,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        });
        target.inbox = inbox.into_boxed_slice();
        target.last_message = question;
        target.phase = tasks::Phase::Active(tasks::Active::Due);
        let writes = Box::new([
            engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(
                tasks::ActivityLine {
                    task: delegate,
                    position: sender.activity,
                    at: self.env.wall,
                    line: tasks::Line::Words {
                        message: question,
                        by: tasks::Party::Task(delegate),
                        kind,
                        words: words.into(),
                    },
                },
            )))),
            engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(sender)))),
            engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(target)))),
            engine::Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
                header,
            )))),
        ]);
        self.store.pending.push_back((header.commits, writes));
        self.store.apply();
        question
    }

    fn quiet(&self) -> bool {
        self.events.is_empty()
            && self.immediate.is_empty()
            && self.out.is_empty()
            && self.fake_out.is_empty()
            && self.store.idle()
            && !self.fake.is_due(self.env.now)
            && self.root.quiescent()
            && self.root.next_deadline(&self.env).is_none_or(|due| due > self.env.now)
    }

    /// Turn the inspection of quiet points on or off; a world starts with it on.
    pub fn quiet_checks(&mut self, on: bool) {
        self.checks_on = on;
    }

    /// An independent copy of a quiet world: its store and forge as they are, a cold root over them,
    /// and nothing of the story so far (no captures, nobody signed in).
    #[must_use]
    pub fn fork(&self) -> World {
        Self::from_snapshot(&self.snapshot())
    }

    /// A quiet world's durable state, kept to make any number of worlds from it (`from_snapshot`).
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        assert!(self.store.pending.is_empty() && self.store.idle(), "snapshot a world whose store is quiet");
        assert!(self.pending.is_empty(), "snapshot a world with no forge call pending");
        Snapshot {
            restart_config: crate::oracle::config::copy(&self.restart_config),
            landing_files: self.landing_files.clone(),
            limits: self.env.limits,
            now: self.env.now,
            wall: self.env.wall,
            store: self.store.snapshot(),
            fake_image: self.fake.image().expect("the fake forge has no call pending"),
            fake_now: self.fake_env.now,
            fake_wall: self.fake_env.wall,
            fake_config: self.fake_env.limits.clone(),
            branch_hooks: self.branch_hooks,
            primary_pull_news: self.primary_pull_news,
            auto_prepare: self.auto_prepare,
            gate: self.gate,
            period_budget: self.period_budget,
            checks_on: self.checks_on,
        }
    }

    /// A world over a snapshot: its store and forge as they were, a cold root over them,
    /// and nothing of the story so far (no captures, nobody signed in).
    #[must_use]
    pub fn from_snapshot(snapshot: &Snapshot) -> World {
        let fake =
            fake::Domain::from_image(&snapshot.fake_config, &snapshot.fake_image).expect("the fake forge's own image");
        Self::assemble(Parts {
            restart_config: crate::oracle::config::copy(&snapshot.restart_config),
            landing_files: snapshot.landing_files.clone(),
            limits: snapshot.limits,
            now: snapshot.now,
            wall: snapshot.wall,
            store: Store::from_snapshot(&snapshot.store),
            fake,
            fake_env: Env { now: snapshot.fake_now, wall: snapshot.fake_wall, limits: snapshot.fake_config.clone() },
            branch_hooks: snapshot.branch_hooks,
            primary_pull_news: snapshot.primary_pull_news,
            auto_prepare: snapshot.auto_prepare,
            gate: snapshot.gate,
            period_budget: snapshot.period_budget,
            checks_on: snapshot.checks_on,
        })
    }

    /// The next time something is due: the root's timer or the fake forge's, as `advance_ticks` finds it.
    pub fn next_due(&mut self) -> Option<Time> {
        let root = self.root.next_deadline(&self.env).into_iter().chain(self.checks.next_bound()).min();
        match (root, self.fake.next_deadline()) {
            (Some(root), Some(fake)) => Some(root.min(fake)),
            (root, None) => root,
            (None, fake) => fake,
        }
    }

    fn check_quiet(&mut self) {
        if !self.checks_on {
            return;
        }
        // A frozen root has the same inspection and core wall reading on each
        // tick. Its verdict stands through the first time-sensitive bound.
        // The landing hold can change without a root revision.
        let revision = self.root.revision();
        let held = self.root.forge().landing_held();
        let checked = self.checked_quiet.is_some_and(|(last_revision, through, last_held)| {
            last_revision == revision && last_held == held && through.is_none_or(|bound| self.env.now <= bound)
        });
        // A drained engine's waits belong to its next start. A bounds sweep
        // also inspects a running root parked on a forge reply: the pending
        // operation can still hold table entries until that reply arrives.
        let peer_busy = !self.pending.is_empty() || !self.held_write_answers.is_empty();
        if (checked && self.bounds.is_none())
            || self.drained.is_some()
            || (peer_busy && self.bounds.is_none() && self.checks.next_bound().is_none())
            || !self.quiet()
        {
            return;
        }
        if !checked {
            self.checks
                .quiet_reusing(&self.root, self.env.now, self.iteration, &mut self.inspection, &[])
                .unwrap_or_else(|finding| panic!("{finding}"));
            let through = self
                .inspection
                .tables()
                .iter()
                .flat_map(|table| &table.refused)
                .filter_map(|refused| refused.bound)
                .chain(self.checks.next_bound())
                .min();
            self.checked_quiet = Some((revision, through, held));
        }
        if let Some((kinds, ledger)) = &mut self.bounds {
            // Take each saturation sample, reusing the tables on a frozen root.
            ledger.saturation(kinds, &[&self.inspection], self.env.now).expect("monotonic quiet points");
        }
    }

    fn idle_until_timer(&mut self) -> bool {
        if self.period.is_none()
            || !self.events.is_empty()
            || !self.immediate.is_empty()
            || !self.out.is_empty()
            || !self.fake_out.is_empty()
            || !self.store.idle()
            || (self.auto_prepare && self.jobs.iter().any(|job| job.kind == jig_domain_link::JobKind(1)))
        {
            return false;
        }
        let revision = self.root.revision();
        if self.idle_revision.is_some_and(|(idle, _)| idle == revision) {
            return true;
        }
        if !self.root.quiescent() {
            return false;
        }
        self.idle_revision = Some((revision, self.root.next_deadline(&self.env)));
        true
    }

    /// Observe the fixed-tick horizon, skipping only idle ticks before either
    /// machine's next timer or the next inspection bound.
    pub fn advance_ticks(&mut self, mut ticks: u32) {
        if ticks > 0 && !self.oracle_running {
            self.sync_clock();
        }
        while ticks > 0 {
            let interval = self.tick_interval.as_nanos();
            if !self.oracle_running && interval > 0 && self.idle_until_timer() {
                self.check_quiet();
                let root = self.idle_revision.expect("idle root revision").1;
                let root = root.into_iter().chain(self.checks.next_bound()).min();
                let due = match (root, self.fake.next_deadline()) {
                    (Some(root), Some(fake)) => Some(root.min(fake)),
                    (root, None) => root,
                    (None, fake) => fake,
                };
                let skip = due.map_or(u64::from(ticks), |due| {
                    due.as_nanos().saturating_sub(self.env.now.as_nanos()).saturating_sub(1) / interval
                });
                let skip = u32::try_from(skip.min(u64::from(ticks))).expect("bounded by remaining ticks");
                if skip > 0 {
                    self.changed_tasks.clear();
                    for _ in 0..skip {
                        self.env.now = self.env.now.saturating_add(self.tick_interval);
                        self.iteration += 1;
                        self.checks.step(self.env.now, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
                        self.check_ends().unwrap_or_else(|finding| panic!("{finding}"));
                    }
                    self.sync_clock();
                    self.check_quiet();
                    self.fake.reclaim();
                    ticks -= skip;
                    continue;
                }
            }
            self.tick();
            ticks -= 1;
        }
    }

    fn sync_clock(&mut self) {
        self.env.wall = Wall::from_nanos(self.env.now.as_nanos());
        self.fake_env.now = self.env.now;
        self.fake_env.wall = self.env.wall;
    }

    pub fn tick(&mut self) {
        self.try_tick().unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Rehearse the workload's final committed store through a cold opening.
    pub(crate) fn check_workload_store(&self) -> Result<(), String> {
        crate::check::store(&self.store, &self.restart_config, &self.env.limits, self.env.wall, self.store.applied)
    }

    /// A tick whose referee finding is returned to a check's own test.
    pub fn try_tick(&mut self) -> Result<(), String> {
        // Do not move the large inline ledger on iterations with no injector.
        if self.restarts.is_some() {
            let mut injector = self.restarts.take().expect("enabled restart injector");
            injector.tick(self);
            self.restarts = Some(injector);
        }
        if self.restart_calls.is_some() {
            self.dispatch_restart_calls(None);
        }
        self.tick_with_reply_cut(None, true);
        self.check_ends()?;
        // A surviving job can use its link again only after the new engine
        // has adopted the worker's hello, not merely opened its store.
        if self.auto_prepare
            && self.root.ready()
            && test_access::core(self.root.test_engine()).fleet.channel_worker(Token::new(7)).is_some()
        {
            self.complete_prepare();
        }
        Ok(())
    }

    /// Let inputs, commits and API outcomes advance without an owner Resume.
    pub fn tick_without_resume(&mut self) {
        self.tick_with_reply_cut(None, false);
        self.check_ends().unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Apply the step saving a reply to `target`, losing its commit terminal.
    /// Other decisions and the clock follow an ordinary world tick.
    pub fn tick_losing_reply_commit(&mut self, target: u64) -> bool {
        let lost = self.tick_with_reply_cut(Some(target), true);
        self.check_ends().unwrap_or_else(|finding| panic!("{finding}"));
        lost
    }

    fn check_ends(&mut self) -> Result<(), String> {
        if self.ends.awaiting_open() && self.root.ready() {
            self.ends.opened(self.env.now);
        }
        self.ends.step(self.env.now, &self.store)
    }

    fn tick_with_reply_cut(&mut self, target: Option<u64>, resume: bool) -> bool {
        self.check_quiet();
        self.iteration += 1;
        self.changed_tasks.clear();
        // A Busy retry keeps the offered change step in flight. Drain that
        // read's timer before snapshotting; an idle procedure's poll is not work.
        let retry = if self.oracle_running
            && self.events.is_empty()
            && self.immediate.is_empty()
            && self.pending.is_empty()
            && self.store.idle()
            && self.store.has_due_change()
        {
            self.root.next_deadline(&self.env).filter(|due| *due <= self.env.now.saturating_add(Duration::from_secs(1)))
        } else {
            None
        };
        let mut next = retry.map_or(self.env.now, |due| self.env.now.max(due));
        if self.oracle_running {
            if !self.pending.is_empty()
                && let Some(due) = self.fake.next_deadline()
            {
                next = next.max(due);
            }
        } else {
            next = next.saturating_add(self.tick_interval);
        }
        let lost = self.visit_bounds(next, target, resume);
        self.env.now = next;
        self.sync_clock();
        // What the fake forge's Apps tell and the setup coordinator's timers move the root before it idles.
        crate::forge_setup::tick(self);
        self.checks.step(self.env.now, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
        // An idle shell has no input, output or owner continuation to run.
        // Keep the tick's observation instant, including both timer boundaries.
        if self.idle_until_timer()
            && self.idle_revision.expect("idle root revision").1.is_none_or(|due| due > self.env.now)
            && !self.fake.is_due(self.fake_env.now)
        {
            self.fake.reclaim();
            if self.oracle_running {
                // Cold readback takes the same quiet-point sample even when
                // neither machine has an input or a timer at this instant.
                self.check_quiet();
            }
            return false;
        }
        self.tick_at_now(target, resume, retry.is_some()) || lost
    }

    /// Move the story's clock through every kept bound, draining its timers at
    /// that instant. Other timers keep the story's ordinary tick policy.
    pub fn jump(&mut self, duration: Duration) {
        self.advance_to(self.env.now.saturating_add(duration));
    }

    /// An absolute clock move for stories that choose a deadline themselves.
    pub fn advance_to(&mut self, at: Time) {
        self.try_advance_to(at).unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Refuse a backwards clock move without changing the world.
    pub fn try_advance_to(&mut self, at: Time) -> Result<(), String> {
        if at < self.env.now {
            return Err("the story clock moves forward".to_owned());
        }
        self.check_quiet();
        self.visit_bounds(at, None, true);
        self.env.now = at;
        self.sync_clock();
        self.checks.step(at, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
        Ok(())
    }

    fn visit_bounds(&mut self, at: Time, target: Option<u64>, resume: bool) -> bool {
        let mut lost = false;
        while let Some(bound) = self.checks.next_bound().filter(|bound| *bound < at) {
            if bound < self.env.now {
                self.checks.step(self.env.now, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
            }
            self.env.now = bound;
            self.sync_clock();
            let mut drained = false;
            for _ in 0..STEPS {
                self.iteration += 1;
                self.checks.step(bound, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
                lost |= self.tick_at_now(target, resume, true);
                if self.auto_prepare {
                    self.complete_prepare();
                }
                self.check_ends().unwrap_or_else(|finding| panic!("{finding}"));
                if self.quiet() {
                    self.check_quiet();
                    drained = true;
                    break;
                }
            }
            assert!(
                drained,
                "seed {}: at {} ns, iteration {}: engine bound drain: immediate work did not drain in {STEPS} steps",
                self.restart_config.core.seed,
                bound.as_nanos(),
                self.iteration
            );
            // A wait still standing at the bound must not pin the clock forever:
            // its next move is the referee's finding, not another drain.
            if self.checks.next_bound().is_some_and(|next| next <= bound) {
                self.checks.step(at, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
            }
        }
        lost
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one tick preserves reply cuts, located sources and runner job answers together"
    )]
    fn tick_at_now(&mut self, target: Option<u64>, resume: bool, retrying_change: bool) -> bool {
        let mut lost = false;
        let store_loads = self.store.queued_engine_loads();
        if let Some(index) = self.events.iter().position(|event| !crate::waits_for_start(&self.root, event)) {
            let event = self.events.remove(index).expect("selected eligible input");
            self.send(event);
        }
        if let Some((_, writes)) = self.store.pending.front() {
            lost = target.is_some_and(|target| {
                writes.iter().any(|write| {
                    matches!(write,
                engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                    if row.number == target && row.inbox.iter().any(|word| matches!(word.from, tasks::Party::Task(_))))
                })
            });
            self.changed_tasks.extend(writes.iter().filter_map(|write| match write {
                engine::Write::Save(
                    row
                    @ Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_) | tasks::Stored::Ended(_))),
                ) => Some(row.key()),
                _ => None,
            }));
            let number = self.store.apply();
            if !lost {
                self.send(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }));
            }
        }
        if self.ends.awaiting_open() && self.root.ready() {
            self.ends.opened(self.env.now);
        }
        if self.period.is_none() && self.root.ready() {
            self.period = Some(1);
            let period = engine::PartyInput::Period { project: 1, period: 1, budget: self.period_budget, next: None };
            self.send(engine::Event::Party(period));
            // The repository's git identity, an application credential from
            // temper's own source (domain/root-translation.md, 2.1).
            self.send(engine::Event::Credential { number: 1, generation: 1, valid: Duration::from_secs(3600) });
        }
        // Store work submitted by an earlier root pass becomes input for a later pass.
        self.events.extend(self.store.advance_engine_loads(store_loads).into_iter().map(engine::Event::Store));
        if self.fake.is_due(self.fake_env.now) {
            fake::fire(&mut self.fake, &self.fake_env, &mut self.fake_out);
        }
        for _ in 0..self.fake_out.len() {
            match self.fake_out.pop().expect("counted fake output") {
                fake::Request::Reply { to, result } => {
                    // A crash abandons reply rights, not the remote operation.
                    let Some(call) = self.wire_calls.remove(&to.into_token()) else { continue };
                    let op = self.pending.remove(&call).expect("one pending forge call");
                    let repository = self.pending_repositories.remove(&call).expect("pending call's repository");
                    let result = match result {
                        Ok(answer) => {
                            let mut answer = translate::answer(&op, answer, &self.env.limits.forge.client);
                            if let Some(head) = self.lagging_pull_head
                                && let Ok(skein_forge::api::Answer::Pull(pull)) = &mut answer
                            {
                                pull.commit = head;
                            }
                            if let Ok(skein_forge::api::Answer::Run(run)) = &mut answer {
                                let raw::Answer::Jobs(jobs) = self
                                    .fake
                                    .inspect(&self.fake_env.limits, &repository, &raw::Read::Jobs { run: run.id })
                                    .expect("dispatched run jobs")
                                else {
                                    panic!("run jobs answer")
                                };
                                run.jobs = translate::run_jobs(jobs);
                            }
                            answer
                        }
                        Err(error) => {
                            if self.forgejo_merge_divergence
                                && error == raw::Error::Conflict
                                && matches!(
                                    op,
                                    skein_forge::api::Op::Write(skein_forge::api::Write::Merge {
                                        how: skein_forge::api::MergeHow::FastForwardOnly,
                                        ..
                                    })
                                )
                            {
                                // The provider-neutral fake reports divergence; Forgejo's
                                // dialect keeps its 500 as Timeout (skein/docs/design/forge/forgejo-operations.md, 1).
                                Err(skein_forge::api::Error::Timeout)
                            } else {
                                Err(translate::error(error, fake::time(&self.fake_env.limits, self.fake_env.now)))
                            }
                        }
                    };
                    if let Ok(skein_forge::api::Answer::Located { repository }) = &result
                        && let Some(name) = translate::locate_name(&op)
                    {
                        self.located_names.insert(*repository, name);
                    }
                    self.run_repositories.remove(&call);
                    let event = engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Client(
                        skein_forge_client::Event::Answered { free: 0, rate: None, call, cost: 1, result },
                    )));
                    let held = match self.hold_write_answers {
                        Some(HoldWrite::All) => matches!(op, skein_forge::api::Op::Write(_)),
                        Some(HoldWrite::Merge) => {
                            matches!(op, skein_forge::api::Op::Write(skein_forge::api::Write::Merge { .. }))
                        }
                        Some(HoldWrite::Update) => {
                            matches!(op, skein_forge::api::Op::Write(skein_forge::api::Write::Update { .. }))
                        }
                        None => false,
                    };
                    if held {
                        self.held_write_answers.push(event);
                    } else if self.hold_ancestry_answers
                        && matches!(&op, skein_forge::api::Op::Read(skein_forge::api::Read::Commits { .. }))
                    {
                        self.held_ancestry_answers.push(event);
                    } else {
                        self.events.push_back(event);
                    }
                }
                ref hook @ fake::Request::Hook { change: raw::Change::Pull, ref repository, .. }
                    if self.primary_pull_news && repository.as_ref() == b"org/repo" =>
                {
                    if let Some(hint) = translate::hint(forge_world::REPO, hook) {
                        self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
                    }
                }
                fake::Request::Hook {
                    repository, change: raw::Change::Push, branch: Some(branch), commit, by, ..
                } if self.branch_hooks && repository.as_ref() == b"org/repo" => {
                    let change = match (commit, by) {
                        (Some(commit), Some(actor)) => {
                            skein_forge::api::Change::BranchMoved { branch, head: translate::commit(commit), actor }
                        }
                        _ => skein_forge::api::Change::Branch(branch),
                    };
                    let hint = skein_forge::api::Hint { repository: forge_world::REPO, change, key: None };
                    self.events.push_back(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
                }
                fake::Request::Hook { .. } => {}
            }
        }
        if resume {
            temper_engine_domain_world::poll(&mut self.root, &self.env, &mut self.out);
        } else {
            engine::release(&mut self.root, &self.env, &mut self.out);
        }
        self.collect();
        self.flush();
        if !self.oracle_running || retrying_change {
            engine::fire(&mut self.root, &self.env);
        }
        engine::release(&mut self.root, &self.env, &mut self.out);
        self.collect();
        self.flush();
        self.root.reclaim();
        self.fake.reclaim();
        self.check_quiet();
        lost
    }

    // Opening and draining are distinct: background observations are queued
    // after catch-up and can still be in flight when the engine opens.
    fn await_open(&mut self) {
        for _ in 0..STEPS {
            if !self.ends.awaiting_open() {
                return;
            }
            self.tick();
        }
        assert!(!self.ends.awaiting_open(), "engine did not open: {:?}", self.root.start_phase());
    }

    pub fn until(&mut self, target: Until) {
        if matches!(target, Until::Ready | Until::ForgeReplies) {
            self.await_open();
        }
        for _ in 0..STEPS {
            self.tick();
            let done = match target {
                Until::Ready | Until::ForgeReplies => {
                    self.root.quiescent()
                        && self.events.is_empty()
                        && self.store.idle()
                        && (!matches!(target, Until::ForgeReplies) || self.pending.is_empty())
                }
                Until::SignedIn => self.signed_in.is_some(),
                Until::Adopted => !self.adopted.is_empty(),
                Until::Assigned => !self.assigned.is_empty(),
                Until::Subscribed => self
                    .answers
                    .iter()
                    .any(|answer| matches!(answer, temper_engine_domain::CallAnswer::Subscribed { .. })),
                Until::News => {
                    let task = self.assigned.first().expect("assigned subscriber").task;
                    match self.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)))) {
                        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) => {
                            row.inbox.iter().any(|word| matches!(word.kind, tasks::MessageKind::News { .. }))
                        }
                        _ => false,
                    }
                }
                Until::Read => {
                    self.answers.iter().any(|answer| matches!(answer, temper_engine_domain::CallAnswer::ForgeRead(_)))
                }
                Until::Effect => self
                    .answers
                    .iter()
                    .any(|answer| matches!(answer, temper_engine_domain::CallAnswer::ForgeEffect { .. })),
                Until::Delegated => {
                    self.answers.iter().any(|answer| matches!(answer, temper_engine_domain::CallAnswer::Delegated(_)))
                }
                Until::SecondAssignment => self.assigned.len() >= 2,
            };
            if done {
                return;
            }
        }
        panic!(
            "forge root did not reach {target:?}; answers={:?}, assignments={:?}, task2={:?}, task3={:?}, forge={:?}",
            self.answers,
            self.assigned,
            self.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(2)))),
            self.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(3)))),
            self.store.rows.values().filter(|row| matches!(row, Record::Forge { .. })).collect::<Vec<_>>()
        );
    }

    #[must_use]
    pub fn main_tip(&self) -> u64 {
        self.fake.branch(b"org/repo", b"main").expect("main tip")
    }

    /// Advance the base as an external owner would, and take its file read before the next step.
    pub fn advance_home_file(&mut self, path: &[u8], body: &[u8]) {
        let owner = b"org/repo";
        let branch = b"main";
        self.fake_env.limits.limits.content_bytes =
            self.fake_env.limits.limits.content_bytes.max(u32::try_from(body.len()).expect("fixture file"));
        fake::advance(&mut self.fake, &self.fake_env, owner, branch, path, body, 1)
            .expect("owner advances the fixture base");
        let tip = translate::commit(self.main_tip());
        self.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
            hint: skein_forge::api::Hint {
                repository: forge_world::REPO,
                change: skein_forge::api::Change::Branch(branch.as_slice().into()),
                key: None,
            },
        })));
        for _ in 0..STEPS {
            self.tick();
            if self.root.project_temper_revision(1).is_some_and(|row| row.commit == Some(tip)) {
                return;
            }
        }
        panic!("the base file read did not settle: {:?}", self.root.project_temper_revision(1));
    }

    pub fn adopt(&mut self) {
        self.adopt_in(1);
    }

    pub fn adopt_in(&mut self, project: u32) {
        self.adopt_landing_with_checks(project, b"main", b"temper/", true, Box::new([]));
    }

    pub fn sign_in(&mut self) {
        self.until(Until::Ready);
        self.request_sign_in();
        self.until(Until::SignedIn);
    }

    /// Wait for a new session when the cached session may have expired.
    pub fn renew_sign_in(&mut self) {
        self.signed_in = None;
        self.sign_in();
    }

    /// Ask without draining unrelated forge retries before the local request.
    pub fn request_sign_in(&mut self) {
        self.send(engine::Event::Party(engine::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(90)),
            identity: people::Identity {
                key: temper_engine_domain_forge::user_key(1, 7_u64),
                login: Box::from(&b"owner"[..]),
                name: Box::from(&b"Owner"[..]),
            },
        }));
    }

    pub fn adopt_landing(&mut self, landing: &[u8]) {
        if landing != b"main" {
            assert_eq!(
                self.external(1, raw::Op::Git(raw::Git::Create { branch: landing.into(), commit: self.main_tip() })),
                raw::Answer::Branch(raw::Created::Created)
            );
        }
        self.adopt_landing_with_checks(1, landing, b"temper/", true, Box::new([]));
    }

    pub fn adopt_with_checks(&mut self, ci: bool, checks: Box<[u32]>) {
        self.adopt_landing_with_checks(1, b"main", b"temper/", ci, checks);
    }

    pub fn adopt_with_prefix(&mut self, prefix: &[u8]) {
        self.adopt_landing_with_checks(1, b"main", prefix, true, Box::new([]));
    }

    fn adopt_landing_with_checks(&mut self, project: u32, landing: &[u8], prefix: &[u8], ci: bool, checks: Box<[u32]>) {
        self.sign_in();
        self.send(engine::Event::Party(engine::PartyInput::Application {
            scope: jig_domain_people::ApplicationScope::Project(project),
            reply_to: ReplyTo::new(Token::new(91)),
            sign_in: self.signed_in.expect("signed in"),
            key: [91; 16],
            digest: [5; 32],
            carried: None,
            request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
                project,
                home: true,
                forge: forge_world::REPO.forge,
                host: Box::from(&b"forge.example"[..]),
                owner: Box::from(&b"org"[..]),
                name: Box::from(&b"repo"[..]),
                prefix: prefix.into(),
                role: forge_top::Role::Owned,
                landing: landing.into(),
                ci,
                checks,
            })),
        }));
        self.until(Until::Adopted);
        assert!(matches!(self.adopted.as_slice(), [forge_top::ApplicationOutcome::Adopted(_)]), "{:?}", self.adopted);
        // Unlike a setting, a base file supplies policy only after the adopted home is read.
        if self.landing_files.contains_key(&project)
            && self
                .fake
                .branch(b"org/repo", landing)
                .and_then(|tip| self.fake.object(tip))
                .is_some_and(|object| object.tree.get(temper_protocol_temper_dir::LANDING_TOML).is_some())
        {
            for _ in 0..STEPS {
                if self.root.project_temper_revision(project).is_some() {
                    break;
                }
                self.tick();
            }
        }
    }
}

fn second_project(config: &mut engine::Config, limits: &mut engine::Limits) {
    limits.authority.projects = 2;
    limits.people.projects = 3;
    limits.people.initial_owners = 2;
    let first = &config.core.seed_projects[0];
    let second = jig_domain_core::SeedProject { number: 2, name: "project-2".into(), policy: first.policy.clone() };
    let mut projects = std::mem::take(&mut config.core.seed_projects).into_vec();
    projects.push(second);
    config.core.seed_projects = projects.into_boxed_slice();
    let identity = config.core.owners[0].identity.clone();
    let mut owners = std::mem::take(&mut config.core.owners).into_vec();
    owners.push(people::InitialOwner { project: 2, identity });
    config.core.owners = owners.into_boxed_slice();
}

fn settings_owner(config: &mut engine::Config, limits: &engine::Limits, identity: &people::IdentityKey) {
    for owner in &mut config.core.owners {
        owner.identity = identity.clone();
    }
    declare_forge_settings(config, limits);
}

fn forge_bootstrap(config: &engine::Config) -> engine::Config {
    // The fixture seeds first-start rows, then the live root installs application defaults.
    let mut bootstrap = crate::oracle::config::copy(config);
    bootstrap.core.kinds = Box::new([]);
    bootstrap
}

fn declare_forge_settings(config: &mut engine::Config, limits: &engine::Limits) {
    // Like a deployment, the forge must own settings kinds to receive Revision.
    if config.core.kinds.is_empty() {
        config.core.kinds = temper_engine_service_stock::stock::kinds(limits, config.core.connectors[0]);
    }
}

#[must_use]
pub fn change_world(
    silent_ci: bool,
    passes: u32,
    approval: Option<engine::Freshness>,
) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    change_world_with_gate(silent_ci, passes, approval, false)
}

#[must_use]
pub fn change_world_with_gate(
    silent_ci: bool,
    passes: u32,
    approval: Option<engine::Freshness>,
    agent_gate: bool,
) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    change_world_with_policy(silent_ci, passes, approval, agent_gate, false, false, false)
}

#[expect(clippy::fn_params_excessive_bools, reason = "independent CI, gate and policy settings select test worlds")]
#[must_use]
pub fn change_world_with_policy(
    silent_ci: bool,
    passes: u32,
    approval: Option<engine::Freshness>,
    agent_gate: bool,
    no_ci: bool,
    owner_gate: bool,
    tracked: bool,
) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    let world = World::configured_policy(
        true,
        true,
        silent_ci,
        passes,
        paths::Gate { approval, agent: agent_gate, owner: owner_gate, ..paths::Gate::default() },
        None,
    );
    change_world_in(world, paths::Change { no_ci, owner_gate, tracked })
}

#[must_use]
pub fn change_world_in(
    world: World,
    policy: paths::Change,
) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    change_world_funded(world, policy, 40)
}

#[must_use]
pub fn change_world_funded(
    world: World,
    policy: paths::Change,
    spend: u64,
) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    change_world_with_result_words(world, policy, spend, 32)
}

/// Prepare the same producer with room for a story's landing result words.
#[must_use]
pub fn change_world_with_result_words(
    mut world: World,
    policy: paths::Change,
    spend: u64,
    words: u32,
) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    let paths::Change { no_ci, owner_gate: _, tracked } = policy;
    let shape = if tracked { ChangeOwner::NestedGoals } else { ChangeOwner::Untracked };
    world = change_method(world, shape, no_ci, words + RESULT_MESSAGE_BYTES);
    host_change_owner(&mut world);
    let coordinator = start_change_owner(
        &mut world,
        92,
        b"make the fix",
        if tracked { tasks::TemplateBudget::Amount(200) } else { tasks::TemplateBudget::AsAllowed { cap: None } },
    );
    // Both tracked goals must gather the change in their subtree.
    let owner = if tracked { delegated_goal(&mut world, &coordinator) } else { coordinator };
    let producer_index = world.assigned.len();
    let root = owner_root(&world, &owner);
    let member = scripted_change(&world, &owner, b"Small fix", spend, words + RESULT_MESSAGE_BYTES);
    let event = world.protocol.call(
        Token::new(7),
        owner.task,
        owner.attempt,
        93,
        engine::Call { completion: 1, position: 1, tool: engine::Tool::Delegate { batch: Box::new([member]) } },
    );
    let answer_index = world.answers.len();
    world.send(event);
    for _ in 0..200 {
        if world.answers.len() > answer_index || !world.call_errors.is_empty() {
            break;
        }
        world.tick();
    }
    assert!(
        matches!(world.answers.get(answer_index), Some(engine::CallAnswer::Delegated(_))),
        "change delegate: {:?} {:?}",
        world.answers.get(answer_index),
        world.call_errors
    );

    for _ in 0..200 {
        if world.assigned.len() > producer_index {
            break;
        }
        world.tick();
    }
    let producer = world.assigned.get(producer_index).expect("change producer assigned").clone();
    assert_eq!(
        producer.workspace.repositories[0].landing.as_deref(),
        Some(b"main".as_slice()),
        "initial producer starts from Base"
    );
    let change = world
        .answers
        .iter()
        .rev()
        .find_map(|answer| match answer {
            temper_engine_domain::CallAnswer::Delegated(numbers) => numbers.first().map(|made| made.task),
            _ => None,
        })
        .expect("change task number");
    assert!(
        world.store.rows.values().any(|stored| matches!(stored,
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))
                if task.number == producer.task && task.authority.grants.iter().any(|grant|
                    grant.connector == 0 && grant.kind == 2
                        && grant.pattern.segments.last().map(AsRef::as_ref)
                            == Some(root.to_string().as_bytes())
                        && matches!(&grant.pattern.last, tasks::Last::Exact(prefix)
                            if prefix.as_ref() == format!("c{change}").as_bytes()))
        )),
        "producer inherits the change task's numbered branch grant"
    );
    let branch = producer.workspace.repositories[0].push.clone().expect("writable change branch");
    (world, owner, producer, branch)
}

fn owner_root(world: &World, owner: &engine::Assignment) -> u64 {
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(owner.task))))
    else {
        panic!("change owner remains live")
    };
    row.root
}

/// The exact raw change shape used by the forge stories, admitted on the held change edge.
#[must_use]
pub fn scripted_change(
    world: &World,
    owner: &engine::Assignment,
    words: &[u8],
    spend: u64,
    result_words: u32,
) -> engine::Delegate {
    let root = owner_root(world, owner);
    let grant = tasks::Grant {
        connector: 0,
        kind: 2,
        pattern: tasks::Pattern {
            segments: Box::new([Box::from(&b"forge"[..]), Box::from(&b"forge.example"[..]), Box::from(&b"org"[..])]),
            last: tasks::Last::Open(Box::from(&b"repo"[..])),
        },
    };
    let child_authority = tasks::Authority {
        tools: tasks::Tools(1023),
        grants: [1, 3, 4, 10, 11, 12].map(|kind| tasks::Grant { kind, ..grant.clone() }).into(),
        // The change's six tasks: a producer and five review attempts.
        delegation: tasks::Delegation {
            kinds: Box::new([
                tasks::AuthorityExecutor::Charter(1),
                tasks::AuthorityExecutor::Charter(2),
                tasks::AuthorityExecutor::Charter(4),
            ]),
            tasks: 6,
            depth: 1,
        },
        // Each run's spend must fund its finishing reserve, six with the
        // world's charter: room for six attempts of five.
        budget: tasks::Budget { spend, deadline: None },
        notes: tasks::Scopes(0),
        note_resources: Box::new([]),
        models: tasks::Models::NONE,
    };
    engine::Delegate {
        recipe: Some(b"change".as_slice().into()),
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Procedure { connector: 0, code: 2 },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: words.into(),
            parameters: Box::new([
                tasks::Parameter::Resource {
                    name: 1,
                    connector: 0,
                    resource: temper_engine_domain_forge::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                },
                tasks::Parameter::Bytes { name: 2, value: Box::from(&b"main"[..]) },
                tasks::Parameter::Bytes { name: 6, value: Box::from(&b"file"[..]) },
            ]),
            inputs: Box::new([]),
        },
        // Keep landing identity beside its live result label.
        contract: tasks::Contract::Change { connector: 0, kind: 1, words: result_words, choices: Box::new([]) },
        authority: child_authority,
        symbolic_grants: [2, 17]
            .map(|kind| tasks::Grant {
                connector: 0,
                kind,
                pattern: tasks::Pattern {
                    segments: Box::new([
                        Box::from(&b"forge"[..]),
                        Box::from(&b"forge.example"[..]),
                        Box::from(&b"org"[..]),
                        Box::from(&b"repo"[..]),
                        Box::from(&b"branch"[..]),
                        Box::from(&b"temper"[..]),
                        root.to_string().into_bytes().into_boxed_slice(),
                    ]),
                    last: tasks::Last::Open(Box::from(&b"c"[..])),
                },
            })
            .into(),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        ..crate::fixtures::report_delegate(words, Box::new([]))
    }
}

const CHANGE_WAY: &[u8] = b"coordinate";
const CHANGE_RECIPE: &str = "[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
questions = 'up'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'fixture-build' }
contract = 'change'
";

#[derive(Clone, Copy)]
pub enum ChangeOwner {
    Untracked,
    Branch,
    BranchChanges,
    Goal,
    GoalWithReport,
    NestedGoals,
    NestedCoordinators,
}

/// The scripted coordinator and its change edge, on the world's own forge and policy.
#[must_use]
pub fn change_method(world: World, owner: ChangeOwner, no_ci: bool, result_words: u32) -> World {
    change_method_with(world, owner, no_ci, result_words, &[])
}

/// Install extra project charters alongside the fixture's coordinator and change edge.
#[must_use]
pub fn change_method_with(
    mut world: World,
    owner: ChangeOwner,
    no_ci: bool,
    result_words: u32,
    extra_files: &[(&[u8], &[u8])],
) -> World {
    assert_eq!(world.env.now, Time::ZERO, "install a fixture way before startup");
    if matches!(owner, ChangeOwner::BranchChanges) {
        world = world.with_goal_closer();
    }
    let defaults = &mut world.restart_config.core.defaults;
    // Scripted worlds have a dedicated coordinator; a stock-policy world
    // uses its chat charter's settings for the coordinator's project charter.
    let coordinator =
        defaults.charters.iter_mut().find(|row| matches!(row.number, 1 | 17)).expect("coordinator settings");
    let settings = coordinator.name.get_or_insert_with(|| b"fixture-owner".as_slice().into()).clone();
    let producer = defaults.charters.iter_mut().find(|row| row.number == 2).expect("scripted producer");
    let producer = producer.name.get_or_insert_with(|| b"fixture-producer".as_slice().into());
    let builder = format!(
        "+++\nsettings = '{}'\n+++\nComplete the task within its authority.\n",
        std::str::from_utf8(producer).expect("settings name")
    );
    let charter = format!(
        "+++\nsettings = '{}'\n+++\nComplete the task within its authority.\n",
        std::str::from_utf8(&settings).expect("settings name")
    );
    if let Some(reviewer) = defaults.charters.iter_mut().find(|row| row.number == 4) {
        reviewer.name.get_or_insert_with(|| b"reviewer".as_slice().into());
    }
    let shape = defaults.templates.iter_mut().find(|row| row.number == 2).expect("work shape");
    shape.contract = tasks::Contract::Report { words: result_words };
    if !defaults.templates.iter().any(|row| row.number == 8) {
        let mut templates = std::mem::take(&mut defaults.templates).into_vec();
        let mut gathering = templates.iter().find(|row| row.number == 2).expect("goal shape").clone();
        gathering.number = 8;
        gathering.shown = b"milestone".as_slice().into();
        templates.push(gathering);
        defaults.templates = templates.into_boxed_slice();
    }
    world.root = engine::Domain::new(crate::oracle::config::copy(&world.restart_config), &world.env.limits)
        .expect("change method configuration");
    let change = if matches!(owner, ChangeOwner::BranchChanges) {
        std::borrow::Cow::Owned(CHANGE_RECIPE.replace("into = 'base'", "into = 'parent'"))
    } else {
        std::borrow::Cow::Borrowed(CHANGE_RECIPE)
    };
    let owner = match owner {
        ChangeOwner::Untracked => {
            "delegates = { change = {}, report = {} }\n[tasks.report]\nexecutor = { agent = 'fixture-owner' }\n"
        }
        ChangeOwner::Branch | ChangeOwner::BranchChanges => {
            "holds = ['branch']\nlands = 'whole'\ninto = 'base'\ntracked = true\ndelegates = { change = {} }\n"
        }
        ChangeOwner::Goal => "tracked = true\npriority = 3\ndelegates = { change = {} }\n",
        ChangeOwner::GoalWithReport => {
            "tracked = true\npriority = 3\ndelegates = { change = {}, report = {} }\n[tasks.report]\nexecutor = { agent = 'fixture-owner' }\n"
        }
        ChangeOwner::NestedGoals => {
            "tracked = true\npriority = 3\ndelegates = { goal = {} }\n[tasks.goal]\nexecutor = { agent = 'fixture-owner' }\ntracked = true\npriority = 3\ndelegates = { change = {} }\n"
        }
        ChangeOwner::NestedCoordinators => {
            "delegates = { goal = {} }\n[tasks.goal]\nexecutor = { agent = 'fixture-owner' }\ndelegates = { change = {} }\n"
        }
    };
    let method = format!(
        "headline = 'Coordinate a fix'\nstart = 'coordinate'\n[tasks.coordinate]\nexecutor = {{ agent = 'fixture-owner' }}\n{owner}{change}"
    );
    let mut files: Vec<(&[u8], &[u8])> = vec![
        (b".temper/ways.toml", b"offer = ['coordinate']\n"),
        (b".temper/ways/coordinate.toml", method.as_bytes()),
        (b".temper/charters/fixture-owner.md", charter.as_bytes()),
        (b".temper/charters/fixture-build.md", builder.as_bytes()),
    ];
    files.extend_from_slice(extra_files);
    world.fake_env.limits.limits.files = world.fake_env.limits.limits.files.max(16);
    world.fake_env.limits.limits.content_bytes = world.fake_env.limits.limits.content_bytes.max(512);
    if no_ci { starting::method_world_without_ci(world, &files) } else { starting::method_world(world, &files) }
}

/// Register the fixture's scripted worker, unless a story supplies its own declaration.
pub fn host_change_owner(world: &mut World) {
    let mut bounds = protocol::bounds();
    bounds.message_bytes = bounds.message_bytes.max(world.env.limits.tasks.message_bytes);
    world.send(protocol::hello_with(Token::new(7), 0, world.env.limits.fleet.slots, bounds, Box::new([])));
}

/// Start the coordinator on the already adopted fixture method.
pub fn start_change_owner(
    world: &mut World,
    key: u8,
    words: &[u8],
    budget: tasks::TemplateBudget,
) -> engine::Assignment {
    let mut call = starting::call(Some(CHANGE_WAY));
    call.words = words.into();
    call.values.budget = Some(budget);
    let (task, _, _) = starting::started(starting::start(world, key, call), CHANGE_WAY);
    for _ in 0..200 {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("change owner {task} not assigned");
}

/// Make a named child coordinator using its held recipe and the story's spend.
#[must_use]
pub fn change_owner_delegate(world: &World, parent: &engine::Assignment, spend: u64, words: &[u8]) -> engine::Tool {
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(parent.task))))
    else {
        panic!("tracked parent remains live")
    };
    let work = test_access::core(world.root.test_engine()).work(parent.task).expect("coordinator's way");
    let recipe = work.named(b"goal").expect("goal recipe");
    let mut authority = row.authority.clone();
    authority.budget.spend = spend;
    authority.delegation.depth = 2;
    authority.delegation.tasks = 8;
    engine::Tool::Delegate {
        batch: Box::new([engine::Delegate {
            recipe: Some(recipe.name.clone()),
            charter: recipe.charter_ref(&work.name),
            tracked: recipe.template.tracked,
            contract: recipe.template.contract.clone(),
            flags: recipe.template.flags,
            label: recipe.template.label,
            authority,
            ..crate::fixtures::report_delegate(words, Box::new([]))
        }]),
    }
}

fn delegated_goal(world: &mut World, parent: &engine::Assignment) -> engine::Assignment {
    let tool = change_owner_delegate(world, parent, 100, b"delegated goal");
    let event = world.protocol.call(
        Token::new(7),
        parent.task,
        parent.attempt,
        90,
        engine::Call { completion: 1, position: 1, tool },
    );
    world.send(event);
    world.until(Until::SecondAssignment);
    let goal = world.assigned[1].clone();
    let event =
        world.protocol.answer(Token::new(7), parent.task, parent.attempt, 0, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    world.advance_ticks(20);
    goal
}

#[derive(Clone, Copy, Default)]
pub struct Gate {
    /// Agent and owner reviews use Exact unless the story chooses another rule.
    pub freshness: Option<engine::Freshness>,
    pub approval: Option<engine::Freshness>,
    pub agent: bool,
    pub owner: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Change {
    pub no_ci: bool,
    pub owner_gate: bool,
    pub tracked: bool,
}

/// Two live procedures with distinct landing branches. The scripted root lets
/// stories observe `WakeProcedure` before offering each fresh-read step.
#[must_use]
pub fn hint_world() -> forge_world::World {
    hint_world_for_goal(false, true)
}

#[must_use]
pub fn shared_goal_hint_world() -> forge_world::World {
    hint_world_for_goal(true, true)
}

/// Isolate procedure reads from the independent home-method branch observer.
#[must_use]
pub fn hint_world_without_method(shared_goal: bool) -> forge_world::World {
    hint_world_for_goal(shared_goal, false)
}

fn hint_world_for_goal(shared_goal: bool, method: bool) -> forge_world::World {
    use temper_engine_domain_forge_change as change;
    let mut world = if method { forge_world::World::new(71) } else { forge_world::World::without_landing_file(71) };
    world.adopt();
    world.produce(b"release");
    let first_base = if shared_goal { b"release".as_slice() } else { b"main".as_slice() };
    for (task, branch, base) in [(51, b"temper/a".as_slice(), first_base), (52, b"temper/b", b"release")] {
        world.produce_on(branch, base);
        let pull = world.open_pull(branch, base);
        let head = translate::commit(world.branch(branch));
        let mut row = forge_world::changes::change_row();
        row.task = task;
        row.change.task = task;
        row.branch = branch.into();
        row.base = base.into();
        row.goal = if shared_goal { Some(70) } else { None };
        row.pull = Some(pull);
        row.change.last_head = Some(head);
        row.change.since = world.wall();
        row.change.state = change::State::Gating { head, asked: Box::new([9]) };
        row.change.gates = Box::new([change::Gate {
            number: 9,
            kind: change::GateKind::Agent,
            blocking: true,
            freshness: change::Freshness::Exact,
            eager: false,
        }]);
        world.event(forge_top::Event::Change { row });
    }
    world.run_for(3);
    for task in [51, 52] {
        hint_step(&mut world, task, task);
    }
    world.take_seen();
    world.take_calls();
    world
}

pub fn hint_step(world: &mut forge_world::World, task: u64, entry: u64) {
    use temper_engine_domain_forge_change as change;
    world.event(forge_top::Event::StepChange {
        merge_job: false,
        task,
        entry,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Unknown,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: true,
    });
    world.run_for(1);
}

pub fn add_reader(policy: &mut authority::Policy) {
    let mut reader = policy.roles[0].clone();
    reader.number = people::Role::Observer.number();
    reader.authority.grants = Box::new([]);
    reader.requests = authority::Requests(0);
    reader.decides = authority::Proposals(0);
    policy.roles = Box::new([policy.roles[0].clone(), reader]);
}

impl World {
    /// A deliberately broken fixture; the story names its writer finding.
    pub fn broken(&mut self) {
        self.broken = true;
    }

    /// Settle, read the public documents, crash the same store, and compare.
    pub fn close(&mut self) {
        self.close_with_method_observation(None);
    }

    /// Check a method observation this story expects its cold root to repeat.
    pub fn close_reobserved_method(&mut self, project: u32) {
        self.close_with_method_observation(Some(project));
    }

    fn close_with_method_observation(&mut self, project: Option<u32>) {
        if self.broken {
            self.ends.close(self.env.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
            return;
        }
        self.oracle_running = true;
        self.oracle_settle();
        self.ends.close(self.env.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
        let forges = self.root.forges();
        let mut snapshot = crate::oracle::Snapshot::new(&self.store.rows, self.env.wall);
        for (sign_in, read) in &snapshot.queries {
            snapshot.answers.push(self.oracle_read(*sign_in, read.clone()));
        }
        let subjects = crate::oracle::forge_subjects(&self.store.rows);
        let mut documents = Vec::new();
        for (sign_in, project, subject) in &subjects {
            documents.push(self.oracle_document(*sign_in, *project, *subject));
        }
        self.oracle_settle();
        self.store.crash(0);
        snapshot.compare_rows(&self.store.rows).unwrap_or_else(|finding| panic!("{finding}"));
        let mut config = crate::oracle::config::copy(&self.restart_config);
        for worker in &mut config.core.defaults.workers {
            worker.places = self.env.limits.fleet.slots;
        }
        self.root = engine::Domain::new(config, &self.env.limits).expect("restart configuration");
        self.idle_revision = None;
        self.checked_quiet = None;
        self.out = Queue::uncapped();
        self.events.clear();
        self.drained = None;
        self.ends.restarted(self.env.now);
        self.period = Some(1);
        self.events.push_back(engine::Event::Credential { number: 1, generation: 1, valid: Duration::from_secs(3600) });
        if let Some(peer) = &self.oracle_peer {
            self.events.push_back(peer.reconnect(
                self.assigned.iter().filter(|assignment| {
                    matches!(self.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(assignment.task)))),
                        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task))))
                        if matches!(task.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt } | tasks::Active::Running { attempt }) if attempt == assignment.attempt))
                }).map(|assignment| protocol::hosting(assignment.task, assignment.attempt, jig_domain_link::Phase::Active)).collect(),
            ));
        }
        // Start the cold open before draining its terminals and the queued reconnects.
        self.send(engine::Event::Restart { pending: self.store.pending_generation });
        // Restoration and the newly opened root's peer exchanges are separate phases.
        for _ in 0..STEPS {
            if self.root.ready() {
                break;
            }
            self.tick();
        }
        assert!(self.root.ready(), "restart oracle opens the cold root");
        self.oracle_settle();
        let delegation = crate::oracle::RestartDelegation::from_config(&self.restart_config, &self.env.limits);
        let checked = if let Some(project) = project {
            snapshot.compare_reobserved_method(&self.store.rows, delegation, project)
        } else {
            snapshot.compare_rows_after_restart(&self.store.rows, delegation)
        };
        checked.unwrap_or_else(|finding| panic!("{finding}"));
        crate::oracle::compare_forges(forges, self.root.forges()).unwrap_or_else(|finding| panic!("{finding}"));
        for (index, (sign_in, read)) in snapshot.queries.iter().enumerate() {
            let wall = self.env.wall;
            let answer = self.oracle_read(*sign_in, read.clone());
            let delegation = crate::oracle::RestartDelegation::from_config(&self.restart_config, &self.env.limits);
            let checked = if snapshot.session_expired(*sign_in, wall) {
                snapshot.compare_answer_at(index, answer, wall)
            } else {
                snapshot.compare_answer_after_restart(index, answer, delegation)
            };
            checked.unwrap_or_else(|finding| panic!("{finding}"));
        }
        for ((sign_in, project, subject), before) in subjects.iter().zip(documents) {
            let expired = snapshot.session_expired(*sign_in, self.env.wall);
            let after = self.oracle_document(*sign_in, *project, *subject);
            let expected = if expired { None } else { before };
            crate::oracle::compare_forge(*project, *subject, expected, after)
                .unwrap_or_else(|finding| panic!("{finding}"));
        }
        self.oracle_settle();
        self.oracle_running = false;
        self.ends.close(self.env.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Drain immediate terminals while permitting tasks that wait on an account or a host.
    pub fn oracle_settle(&mut self) {
        // These are the world's held terminals, not new actions from surviving peers.
        self.release_write_answers();
        if self.hold_read_for.is_none()
            && let Some(reads) = self.held_reads.take()
        {
            for read in reads {
                self.out.push(read);
            }
            self.collect();
        }
        self.await_open();
        let mut quiet = 0;
        for _ in 0..STEPS {
            let commit = self.store.applied;
            self.tick();
            // A hosted attempt may keep a future fleet deadline armed. No
            // timer is fired merely to close a story; all immediate terminals drain.
            if self.root.ready()
                && !self.root.forge_work_ready()
                && self.root.held_bytes() == 0
                && self.events.is_empty()
                && self.immediate.is_empty()
                && self.pending.is_empty()
                && self.store.idle()
                && self.store.held.is_empty()
                && self.store.applied == commit
                && !(self.store.has_due_change()
                    && self
                        .root
                        .next_deadline(&self.env)
                        .is_some_and(|due| due <= self.env.now.saturating_add(Duration::from_secs(1))))
            {
                quiet += 1;
                if quiet == 2 {
                    return;
                }
            } else {
                quiet = 0;
            }
        }
        panic!(
            "restart oracle forge world did not settle: ready={} held={} events={} immediate={:?} pending={:?} store_idle={} held_commits={} phase={:?} stop={:?} first={:?}",
            self.root.ready(),
            self.root.held_bytes(),
            self.events.len(),
            self.immediate,
            self.pending,
            self.store.idle(),
            self.store.held.len(),
            self.root.start_phase(),
            self.root.start_stop(),
            self.events.front()
        );
    }

    fn oracle_read(&mut self, sign_in: u64, read: jig_domain_core::reads::Read) -> jig_domain_core::reads::Answer {
        const REPLY: Token = Token::new(0x4e32);
        self.reads.clear();
        self.send(engine::Event::Party(engine::PartyInput::Read {
            reply_to: ReplyTo::new(REPLY),
            sign_in,
            read: Box::new(read),
        }));
        for _ in 0..STEPS {
            if let Some(index) = self.reads.iter().position(|(reply, _)| *reply == ReplyTo::new(REPLY)) {
                return self.reads.remove(index).1;
            }
            self.tick();
        }
        panic!("restart oracle party read did not answer");
    }

    /// Watch the deployment's worker bases as the signed-in person.
    pub fn watch_bases(&mut self, watcher: Token) {
        let connector = self.forge_connector();
        self.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: self.signed_in.expect("signed in"),
            subject: jig_domain_core::documents::Watched::Application {
                scope: jig_domain_people::ApplicationScope::Deployment,
                connector,
                subject: Token::new(engine::BASES_SUBJECT),
            },
            window: jig_domain_core::documents::Window { rows: 1, after: None },
        }));
        self.oracle_settle();
    }

    pub(crate) fn forge_connector(&self) -> u16 {
        self.restart_config.core.connectors[0]
    }

    /// One authenticated forge document, using a fresh watch identity for each subject.
    #[must_use]
    pub fn oracle_document(&mut self, sign_in: u64, project: u32, subject: u64) -> Option<forge_top::Document> {
        let watch = Token::new(self.oracle_watcher);
        self.oracle_watcher = self.oracle_watcher.checked_add(1).expect("fixture watch identities");
        self.oracle_documents.clear();
        self.panels.retain(|(watcher, _)| *watcher != watch);
        let tapped = self.watch_ends.is_some();
        self.watch_ends.get_or_insert_with(Vec::new);
        self.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher: watch,
            sign_in,
            subject: documents::Watched::Application {
                scope: people::ApplicationScope::Project(project),
                connector: self.restart_config.core.connectors[0],
                subject: Token::new(subject),
            },
            window: documents::Window { rows: self.env.limits.documents.rows, after: None },
        }));
        self.oracle_settle();
        // A quiet root can still have a watch due on the next document pass.
        // A story can advance that timer; the restart oracle freezes its clock.
        if !self.oracle_running {
            for _ in 0..STEPS {
                if self.oracle_documents.iter().any(|(watcher, _)| *watcher == watch)
                    || self.panels.iter().any(|(watcher, _)| *watcher == watch)
                    || self.watch_ends.as_ref().is_some_and(|ends| ends.iter().any(|(watcher, _)| *watcher == watch))
                {
                    break;
                }
                self.tick();
            }
        }
        if !tapped {
            self.watch_ends = None;
        }
        let mut answer = self
            .oracle_documents
            .iter()
            .rev()
            .find_map(|(watcher, doc)| (*watcher == watch).then(|| doc.clone()))
            .or_else(|| {
                self.panels.iter().rev().find_map(|(watcher, panel)| {
                    (*watcher == watch).then(|| forge_top::Document::Change(panel.clone()))
                })
            });
        if answer.is_some() {
            self.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: watch }));
            self.oracle_settle();
            // Changes provenance may arrive from ended-row loads after the first document.
            // The restart oracle compares the settled projection, not that first empty view.
            if let Some(forge_top::Document::Changes(_)) = &answer {
                answer = self
                    .oracle_documents
                    .iter()
                    .rev()
                    .find_map(|(watcher, doc)| (*watcher == watch).then(|| doc.clone()));
            }
        }
        self.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: watch }));
        self.oracle_settle();
        self.panels.retain(|(watcher, _)| *watcher != watch);
        answer
    }

    /// One authenticated read through the root and its real store routing.
    #[must_use]
    pub fn party_read(&mut self, read: jig_domain_core::reads::Read) -> jig_domain_core::reads::Answer {
        const REPLY: Token = Token::new(0x4e31);
        self.reads.clear();
        self.send(engine::Event::Party(engine::PartyInput::Read {
            reply_to: ReplyTo::new(REPLY),
            sign_in: self.signed_in.expect("reader session"),
            read: Box::new(read),
        }));
        for _ in 0..STEPS {
            if let Some(index) = self.reads.iter().position(|(reply, _)| *reply == ReplyTo::new(REPLY)) {
                return self.reads.remove(index).1;
            }
            self.tick();
        }
        panic!("party read did not finish");
    }

    /// Approve the change's current owner ask as the signed-in project owner.
    pub fn approve_temper_dir(&mut self, change: u64) {
        use jig_domain_contract::ops::Op;
        let ask = (0..STEPS)
            .find_map(|_| {
                self.tick();
                self.store.change(change)?.owner_ask
            })
            .unwrap_or_else(|| panic!("no owner ask for T{change}: {:?}", self.store.change(change)));
        let Some(row) = self.store.change(change) else { panic!("change T{change}") };
        assert_eq!(row.change.last_head, Some(ask.head));
        let project = jig_domain_core::test_access::core(self.root.test_engine())
            .tasks
            .task(change)
            .expect("live change task")
            .project;
        self.owner_ask_act(
            project,
            ask.task,
            Op::TakePerson { task: ask.task },
            &people::Outcome::PersonTaken { task: ask.task },
            1,
        );
        let jig_domain_core::reads::Answer::Document(document) =
            self.party_read(jig_domain_core::reads::Read::Task { task: ask.task })
        else {
            panic!("no task page for the owner's ask T{}", ask.task)
        };
        let documents::Document::Task(page) = *document else { panic!("expected a task page") };
        assert_eq!(page.requester, tasks::Party::Task(change));
        let documents::ContractLine::Approval { state, .. } = page.contract else {
            panic!("expected an approval contract")
        };
        let revision = page.person_revision.expect("the taken ask's answer revision");
        self.owner_ask_act(
            project,
            ask.task,
            Op::AnswerPerson {
                task: ask.task,
                revision,
                result: people::PersonResult::Approved { state, words: None },
            },
            &people::Outcome::PersonAnswered { task: ask.task },
            2,
        );
    }

    fn owner_ask_act(
        &mut self,
        project: u32,
        task: u64,
        op: jig_domain_contract::ops::Op,
        expected: &people::Outcome,
        tag: u64,
    ) {
        use jig_domain_contract::ops::{Act, Actor};
        let before = self.web_replies.len();
        let key = (u128::from(task) << 64 | u128::from(tag)).to_be_bytes();
        self.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(task)),
                    sign_in: self.signed_in.expect("owner signed in"),
                    key,
                },
                people::ApplicationScope::Project(project),
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..STEPS {
            self.tick();
            if self.web_replies[before..]
                .iter()
                .any(|reply| matches!(reply, people::Reply::Outcome(outcome) if outcome == expected))
            {
                return;
            }
        }
        panic!("owner act on T{task} did not yield {expected:?}: {:?}", &self.web_replies[before..]);
    }

    /// Join the copy record through the same authenticated read as ctl's task details.
    pub fn party_copy(&mut self, project: u32, task: u64) -> Option<Box<forge_top::CopyView>> {
        const REPLY: Token = Token::new(0x4e32);
        self.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: ReplyTo::new(REPLY),
            sign_in: self.signed_in.expect("reader session"),
            scope: people::ApplicationScope::Project(project),
            query: engine::ForgeRead::Copy { task },
        }));
        for _ in 0..STEPS {
            if let Some(index) = self.copy_reads.iter().position(|(found, _)| *found == ReplyTo::new(REPLY)) {
                return self.copy_reads.remove(index).1;
            }
            self.tick();
        }
        panic!("copy read did not finish");
    }

    /// The task details join through the same authenticated route as ctl.
    pub fn party_task_details(&mut self, project: u32, task: u64) -> engine::ForgeReadAnswer {
        const REPLY: ReplyTo = ReplyTo::new(Token::new(0x4e33));
        self.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: REPLY,
            sign_in: self.signed_in.expect("reader session"),
            scope: people::ApplicationScope::Project(project),
            query: engine::ForgeRead::Documents { task, query: engine::DocumentsRead::TaskDetails },
        }));
        for _ in 0..STEPS {
            if let Some(index) = self.documents_reads.iter().position(|(found, _)| *found == REPLY) {
                return self.documents_reads.remove(index).1;
            }
            self.tick();
        }
        panic!("task details read did not finish");
    }

    /// Inspect the transport evidence under the same party read caps, also for live tasks.
    #[must_use]
    pub fn party_load(
        &mut self,
        party: u64,
        scope: jig_domain_core::reads::Scope,
        after: Option<jig_domain_core::reads::Position>,
    ) -> engine_store::Answer {
        self.store.read(Box::new(jig_domain_core::reads::Range {
            party,
            scope,
            after,
            backwards: false,
            rows: self.env.limits.documents.rows,
            bytes: self.env.limits.loads.read_bytes,
        }))
    }

    pub(super) fn stored_read(&mut self, request: engine::Request) -> Option<engine::Request> {
        match request {
            engine::Request::Store(engine::StoreRequest::PartRead { waiter, range }) => {
                let result = self.store.read(range);
                self.store_answer(engine::StoreInput::PartLoaded { waiter, result }, false);
            }
            engine::Request::Store(engine::StoreRequest::Engine(
                load @ engine_store::Out::Load { range: engine_store::Range::Window { .. }, .. },
            )) => self.store.queue_engine_load(load),
            engine::Request::Store(engine::StoreRequest::Engine(
                load @ engine_store::Out::Load { range: engine_store::Range::Notes(_), .. },
            )) if !self.defer_note_answers => self.store.queue_engine_load(load),
            engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load { load, range })) => {
                let defer = matches!(range, engine_store::Range::Notes(_));
                let result = self.store.load_result(load, range);
                self.store_answer(engine::StoreInput::Engine(engine_store::In::Loaded { load, result }), defer);
            }
            other => return Some(other),
        }
        None
    }

    fn store_answer(&mut self, answer: engine::StoreInput, defer: bool) {
        let event = engine::Event::Store(answer);
        // A completion on the immediate path cannot pass an earlier queued answer.
        if defer
            || self.events.iter().any(|event| {
                matches!(
                    event,
                    engine::Event::Store(
                        engine::StoreInput::Engine(_)
                            | engine::StoreInput::PartLoaded { .. }
                            | engine::StoreInput::Switched
                            | engine::StoreInput::Checkpointed { .. }
                            | engine::StoreInput::CheckpointRefused { .. }
                    )
                )
            })
        {
            self.events.push_back(event);
        } else {
            self.immediate.push_back(event);
        }
    }
}

pub(super) fn document_limits(
    mut documents: documents::DocumentLimits,
    limits: &engine::Limits,
) -> documents::DocumentLimits {
    // jig-protocol-config's overrides::read derives this after all name overrides.
    documents.segments = limits.authority.segments.max(limits.tasks.hold_segments).max(limits.tasks.authority_segments);
    documents.grants = limits.authority.grants.max(limits.tasks.authority_grants);
    documents.executors = limits.authority.executors.max(limits.tasks.executor_kinds);
    documents.implications = limits.authority.implications;
    documents
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

#[must_use]
pub fn failed_ci_with_delayed_brief() -> (World, u64, u64) {
    let (mut world, chat, producer, branch) = change_world(false, 0, None);
    assert!(matches!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() })),
        raw::Answer::Branch(raw::Created::Created)
    ));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"first", 1)
        .expect("producer pushed its branch");
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: head,
            context: Box::from(&b"build"[..]),
            state: raw::Check::Failed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    world.slow_brief_reads = true;
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: temper_engine_domain_forge::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: Box::from(&b"pushed"[..]),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    (world, chat.task, producer.task)
}

/// The stock box limits, with the worlds' typed gather allowance.
#[must_use]
pub fn box_limits() -> engine::Limits {
    let (jig, temper) = box_profiles();
    temper_engine_service_vocabulary::limits::engine(&jig, &temper).expect("coherent box limits")
}

/// The store join allowance from the same stock resolution as `box_limits`.
#[must_use]
pub fn box_joins() -> u32 {
    box_profiles().0.store.joins
}

fn box_profiles() -> (jig_protocol_config::Limits, temper_engine_service_vocabulary::limits::Limits) {
    // A story shares the stock resolution for its defaults, root limits and store joins.
    static PROFILES: std::sync::OnceLock<(
        jig_protocol_config::Limits,
        temper_engine_service_vocabulary::limits::Limits,
    )> = std::sync::OnceLock::new();
    *PROFILES.get_or_init(read_box_profiles)
}

fn read_box_profiles() -> (jig_protocol_config::Limits, temper_engine_service_vocabulary::limits::Limits) {
    let stock = temper_engine_service_vocabulary::limits::stock();
    let (jig, mut own) = temper_engine_service_vocabulary::limits::base(
        stock.live_goals,
        stock.tool_payload,
        temper_service_core::derived::STOCK,
    )
    .expect("derived stock box limits");
    // The deadline stories advance their clock by this typed gather allowance.
    own.root.brief.gather = Duration::from_secs(30);
    (jig, own)
}

#[cfg(test)]
mod tests;
