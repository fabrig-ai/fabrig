use jig_domain_contract as contract;
use skein_world::{
    faults::FaultLedger,
    streams::{Stream, Streams},
};
mod blame;
mod bounds;
mod interleaving;
mod ledger;
mod sweeps;
use crate::translate;
use jig_conformance::store_check::StoreChecks;
use skein_fake_forge_domain::{self as forge, api as raw};
use skein_lib::{Duration, Env, List, Map, Queue, ReplyTo, Time, Token, Wall};
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain_forge::{self as top, history as history_rows};

pub const REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };
const LANDING_FILE: &[u8] = b".temper/landing.toml";
// An unmatched rule leaves the procedure's CI and update defaults alone,
// without the stock project's blocking gate (domain/forge/change/gates.md, 3).
const NEUTRAL_LANDING: &[u8] = b"\
[[rules]]\n\
pattern={segments=['branch'],last='exact',value='fixture-unused'}\n\
enforce=false\nci=false\nup_to_date=false\n";
const CLIENT: skein_forge_client::Limits = skein_forge_client::Limits {
    pending: 4,
    calls: 2,
    rate: 100,
    reserve: 0,
    window: Duration::from_secs(10),
    op_bytes: 512,
    answer_bytes: 4096,
    rows: 8,
    inbox: 16,
    read_attempts: 3,
    backoff: Duration::from_secs(1),
    backoff_max: Duration::from_secs(4),
    entries: 8,
    write_attempts: 3,
    lifetime: Duration::from_secs(10),
    clock_margin: Duration::from_secs(1),
    resources: 8,
    repositories: 2,
    poll: Duration::from_secs(5),
    poll_max: Duration::from_secs(30),
    hinted: Duration::from_secs(1),
    slow: Duration::from_secs(40),
    settle: Duration::from_secs(30),
    fallback: Duration::ZERO,
    facts: 16,
};
pub const LIMITS: top::Limits = top::Limits {
    forges: 4,
    repositories: 2,
    tasks: 8,
    holds: 8,
    branch_reds: 64,
    red_key_bytes: 256,
    subscriptions: 8,
    entries: 8,
    named_calls: 16,
    changes: 8,
    issues: 8,
    resources_per_task: 4,
    hook_timeout_max_ms: top::Limits::STOCK_HOOK_TIMEOUT_MAX_MS,
    live_copies_per_person: top::settings::LIVE_COPIES_PER_PERSON_DEFAULT,
    role_budget: 10_000,
    paths_per_subscription: 4,
    authority_segments: 8,
    authority_segment_bytes: 64,
    name_bytes: 128,
    output: 80,
    facts: 16,
    adoptions: 2,
    makings: 2,
    applications: 4,
    bindings: 4,
    collaborators: 8,
    landings: 8,
    landing_members: 3,
    rerun_processes: 4,
    landings_kept: 16,
    landings_pending: 64,
    changes_rows: 32,
    changes_landed: 8,
    changes_landed_default: 256,
    gates: 2,
    receipts_per_gate: 4,
    ignored_paths: 4,
    key_entries: 16,
    key_path_bytes: 1024,
    trees_in_flight: 2,
    tiers: temper_engine_domain_forge::TierLimits { tiers: 2, failing_tests: 16, test_id_bytes: 256 },
    judge_projects: 2,
    decided_per_project: 64,
    history_days: 14,
    history_events: 131_072,
    chat_file_bytes: 196_608,
    chat_waiting_files: 2,
    chat_waiting_bytes: 327_680,
    chat_incoming_seconds: 30,
    chat_hand_files: 2,
    chat_hand_bytes: 327_680,
    chat_kept_files: 3,
    chat_kept_bytes: 458_752,
    findings_per_project: 256,
    judge_criteria: 8,
    landing_rules: 4,
    follows: 2,
    dependencies: 4,
    follow_paths: 8,
    follow_queue: 16,
    follow_merge: 8,
    follow_commits: 8,
    follow_files: 32,
    follow_message_bytes: 512,
    follow_skips: 8,
    follow_reason_bytes: 256,
    tree_reads: 2_048,
    tree_bytes: 8_388_608,
    roles: 4,
    setting_proposals: 4,
    setting_history: 4,
    brief_sections: 32,
    brief_bytes: 4096,
    client: CLIENT,
    issue_policy: temper_engine_domain_forge_issues::Limits {
        plan_items: 8,
        milestones: 8,
        title_bytes: 128,
        body_bytes: 512,
        comment_bytes: 256,
        interval: Duration::from_secs(5),
    },
    waits: top::STANDALONE_WAIT_FIGURES,
    change_policy: temper_engine_domain_forge_change::Limits {
        reruns: 1,
        repairs: 3,
        resolutions: 3,
        updates: 3,
        questions: 4,
        tasks: 6,
        stall: Duration::from_secs(30),
        unknown_grace: Duration::from_secs(30),
        runner_wait: Duration::from_secs(240),
        gates: 8,
        clean_heads: 8,
    },
    queue_window: Duration::from_secs(30),
    sitting: temper_engine_domain_forge::SITTING,
};

#[derive(Debug)]
struct Pending {
    repository: Box<[u8]>,
    client: Token,
    op: skein_forge::api::Op,
    generation: u64,
}

mod check_record_open;
mod follows;
#[path = "world/history.rs"]
mod history_reads;
#[path = "world/restarts.rs"]
pub mod restarts;
mod store_check;
mod tasks;
pub use waits::check_wait_report;
mod waits;

struct InitialHome {
    landing_file: bool,
    head_checks: Option<raw::Checks>,
}

impl InitialHome {
    const NO_FILE: Self = Self { landing_file: false, head_checks: None };
}

impl Default for InitialHome {
    fn default() -> Self {
        Self { landing_file: true, head_checks: None }
    }
}

fn landing_file() -> Box<[raw::File]> {
    Box::new([raw::File { path: LANDING_FILE.into(), content: NEUTRAL_LANDING.into() }])
}

type BranchReply = Result<skein_forge::api::Commit, skein_forge::api::Error>;

struct ReadScript {
    branch_read: Option<(Box<[u8]>, BranchReply)>,
    ancestry: Option<Result<skein_forge::api::Answer, skein_forge::api::Error>>,
    comparisons_too_large: bool,
    files_excess: Option<skein_forge::api::Excess>,
    files_page: Option<u32>,
    artifact: Option<ArtifactScript>,
}

struct ArtifactScript {
    bytes: Box<[u8]>,
    held: Option<Vec<(u64, top::Event)>>,
}

/// Scripted root and forge protocol surrounding the connector top.
/// Its landing checks account for the first fresh step and the root's closing
/// (temper/docs/design/domain/landing-liveness.md, 6.1 and 3.2).
#[expect(clippy::struct_excessive_bools, reason = "independent world faults include held history loads")]
pub struct World {
    pub(crate) top: top::Domain,
    env: Env<top::Limits>,
    forge: forge::Domain,
    forge_env: Env<forge::Config>,
    to_forge: Queue<forge::Event>,
    forge_out: Queue<forge::Request>,
    to_top: Queue<(u64, top::Event)>,
    top_out: Queue<top::Request>,
    pending: Map<Token, Pending>,
    stored: Map<top::Key, top::Stored>,
    tasks: jig_domain_tasks::Domain,
    store_checks: StoreChecks,
    kept_store: Option<store_check::Kept>,
    store_finished: bool,
    commits: u64,
    fixture_base: u64,
    // Index coordinates keep number/project order; reads still observe event erasure and replacement.
    history_by_change: BTreeMap<u64, BTreeSet<(u64, u32)>>,
    history_loads: Vec<(top::HistoryRange, Option<top::Key>, u32)>,
    history_page_rows: u32,
    history_hold: bool,
    history_held: Vec<(u64, top::Event)>,
    seen: List<top::Request>,
    observe_entry_saves: bool,
    write_records: Option<Vec<top::Request>>,
    observe_waits: bool,
    queue_count_project: Option<u32>,
    wait_reports: BTreeMap<u64, waits::KeptReport>,
    wait_outcomes_withheld: bool,
    serial: u64,
    generation: u64,
    seed: u64,
    iteration: u64,
    finding: Option<String>,
    // Output accepted by the scripted root, not yet answered with that task's next step.
    owed: BTreeSet<u64>,
    // A wake owes a step; a scripted answer to a Wait or Prepare decision does not.
    landing_steps: BTreeSet<u64>,
    // An End verdict owes a cancellation, not another step.
    landing_cancels: BTreeSet<u64>,
    engine_seed: u64,
    ledger: FaultLedger,
    blame: Option<blame::Blame>,
    sweep_faults: sweeps::Faults,
    lagging: Option<interleaving::Lagging>,
    after_write: Option<interleaving::AfterWrite>,
    writer: Option<skein_forge_client::Writer>,
    writer_saves: u32,
    writes: u32,
    lose_writes: bool,
    timeout_merges: u32,
    timeout_next_write: bool,
    dispatch_latency: Option<Duration>,
    lose_rerun_answer: bool,
    unavailable: Option<(Wall, Wall)>,
    restart_scripts: Option<restarts::Scripts>,
    settled_generation: Option<(u64, Time)>,
    dropped_answers: u32,
    calls: u32,
    call_ops: Vec<skein_forge::api::Op>,
    hints: Vec<skein_forge::api::Hint>,
    signatures: bool,
    pull_snapshot: Option<skein_forge::api::Pull>,
    held_compares: Option<Vec<(u64, top::Event)>>,
    read_script: ReadScript,
    landing_policy: temper_engine_domain_forge_landing::Project,
    landing_batch: u16,
    landing_config: Option<(u32, temper_engine_domain_forge_change::Way, Box<[top::RepositoryGates]>)>,
}

impl World {
    #[must_use]
    pub fn tiered(seed: u64, workflow: raw::Workflow) -> World {
        Self::configured(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            6,
            false,
            Some(workflow),
        )
    }
    #[must_use]
    pub fn turn() -> World {
        Self::configured(
            11,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            8,
            true,
            None,
        )
    }
    #[must_use]
    pub fn trains() -> World {
        Self::configured(
            11,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            8,
            true,
            None,
        )
    }
    #[must_use]
    pub fn batch_turn(seed: u64, workflow: Option<raw::Workflow>) -> World {
        let mut config = fake_config();
        config.limits.files = 8;
        Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            12,
            true,
            workflow.map(|workflow| Box::<[raw::Workflow]>::from([workflow])),
            config,
            None,
            4,
            None,
            None,
            InitialHome::default(),
        )
    }
    /// Three simultaneous trains, with one spare branch per prepared member.
    #[must_use]
    pub fn parallel_trains() -> World {
        let mut config = fake_config();
        config.limits.files = 8;
        config.limits.statuses = 8;
        let mut world = Self::configured_repositories(
            13,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            12,
            true,
            None,
            config,
            None,
            4,
            None,
            None,
            InitialHome::default(),
        );
        world.env.limits.landings = 3;
        world.restart();
        world
    }
    /// The search's five-unit example retains the initial and probe statuses together.
    #[must_use]
    pub fn search_turn(seed: u64, workflow: raw::Workflow) -> World {
        Self::search_workflows(seed, Box::new([workflow]))
    }
    #[must_use]
    pub fn search_workflows(seed: u64, workflows: Box<[raw::Workflow]>) -> World {
        let mut config = fake_config();
        config.limits.files = 8;
        config.limits.statuses = 16;
        Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            12,
            true,
            Some(workflows),
            config,
            None,
            5,
            None,
            None,
            InitialHome::default(),
        )
    }
    /// Enable the owned repository's manual-merge detection for a turn.
    pub fn detect_manual_merges(&mut self) {
        forge::manual_merges(
            &mut self.forge,
            b"org/repo",
            raw::ManualMerges { allow_manual_merge: true, autodetect_manual_merge: true },
        );
    }
    pub fn project_landing(
        &mut self,
        project: u32,
        way: temper_engine_domain_forge_change::Way,
        gates: Box<[top::RepositoryGates]>,
    ) -> bool {
        let accepted = configure_landing(&mut self.top, project, way, gates.clone(), self.landing_policy);
        if accepted {
            self.landing_config = Some((project, way, gates));
            top::resume(&mut self.top, &self.env, &mut self.top_out);
            self.take_top();
        }
        accepted
    }
    pub fn batch(&mut self, batch: u16) {
        let project = self.landing_config.as_ref().expect("landing configured").0;
        assert!(self.top.project_batch(project, batch));
        self.landing_batch = batch;
    }
    pub fn gate_policy(&mut self, settings: temper_engine_domain_forge_landing::Project) {
        self.landing_policy = settings;
        let (project, way, gates) = self.landing_config.clone().expect("landing configured");
        assert!(self.project_landing(project, way, gates));
    }
    pub fn runner_labels(&mut self, labels: Option<Box<[Box<[u8]>]>>) {
        self.forge_env.limits.runner_labels = labels;
    }
    /// Reopen the connector with a smaller forge dispatch entrance.
    pub fn dispatch_room(&mut self, bytes: u32) {
        self.env.limits.client.op_bytes = bytes;
        self.restart();
    }
    pub fn runner_setup_faults(&mut self, faults: u32) {
        self.forge_env.limits.setup_faults = faults;
    }
    #[must_use]
    pub fn hold(&self, name: &top::Name) -> Option<&top::Hold> {
        self.top.hold(name)
    }
    #[must_use]
    pub fn unit_words(&self, changes: &[u64]) -> Box<[u8]> {
        self.top.unit_words(changes)
    }
    #[must_use]
    pub fn first_waiting_change(&self) -> Option<u64> {
        self.top.first_waiting(REPO, b"main", &[], self.env.wall)
    }
    #[must_use]
    pub fn judge_landing_evidence(&self, task: u64, evidence: &top::ChangeEvidence) -> Option<top::JudgeVerdict> {
        self.top.judge_landing(self.landing(task).landing.project, 5, 0, task, evidence.head?, evidence, (&[], None))
    }
    #[must_use]
    pub fn has_receipt_at(&self, candidate: skein_forge::api::Commit) -> bool {
        self.stored
            .iter()
            .any(|(_, row)| matches!(row, top::Stored::Receipt { receipt, .. } if receipt.candidate == candidate))
    }
    #[must_use]
    pub fn landing_news_words(&self, task: u64, member: u16, step: top::LandingNews) -> Option<(u64, Box<[u8]>)> {
        self.top.landing_news_words(task, member, step)
    }
    #[must_use]
    pub fn landing_member_leave_words(&self, task: u64, member: u16) -> Option<Box<[u8]>> {
        self.top.landing_leave_words(task, member)
    }
    #[must_use]
    pub fn landing_leave_words(&self, task: u64) -> Option<Box<[u8]>> {
        self.top.landing_leave_words(task, 0)
    }
    #[must_use]
    pub fn change(&self, task: u64) -> &top::ChangeRow {
        self.top.change(task).expect("fixture change")
    }
    #[must_use]
    pub fn landing_of(&self, change: u64) -> Option<u64> {
        self.top.landing_of(change)
    }
    /// The whole document requested by the root for this watch subject.
    #[must_use]
    pub fn document(&self, project: u32, subject: u64) -> Option<top::Document> {
        self.top.document(
            subject,
            jig_domain_people::ApplicationScope::Project(project),
            0,
            self.env.wall,
            &self.env.limits,
        )
    }
    #[must_use]
    pub fn landing_hold_words(&self, task: u64) -> Option<Box<[u8]>> {
        self.top.landing_hold_words(task)
    }
    #[must_use]
    pub fn change_panel(&self, task: u64, project: u32) -> Option<top::Panel> {
        self.top.panel(task, jig_domain_people::ApplicationScope::Project(project), self.env.wall, &self.env.limits)
    }

    #[must_use]
    pub fn landing(&self, task: u64) -> &top::LandingRow {
        self.top.landing(task).expect("fixture landing")
    }
    #[must_use]
    pub fn inspect(&self, read: &raw::Read) -> raw::Answer {
        self.forge.inspect(&self.forge_env.limits, b"org/repo", read).expect("fixture read")
    }
    #[must_use]
    pub fn new(seed: u64) -> World {
        Self::with_facts(seed, LIMITS.facts)
    }

    /// A home without method files, for stories that isolate calls unrelated to landing policy.
    #[must_use]
    pub fn without_landing_file(seed: u64) -> World {
        Self::ordinary(seed, LIMITS.facts, InitialHome::NO_FILE)
    }

    #[must_use]
    pub fn with_facts(seed: u64, facts: u32) -> World {
        Self::ordinary(seed, facts, InitialHome::default())
    }

    fn ordinary(seed: u64, facts: u32, home: InitialHome) -> World {
        Self::configured_repositories(
            seed,
            facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            4,
            false,
            None,
            fake_config(),
            None,
            LIMITS.landing_members,
            None,
            None,
            home,
        )
    }

    #[must_use]
    pub fn workspace_item(&self, seed: top::items::Seed) -> Option<top::items::Item> {
        self.top.workspace_item(seed)
    }
    pub fn pull_brief(&mut self, task: u64, head: skein_forge::api::Commit) -> Box<[u8]> {
        let row = self.top.change(task).expect("change");
        let section = Token::new(901);
        let (number, _, _, _) = row.review_target().expect("review target");
        self.event(top::Event::PlanBrief {
            section,
            partner: None,
            source: top::BriefSource::Pull {
                item: top::BriefItem { repository: row.repository.repository, number },
                head: top::BriefCommit(head),
            },
        });
        self.event(top::Event::GatherPlanned {
            task,
            section,
            parts: 2,
            bytes: 2048,
            ci_budget: 2048,
            deadline: self.env.now.saturating_add(Duration::from_secs(30)),
        });
        self.run_for(1);
        self.top.take_brief(section).expect("gathered pull brief")
    }
    /// Gather the repair's pinned CI section through the forge client.
    pub fn ci_brief(&mut self, task: u64, head: skein_forge::api::Commit) -> Box<[u8]> {
        let row = self.top.change(task).expect("change");
        let section = Token::new(900);
        self.event(top::Event::PlanBrief {
            section,
            partner: None,
            source: top::BriefSource::Ci {
                item: top::BriefItem { repository: row.repository.repository, number: row.pull.expect("pull") },
                head: top::BriefCommit(head),
            },
        });
        self.event(top::Event::GatherPlanned {
            task,
            section,
            parts: 2,
            bytes: 2048,
            ci_budget: 2048,
            deadline: self.env.now.saturating_add(Duration::from_secs(30)),
        });
        self.run_for(1);
        self.top.take_brief(section).expect("gathered CI brief")
    }

    /// Script the runner's failure independently from its check's outcome.
    #[must_use]
    pub fn runner_failure(seed: u64, passes: u32, fault: raw::Failing) -> World {
        let mut world = Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            4,
            false,
            None,
            fake_config(),
            Some(passes),
            LIMITS.landing_members,
            None,
            None,
            InitialHome::default(),
        );
        forge::set_failing(&mut world.forge, b"org/repo", b"build", fault);
        world
    }

    /// The forge makes the next re-run but its transport loses the answer.
    pub fn lose_rerun_answer(&mut self) {
        self.lose_rerun_answer = true;
    }

    /// Branch rules from the independent fake, with signatures supplied by the layer.
    #[must_use]
    pub fn with_protection(seed: u64, protection: raw::Protection, signatures: bool) -> World {
        Self::configured(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            Some(protection),
            signatures,
            4,
            false,
            None,
        )
    }

    #[must_use]
    pub fn with_branches(seed: u64, branches: u32) -> World {
        Self::configured(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            branches,
            false,
            None,
        )
    }

    /// Keep client admission at eight rows while the fake can answer larger comparisons.
    #[must_use]
    pub fn with_comparison_room(seed: u64) -> World {
        Self::comparison_room(seed, InitialHome::default())
    }

    /// Isolate the goal's ancestry range from the independent home method watcher.
    #[must_use]
    pub fn ancestry_only(seed: u64) -> World {
        Self::comparison_room(seed, InitialHome::NO_FILE)
    }

    fn comparison_room(seed: u64, home: InitialHome) -> World {
        let mut config = fake_config();
        config.limits.files = 20;
        config.limits.commits = 64;
        Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            6,
            false,
            None,
            config,
            None,
            LIMITS.landing_members,
            None,
            None,
            home,
        )
    }

    /// Judge head checks by a cue in the repository's checked tree.
    #[must_use]
    pub fn with_check_cue(seed: u64, cue: raw::Cue) -> World {
        Self::check_cue(seed, cue, None)
    }
    #[must_use]
    pub fn check_cue_in(streams: &Streams, cue: raw::Cue) -> World {
        Self::check_cue(streams.seed(), cue, Some(streams))
    }
    fn check_cue(seed: u64, cue: raw::Cue, streams: Option<&Streams>) -> World {
        Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            4,
            false,
            None,
            fake_config(),
            None,
            LIMITS.landing_members,
            Some(cue),
            streams,
            InitialHome::default(),
        )
    }

    /// Room for the bounded queue fuzz story's pushes and CI heads; client limits stay tiny.
    #[must_use]
    pub fn queue_steps(seed: u64) -> World {
        let mut config = fake_config();
        config.limits.files = 8;
        config.limits.commits = 128;
        config.limits.statuses = 64;
        Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            6,
            false,
            None,
            config,
            None,
            LIMITS.landing_members,
            None,
            None,
            InitialHome::default(),
        )
    }

    /// Give the fake room for a goal while independently bounding client admission.
    #[must_use]
    pub fn with_goal_room(seed: u64, rows: u32, answer_bytes: u32) -> World {
        let mut world = Self::with_comparison_room(seed);
        world.forge_env.limits.limits.files = 40;
        world.forge_env.limits.limits.content_bytes = 4096;
        world.env.limits.client.rows = rows;
        world.env.limits.client.answer_bytes = answer_bytes;
        world
    }

    /// Bound the restored outbox independently of the fake's capacity.
    #[must_use]
    pub fn with_entries(seed: u64, entries: u32) -> World {
        let mut world = Self::new(seed);
        world.limit_entries(entries);
        world
    }

    /// Rebuild a fixture with the same write limit in the connector and client.
    pub fn limit_entries(&mut self, entries: u32) {
        self.env.limits.entries = entries;
        self.env.limits.client.entries = entries;
        self.restart();
    }

    pub fn limit_landings(&mut self, landings: u32) {
        self.env.limits.landings = landings;
        self.restart();
    }

    pub fn limit_landing_members(&mut self, members: u32) {
        self.env.limits.landing_members = members;
        self.restart();
    }

    /// Include entry saves in `seen` to check their order against restart stages.
    pub fn observe_entry_saves(&mut self) {
        self.observe_entry_saves = true;
    }

    /// Include replacement wait reports in the scripted root's observations.
    pub fn observe_waits(&mut self) {
        self.observe_waits = true;
    }

    /// Put a durable record in the snapshot before the next restart.
    pub fn store_before_restart(&mut self, record: top::Stored) {
        self.store_record(record);
    }

    /// Read the full goal comparison and check the client's row and byte admission.
    #[must_use]
    pub fn comparison_fits(&self, base: u64, head: u64) -> bool {
        let read = skein_forge::api::Read::Compare { before: translate::commit(base), after: translate::commit(head) };
        let answer = self.inspect(&raw::Read::Compare { base, head, page: 1, limit: 40 });
        let answer = translate::answer_as(&skein_forge::api::Op::Read(read), answer, &self.env.limits.client, 1, false)
            .expect("comparison projection");
        skein_forge_client::measure::answer_rows(&answer, self.env.limits.client.rows)
            && skein_forge::measure::answer(&answer).expect("bounded comparison")
                <= u64::from(self.env.limits.client.answer_bytes)
    }

    /// Script `JUnit` cases in a fake report; optionally hold its reply independently of other reads.
    pub fn script_artifact(&mut self, bytes: &[u8], hold: bool) {
        self.read_script.artifact = Some(ArtifactScript { bytes: bytes.into(), held: hold.then(Vec::new) });
    }

    /// Deliver the scripted report(s) without changing the forge's other replies.
    pub fn release_artifacts(&mut self) -> usize {
        let held = self.read_script.artifact.as_mut().expect("scripted artifact").held.take().expect("held artifacts");
        let count = held.len();
        for event in held {
            self.to_top.push(event);
        }
        count
    }

    pub fn script_branch_error(&mut self, branch: &[u8], error: Option<skein_forge::api::Error>) {
        self.read_script.branch_read = error.map(|error| (branch.into(), Err(error)));
    }

    /// Keep serving an earlier branch view until the script is cleared, without changing the fake forge's ref.
    pub fn script_branch_tip(&mut self, branch: &[u8], tip: Option<u64>) {
        self.read_script.branch_read = tip.map(|tip| (branch.into(), Ok(translate::commit(tip))));
    }

    /// Script each ancestry range's terminal result until the script is cleared.
    pub fn script_ancestry(&mut self, result: Option<Result<skein_forge::api::Answer, skein_forge::api::Error>>) {
        self.read_script.ancestry = result;
    }

    /// Script a dialect's measured refusal of pull-file sides.
    pub fn reject_file_sides(&mut self, excess: skein_forge::api::Excess) {
        self.read_script.files_excess = Some(excess);
        self.read_script.files_page = None;
    }

    /// Refuse only the seeded page, allowing earlier pages to reach the fake.
    pub fn reject_file_page(&mut self, page: u32, excess: skein_forge::api::Excess) {
        self.read_script.files_excess = Some(excess);
        self.read_script.files_page = Some(page);
    }

    /// Refuse full comparisons at the protocol body bound; ancestry reads still reach the fake.
    pub fn reject_comparisons(&mut self) {
        self.read_script.comparisons_too_large = true;
    }

    pub fn preload_branches(&mut self, count: u32) {
        for number in 0..count {
            self.external(
                raw::Op::Git(raw::Git::Create {
                    branch: format!("foreign/{number}").into_bytes().into_boxed_slice(),
                    commit: 1,
                }),
                2,
            );
        }
    }

    pub fn signatures(&mut self, required: bool) {
        self.signatures = required;
    }

    #[expect(clippy::too_many_arguments, reason = "one shared fake fixture with independent scenario switches")]
    fn configured(
        seed: u64,
        facts: u32,
        hooked: bool,
        writer: Option<skein_forge_client::Writer>,
        protection: Option<raw::Protection>,
        signatures: bool,
        branches: u32,
        turn: bool,
        tier: Option<raw::Workflow>,
    ) -> World {
        Self::configured_repositories(
            seed,
            facts,
            hooked,
            writer,
            protection,
            signatures,
            branches,
            turn,
            tier.map(|workflow| Box::<[raw::Workflow]>::from([workflow])),
            fake_config(),
            None,
            LIMITS.landing_members,
            None,
            None,
            InitialHome::default(),
        )
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "the public world adds repository room to the shared scenario switches"
    )]
    #[expect(clippy::too_many_lines, reason = "one shared fixture constructs its independent bounded neighbours")]
    fn configured_repositories(
        seed: u64,
        facts: u32,
        hooked: bool,
        writer: Option<skein_forge_client::Writer>,
        protection: Option<raw::Protection>,
        signatures: bool,
        branches: u32,
        turn: bool,
        tier: Option<Box<[raw::Workflow]>>,
        config: forge::Config,
        passes: Option<u32>,
        members: u32,
        cue: Option<raw::Cue>,
        streams: Option<&Streams>,
        home: InitialHome,
    ) -> World {
        let tiered = tier.is_some();
        let limits = top::Limits {
            landings: if turn { 2 } else { LIMITS.landings },
            landing_members: members,
            facts,
            client: skein_forge_client::Limits {
                facts,
                op_bytes: if turn { 2048 } else { CLIENT.op_bytes },
                rate: if members > LIMITS.landing_members { 1000 } else { CLIENT.rate },
                ..CLIENT
            },
            ..LIMITS
        };
        let mut config = scenario_config(config, branches, turn, tiered, protection.as_ref());
        let workflows = workflows(turn, tier);
        config.limits.workflows = u32::try_from(workflows.len()).expect("workflow room");
        let forge_seed = streams.map_or(seed, |streams| streams.seed_of(Stream::Faults, "forge"));
        let engine_seed = streams.map_or(seed, |streams| streams.seed_of(Stream::Scheduling, "engine"));
        let mut fake = forge::Domain::new(&config, forge_seed);
        forge::repository(
            &mut fake,
            &config,
            raw::Setup {
                workflows,
                id: 2,
                name: Box::from(&b"org/repo"[..]),
                default: Box::from(&b"main"[..]),
                tree: if home.landing_file { landing_file() } else { Box::new([]) },
                labels: Box::new([]),
                checks: home.head_checks.unwrap_or_else(|| raw::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::new([]),
                    contexts: if turn { Box::new([]) } else { Box::new([Box::from(&b"build"[..])]) },
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes: passes.unwrap_or(1000),
                    reruns: 0,
                    cue,
                }),
                protection,
                hooked,
            },
        );
        if turn {
            forge::manual_merges(
                &mut fake,
                b"org/repo",
                raw::ManualMerges { allow_manual_merge: true, autodetect_manual_merge: true },
            );
        }
        forge::grant(&mut fake, b"org/repo", 1, raw::Permission::Admin);
        forge::grant(&mut fake, b"org/repo", 2, raw::Permission::Write);
        let top = top::Domain::new(
            &limits,
            engine_seed,
            temper_engine_domain_forge::Config {
                push: None,
                namespace: Box::from(&b"world"[..]),
                writers: writer.into_iter().collect(),
            },
            &[top::GitIdentity { forge: REPO.forge, credential: 1 }],
            &[configured_forge()],
            false,
        )
        .expect("valid connector configuration");
        let now = Time::from_nanos(100_000_000_000);
        let mut world = World {
            top,
            env: Env { now, wall: Wall::from_nanos(now.as_nanos()), limits },
            forge: fake,
            forge_env: Env { now, wall: Wall::EPOCH, limits: config },
            to_forge: Queue::with_capacity(32),
            forge_out: Queue::uncapped(),
            to_top: Queue::with_capacity(32),
            top_out: Queue::uncapped(),
            pending: Map::with_capacity(32),
            stored: Map::with_capacity(4096),
            tasks: tasks::domain(seed),
            store_checks: StoreChecks::one(seed),
            kept_store: None,
            store_finished: false,
            commits: 0,
            fixture_base: 1,
            history_by_change: BTreeMap::new(),
            history_loads: Vec::new(),
            history_page_rows: 32,
            history_hold: false,
            history_held: Vec::new(),
            seen: List::with_capacity(256),
            observe_entry_saves: false,
            write_records: None,
            observe_waits: false,
            queue_count_project: None,
            wait_reports: BTreeMap::new(),
            wait_outcomes_withheld: false,
            serial: 0,
            generation: 1,
            seed,
            iteration: 0,
            finding: None,
            owed: BTreeSet::new(),
            landing_steps: BTreeSet::new(),
            landing_cancels: BTreeSet::new(),
            engine_seed,
            ledger: FaultLedger::new(),
            blame: None,
            sweep_faults: sweeps::Faults::default(),
            lagging: None,
            after_write: None,
            writer,
            writer_saves: 0,
            writes: 0,
            lose_writes: false,
            timeout_merges: 0,
            timeout_next_write: false,
            dispatch_latency: None,
            lose_rerun_answer: false,
            unavailable: None,
            restart_scripts: None,
            settled_generation: None,
            dropped_answers: 0,
            calls: 0,
            call_ops: Vec::new(),
            hints: Vec::new(),
            signatures,
            pull_snapshot: None,
            held_compares: None,
            read_script: ReadScript {
                branch_read: None,
                ancestry: None,
                comparisons_too_large: false,
                files_excess: None,
                files_page: None,
                artifact: None,
            },
            landing_policy: temper_engine_domain_forge_landing::Project::DEFAULT,
            landing_batch: 1,
            landing_config: None,
        };
        world.top.restore_begin(world.env.wall);
        world.event(top::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        world.connected();
        world
    }

    /// The fake routing reports access again after each start
    /// (temper/docs/design/domain/forge/adoption-connection.md, 1).
    fn connected(&mut self) {
        if let Some(writer) = self.writer {
            self.event(top::Event::Connection {
                forge: writer.forge,
                state: top::Connection::Connected { id: writer.author, login: b"bot".as_slice().into() },
            });
        }
    }

    /// Construct and restart without any configured writer.
    #[must_use]
    pub fn writerless(seed: u64) -> World {
        Self::configured(seed, LIMITS.facts, false, None, None, false, 4, false, None)
    }
    /// Restore a durable tier snapshot through the connector's restart.
    pub fn restore_tier(&mut self, row: top::TierRow) {
        self.stored
            .insert(top::Key::Tier { repository: row.repository, tier: row.tier.clone() }, top::Stored::Tier(row))
            .expect("fixture tier room");
        self.restart();
    }

    /// A previously completed gate run is part of the durable restart snapshot.
    pub fn restore_receipt(&mut self, key: top::ReceiptKey, receipt: top::Receipt) {
        self.stored
            .insert(top::Key::Receipt(key.clone()), top::Stored::Receipt { key, receipt })
            .expect("fixture receipt room");
        self.restart();
    }

    /// Bound tier news and client answers independently.
    pub fn tier_log_room(&mut self, brief_bytes: u32, answer_bytes: u32) {
        self.env.limits.brief_bytes = brief_bytes;
        self.env.limits.client.answer_bytes = answer_bytes;
    }

    pub fn tier_failures(&mut self, failing_tests: u32) {
        self.env.limits.tiers.failing_tests = failing_tests;
    }
    pub fn runner_lost(&mut self, lost: u32) {
        self.forge_env.limits.lost = lost;
    }
    #[must_use]
    pub fn has_branch(&self, branch: &[u8]) -> bool {
        self.forge.branch(b"org/repo", branch).is_some()
    }
    pub fn give_writer(&mut self, writer: skein_forge_client::Writer) -> bool {
        let accepted = top::writer(&mut self.top, &self.env, writer, &mut self.top_out);
        self.take_top();
        accepted
    }
    #[must_use]
    pub fn writer_saves(&self) -> u32 {
        self.writer_saves
    }

    /// As `new`, hearing the repository's hooks.
    #[must_use]
    pub fn hooked(seed: u64) -> World {
        Self::configured(
            seed,
            LIMITS.facts,
            true,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            4,
            false,
            None,
        )
    }

    #[must_use]
    pub fn hints(&self) -> &[skein_forge::api::Hint] {
        &self.hints
    }

    #[must_use]
    pub fn wall(&self) -> Wall {
        self.env.wall
    }

    pub fn run_to(&mut self, until: Wall) {
        let end = self
            .env
            .now
            .saturating_add(Duration::from_nanos(until.as_nanos().saturating_sub(self.env.wall.as_nanos())));
        for _ in 0..20_000 {
            if !self.iterate(end) {
                return;
            }
        }
        panic!("world did not reach horizon");
    }

    pub fn issue(&mut self, body: &[u8]) -> u64 {
        let raw::Answer::Created(number) = self.external(
            raw::Op::Write(raw::Write::CreateIssue {
                title: Box::from(&b"An issue"[..]),
                body: Box::from(body),
                labels: Box::new([]),
            }),
            2,
        ) else {
            panic!("issue creation")
        };
        number
    }

    /// Read exactly the public tasks the scripted core hands to the forge.
    #[must_use]
    pub fn public(
        &self,
        project: u32,
        kind: u16,
        task: Option<u64>,
        public: &[top::PublicTask],
    ) -> Option<top::PublicMade> {
        self.top.public(
            &top::PublicAsk {
                project,
                kind,
                version: temper_client_protocol_wire::PUBLIC_VERSION,
                task,
                public,
                now: self.env.wall,
            },
            &self.env.limits,
        )
    }
    /// A turn world whose independent runner follows the supplied workflow.
    #[must_use]
    pub fn public_turn(seed: u64, workflow: raw::Workflow) -> World {
        let mut world = Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            4,
            true,
            Some(Box::new([workflow.clone()])),
            repository_config(2),
            None,
            LIMITS.landing_members,
            None,
            None,
            InitialHome::default(),
        );
        world.second_repository(Box::new([workflow]));
        world
    }
    /// Two independent repositories, without a runner workflow.
    #[must_use]
    pub fn with_second_repository(seed: u64) -> World {
        let mut world = Self::configured_repositories(
            seed,
            LIMITS.facts,
            false,
            Some(skein_forge_client::Writer { forge: REPO.forge, author: 1 }),
            None,
            false,
            4,
            false,
            None,
            repository_config(2),
            None,
            LIMITS.landing_members,
            None,
            None,
            InitialHome::default(),
        );
        world.second_repository(Box::new([]));
        world
    }

    fn second_repository(&mut self, workflows: Box<[raw::Workflow]>) {
        forge::repository(
            &mut self.forge,
            &self.forge_env.limits,
            raw::Setup {
                id: 3,
                name: Box::from(b"org/second".as_slice()),
                default: Box::from(b"main".as_slice()),
                tree: Box::new([]),
                labels: Box::new([]),
                workflows,
                protection: None,
                hooked: false,
                checks: raw::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::new([]),
                    contexts: Box::new([]),
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes: 1000,
                    reruns: 0,
                    cue: None,
                },
            },
        );
        forge::manual_merges(
            &mut self.forge,
            b"org/second",
            raw::ManualMerges { allow_manual_merge: true, autodetect_manual_merge: true },
        );
        forge::grant(&mut self.forge, b"org/second", 1, raw::Permission::Admin);
        forge::grant(&mut self.forge, b"org/second", 2, raw::Permission::Write);
    }

    /// Adopt and push a change branch in the independent second repository.
    pub fn produce_second(&mut self, branch: &[u8]) {
        self.event(top::Event::Application {
            role: None,
            carried: None,
            request: Token::new(101),
            token: Token::new(101),
            retention: Duration::from_secs(60),
            ask: top::Ask::Adopt(top::Adoption {
                project: 5,
                home: false,
                forge: REPO.forge,
                host: Box::from(b"forge.example".as_slice()),
                owner: Box::from(b"org".as_slice()),
                name: Box::from(b"second".as_slice()),
                prefix: Box::from(b"temper/".as_slice()),
                role: top::Role::Owned,
                landing: Box::from(b"main".as_slice()),
                ci: true,
                checks: Box::new([]),
            }),
        });
        self.run_for(1);
        let main = self.forge.branch(b"org/second", b"main").expect("second main");
        self.external_repository(
            b"org/second",
            raw::Op::Git(raw::Git::Create { branch: Box::from(branch), commit: main }),
            2,
        );
        forge::advance(&mut self.forge, &self.forge_env, b"org/second", branch, b"file", b"change", 1)
            .expect("second change");
    }

    /// Prepare a second member through the independent repository's git and pull API.
    pub fn public_second(&mut self, task: u64, branch: &[u8]) {
        self.produce_second(branch);
        let raw::Answer::Created(pull) = self.external_repository(
            b"org/second",
            raw::Op::Write(raw::Write::OpenPull {
                opens_empty: false,
                title: Box::from(b"secret-public-title".as_slice()),
                body: Box::from(b"secret-public-body".as_slice()),
                head: Box::from(branch),
                base: Box::from(b"main".as_slice()),
            }),
            1,
        ) else {
            panic!("second pull")
        };
        let head = translate::commit(self.forge.branch(b"org/second", branch).expect("second head"));
        let mut row = crate::changes::change_row();
        row.task = task;
        row.change.task = task;
        row.repository.repository = 3;
        row.branch = Box::from(branch);
        row.pull = Some(pull);
        row.change.last_head = Some(head);
        row.change.state = temper_engine_domain_forge_change::State::Ready { head, ready_since: self.env.wall };
        row.change.way = temper_engine_domain_forge_change::Way::Turn;
        crate::public::mark(&mut row);
        self.event(top::Event::Change { row });
    }
    pub fn check_pull(&mut self, number: u64, span: Duration) {
        forge::check(&mut self.forge, &self.forge_env, b"org/repo", number, span);
    }

    fn hear(&mut self, hook: &forge::Request) {
        let repository = match hook {
            forge::Request::Hook { repository, .. } if repository.as_ref() == b"org/second" => {
                skein_forge::api::Repository { forge: REPO.forge, repository: 3 }
            }
            forge::Request::Hook { .. } | forge::Request::Reply { .. } => REPO,
        };
        if let Some(hint) = translate::hint(repository, hook) {
            self.to_top.push((self.generation, top::Event::Hint { hint: hint.clone() }));
            self.hints.push(hint);
        }
    }

    pub fn event(&mut self, event: top::Event) {
        self.handed_tasks(&event);
        match &event {
            top::Event::Settle => self.wait_outcomes_withheld = true,
            top::Event::StepChange { task, .. } | top::Event::StepLanding { task, .. } => {
                self.owed.remove(task);
                self.landing_steps.remove(task);
                self.landing_cancels.remove(task);
            }
            top::Event::SettleEffects { task, .. } => {
                self.landing_cancels.remove(task);
            }
            top::Event::Change { row } => {
                self.owed.insert(row.task);
            }
            top::Event::Landing { row } => {
                self.owed.insert(row.landing.task);
                self.landing_steps.insert(row.landing.task);
            }
            top::Event::Restore { record } => {
                self.changing_synthetic_entry(record);
                if let top::Stored::Landing(row) = record {
                    self.landing_steps.insert(row.landing.task);
                }
                let task = Self::restored_task(record);
                if let Some(task) = task {
                    self.owed.insert(task);
                }
            }
            _ => {}
        }
        self.observe_blame_event(&event);
        top::step(&mut self.top, &self.env, event, &mut self.top_out);
        self.take_top();
        self.top.reclaim();
    }

    /// Set the project rule for a landing branch in the home's method file.
    pub fn landing_ci(&mut self, branch: &[u8], required: bool) {
        self.landing_requirements(branch, required, false);
    }

    pub fn landing_requirements(&mut self, branch: &[u8], ci: bool, up_to_date: bool) {
        let branch = std::str::from_utf8(branch).expect("landing rule branch is UTF-8");
        let file = format!(
            "[[rules]]\n\
             pattern={{segments=['forge','forge.example','org','repo','branch'],last='exact',value={branch:?}}}\n\
             enforce=true\nci={ci}\nup_to_date={up_to_date}\n"
        );
        self.set_landing_file(file.as_bytes());
    }

    /// Advance the home and let the connector take the landed method revision.
    pub fn set_landing_file(&mut self, file: &[u8]) {
        // The entire method file must fit in the fake's later merge trees too.
        let content_bytes = &mut self.forge_env.limits.limits.content_bytes;
        *content_bytes = (*content_bytes).max(u32::try_from(file.len()).expect("fixture file fits"));
        let before = self.branch(b"main");
        self.push_file(b"main", LANDING_FILE, file);
        let tip = self.branch(b"main");
        if self.fixture_base == before {
            self.fixture_base = tip;
        }
        let commit = translate::commit(tip);
        let end = self.env.now.saturating_add(self.env.limits.client.slow);
        for _ in 0..20_000 {
            if self.top.file_landing_rules(5).is_some_and(|(_, taken)| taken == commit) {
                return;
            }
            if !self.iterate(end) {
                break;
            }
        }
        panic!("home did not take the landing rule: {:?}", self.top.temper_revision(5));
    }

    /// Keep the scripted root's mapped reviews before it sends `ReviewsChanged`.
    pub fn keep_review_facts(&mut self, task: u64, facts: top::ReviewFacts) -> bool {
        self.top.keep_review_facts(self.wall(), task, facts)
    }

    /// Commit the forge's settings and drive the resulting live-change wakes.
    pub fn keep_settings(&mut self, revision: u64, items: &[top::settings::Asked]) {
        self.top.keep_settings(&self.env, revision, None, items, &mut self.top_out);
        top::fire(&mut self.top, &self.env, &mut self.top_out);
        self.take_top();
        self.run_for(1);
    }

    pub fn adopt(&mut self) {
        self.adopt_as(top::Role::Owned);
    }

    pub fn adopt_as(&mut self, role: top::Role) {
        self.event(top::Event::Application {
            role: None,
            carried: None,
            request: Token::new(100),
            token: Token::new(100),
            retention: Duration::from_secs(60),
            ask: top::Ask::Adopt(top::Adoption {
                project: 5,
                home: role != top::Role::Context,
                forge: REPO.forge,
                host: Box::from(&b"forge.example"[..]),
                owner: Box::from(&b"org"[..]),
                name: Box::from(&b"repo"[..]),
                prefix: Box::from(&b"temper/"[..]),
                role,
                landing: Box::from(&b"main"[..]),
                ci: true,
                checks: Box::new([]),
            }),
        });
        self.run_for(1);
    }

    #[must_use]
    pub fn seen(&self) -> &[top::Request] {
        self.seen.as_slice()
    }
    pub fn take_seen(&mut self) -> Box<[top::Request]> {
        let taken = core::mem::replace(&mut self.seen, List::with_capacity(256));
        taken.into_boxed()
    }
    #[must_use]
    pub fn writes(&self) -> u32 {
        self.writes
    }
    #[must_use]
    pub fn calls(&self) -> u32 {
        self.calls
    }

    /// Requests sent to the independent forge, in submission order.
    pub fn take_calls(&mut self) -> Vec<skein_forge::api::Op> {
        core::mem::take(&mut self.call_ops)
    }
    /// Whether the fake still owes this generation a reply to the named operation.
    #[must_use]
    pub fn awaiting_forge_reply(&self, op: &skein_forge::api::Op) -> bool {
        self.pending.iter().any(|(_, pending)| pending.generation == self.generation && pending.op == *op)
    }
    #[must_use]
    pub fn domain(&self) -> &top::Domain {
        &self.top
    }
    #[must_use]
    pub fn finding_row(&self, project: u32, number: u32) -> &top::Finding {
        self.top.finding(project, number).expect("scenario's finding")
    }

    #[must_use]
    pub fn stored(&self) -> &Map<top::Key, top::Stored> {
        &self.stored
    }
    /// A change's indexed events across projects, in event-number order
    /// (temper/docs/design/domain/landing-history.md, 4.1).
    #[must_use]
    pub fn history(&self, change: u64) -> Vec<history_rows::Event> {
        let mut events = Vec::new();
        if let Some(indexes) = self.history_by_change.get(&change) {
            for &(number, project) in indexes {
                if let Some(top::Stored::HistoryEvent(event)) =
                    self.stored.get(&top::Key::HistoryEvent { project, number })
                {
                    events.push(event.clone());
                }
            }
        }
        events
    }

    /// A landing's indexed events across projects, in event-number order.
    #[must_use]
    pub fn landing_history(&self, landing: u64) -> Vec<history_rows::Event> {
        let mut events = Vec::new();
        for (_, record) in &self.stored {
            if let top::Stored::HistoryLanding(index) = record
                && index.landing == landing
                && let Some(top::Stored::HistoryEvent(event)) =
                    self.stored.get(&top::Key::HistoryEvent { project: index.project, number: index.number })
            {
                events.push(event.clone());
            }
        }
        events.sort_by_key(|event| event.number);
        events
    }

    /// Write a fixture event through the domain and keep its store requests.
    pub fn write_event(&mut self, change: u64, step: history_rows::Step) -> Option<u64> {
        let number = self.top.write_event(self.env.wall, change, step, &mut self.top_out);
        self.take_top();
        number
    }

    /// Erase a fixture event while retaining its index rows.
    pub fn erase_history_event(&mut self, project: u32, number: u64) {
        self.erase_record(&top::Key::HistoryEvent { project, number }).expect("fixture event exists");
    }

    pub fn fallback(&mut self, interval: Duration) {
        self.env.limits.client.fallback = interval;
    }

    /// Delay only dispatch answers, so other reads can proceed while a write is in flight.
    pub fn slow_dispatches(&mut self, delay: Duration) {
        self.dispatch_latency = Some(delay);
    }

    pub fn slow_calls(&mut self, delay: Duration) {
        self.call_latencies(delay, delay);
    }

    /// Each fake call draws its latency from this seeded range.
    pub fn call_latencies(&mut self, min: Duration, max: Duration) {
        self.forge_env.limits.latency_min = min;
        self.forge_env.limits.latency_max = max;
    }

    #[must_use]
    pub fn now(&self) -> Time {
        self.env.now
    }

    /// One world step, with no time advance beyond the given horizon.
    pub fn step_until(&mut self, end: Time) -> bool {
        self.iterate(end)
    }
    /// Stop with the forge's reply still pending delivery to the connector.
    pub fn run_until_posted(&mut self) {
        let end = self.env.now.saturating_add(Duration::from_secs(5));
        for _ in 0..20_000 {
            if self.to_top.iter().any(|(_, event)| {
                matches!(
                    event,
                    top::Event::Client(skein_forge_client::Event::Answered {
                        result: Ok(skein_forge::api::Answer::Commented(_)),
                        ..
                    })
                )
            }) {
                return;
            }
            assert!(self.iterate(end), "post must reach the forge before the horizon");
        }
        panic!("post did not settle at the forge");
    }

    /// Stop before the fake processes the named read, after the connector submits it.
    pub fn run_until_read(&mut self, read: &skein_forge::api::Read) {
        let end = self.env.now.saturating_add(Duration::from_secs(5));
        for _ in 0..20_000 {
            if self.call_ops.contains(&skein_forge::api::Op::Read(read.clone())) {
                return;
            }
            assert!(self.iterate(end), "read must be submitted before the horizon");
        }
        panic!("read was not submitted");
    }

    pub fn observations(&mut self) -> Vec<forge::Observation> {
        let mut records = Vec::new();
        while let Some(record) = self.forge.pop_observation() {
            records.push(record);
        }
        assert_eq!(self.forge.observations_lost(), 0);
        records
    }

    /// A stored state that admission in the live world would not make.
    pub fn seed_landing_at_restart(&mut self, row: top::LandingRow) {
        let task = row.landing.task;
        let old = self.stored.insert(top::Key::Landing(task), top::Stored::Landing(row)).expect("room for fixture");
        assert!(old.is_none(), "one stored landing for {task}");
        self.restart();
    }

    pub fn ended_landing_fixture(&mut self, task: u64) {
        let mut row = self.landing(task).clone();
        row.landing.phase = temper_engine_domain_forge_landing::Phase::Landed;
        for member in &mut row.landing.members {
            let mut change = self.change(member.change).clone();
            let merge = change.change.last_head.expect("ready member's head");
            member.landed = Some(merge);
            member.recorded = true;
            member.told = true;
            change.change.state = temper_engine_domain_forge_change::State::Landed { merge, since: self.env.wall };
            let (_, hot) = change.split();
            self.stored
                .insert(top::Key::ChangeHot(hot.task), top::Stored::ChangeHot(Box::new(hot)))
                .expect("existing member");
        }
        self.stored.insert(top::Key::Landing(task), top::Stored::Landing(row)).expect("existing landing");
        self.restart();
    }
    fn restored_task(record: &top::Stored) -> Option<u64> {
        match record {
            top::Stored::Change(row) => Some(row.task),
            top::Stored::ChangeCold(row) => Some(row.task),
            top::Stored::ChangeHot(row) => Some(row.task),
            top::Stored::Landing(row) => Some(row.landing.task),
            _ => None,
        }
    }

    pub fn restart(&mut self) {
        self.generation += 1;
        self.wait_reports.clear();
        self.wait_outcomes_withheld = false;
        self.owed.extend(self.stored.iter().filter_map(|(_, record)| Self::restored_task(record)));
        self.landing_cancels.clear();
        self.landing_steps = self
            .stored
            .iter()
            .filter_map(|(_, record)| match record {
                top::Stored::Landing(row) => Some(row.landing.task),
                _ => None,
            })
            .collect();
        let config = self.restore_config();
        let (restored, mut output) = config.restored(&self.stored);
        self.top = restored;
        while let Some(request) = output.pop() {
            self.top_out.push(request);
        }
        self.take_top();
        self.connected();
    }

    /// The scripted root rebinds a goal hold from its restored work's parameters.
    pub fn bind_goal_base(&mut self, name: top::Name, base: top::GoalBase) {
        self.top.bind_goal_base(name, base);
    }

    /// Script a worker's pushed branch through the independent fake git.
    pub fn permission(&mut self, permission: raw::Permission) {
        forge::grant(&mut self.forge, b"org/repo", 1, permission);
    }

    pub fn produce(&mut self, branch: &[u8]) {
        self.produce_file(branch, b"file", b"change");
    }
    pub fn produce_on(&mut self, branch: &[u8], base: &[u8]) {
        self.external(raw::Op::Git(raw::Git::Create { branch: branch.into(), commit: self.branch(base) }), 2);
        self.push_file(branch, b"file", b"change");
    }
    pub fn produce_file(&mut self, branch: &[u8], path: &[u8], content: &[u8]) {
        self.external(raw::Op::Git(raw::Git::Create { branch: Box::from(branch), commit: self.fixture_base }), 2);
        self.push_file(branch, path, content);
    }
    pub fn preload_history(&mut self, count: u32) {
        for number in 0..count {
            self.external(
                raw::Op::Write(raw::Write::CreateIssue {
                    title: Box::from(&b"old"[..]),
                    body: Box::from(number.to_be_bytes()),
                    labels: Box::new([]),
                }),
                2,
            );
        }
    }
    pub fn push(&mut self, branch: &[u8], content: &[u8]) {
        self.push_file(branch, b"file", content);
    }
    /// Push a complete tree as one commit, including an unchanged tree for history bounds.
    pub fn push_tree(&mut self, branch: &[u8], files: Box<[raw::File]>) {
        let parent = self.branch(branch);
        let commit = forge::commit_tree(&mut self.forge, &self.forge_env.limits, Some(parent), None, files, b"landing")
            .expect("fixture tree fits");
        self.external(raw::Op::Git(raw::Git::Push { branch: Box::from(branch), commit, expected: Some(parent) }), 1);
        self.record_wrong_candidate(commit);
    }

    /// Replace the scenario's tree, leaving its starting landing method unchanged.
    pub fn push_tree_with_landing_file(&mut self, branch: &[u8], files: Box<[raw::File]>) {
        let files = self.keep_fixture_landing_file(self.branch(branch), files);
        self.push_tree(branch, files);
    }

    fn keep_fixture_landing_file(&self, parent: u64, files: Box<[raw::File]>) -> Box<[raw::File]> {
        let Some(content) = self.commit_file(parent, LANDING_FILE) else { return files };
        assert!(!files.iter().any(|file| file.path.as_ref() == LANDING_FILE));
        let mut files = files.into_vec();
        files.push(raw::File { path: LANDING_FILE.into(), content: content.into() });
        files.into_boxed_slice()
    }

    pub fn push_file(&mut self, branch: &[u8], path: &[u8], content: &[u8]) {
        self.push_as(branch, path, content, 1);
    }
    pub fn push_as(&mut self, branch: &[u8], path: &[u8], content: &[u8], actor: u64) {
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: self.forge_env.limits.clone() };
        forge::advance(&mut self.forge, &env, b"org/repo", branch, path, content, actor).expect("scripted push");
        self.record_wrong_candidate(self.branch(branch));
    }
    /// The scripted root admits a hosted push before giving the forge its lease.
    fn admit_attempt(&mut self, name: &top::Name, (task, attempt): (u64, u64), expected: Option<u64>, commit: u64) {
        self.top
            .admit_push(
                &self.env,
                name,
                expected.map(translate::commit),
                translate::commit(commit),
                top::Sender::Attempt { task, attempt },
                &mut self.top_out,
            )
            .expect("scripted write admitted");
        self.take_top();
    }

    #[must_use]
    pub fn commit_file(&self, commit: u64, path: &[u8]) -> Option<&[u8]> {
        for (name, contents) in &self.forge.object(commit).expect("known commit").tree {
            if name.as_ref() == path {
                return Some(contents);
            }
        }
        None
    }

    #[must_use]
    pub fn parents(&self, commit: u64) -> (Option<u64>, Option<u64>) {
        let object = self.forge.object(commit).expect("known commit");
        (object.parent, object.merge_parent)
    }

    /// Deliver a scripted job's prepared tree on the pinned branch.
    pub fn push_prepared_head(&mut self, branch: &[u8], job: u64, source: u64, base: u64) -> u64 {
        let before = self.branch(branch);
        let mut files = Vec::new();
        for (commit, plan) in [(source, false), (base, true)] {
            for (path, content) in &self.forge.object(commit).expect("pinned tree").tree {
                if (path.as_ref() == b".goal" || path.starts_with(b".goal/")) == plan {
                    files.push(raw::File { path: path.clone(), content: content.clone() });
                }
            }
        }
        let merge = (before != source).then_some(source);
        let head = forge::commit_tree(
            &mut self.forge,
            &self.forge_env.limits,
            Some(before),
            merge,
            files.into_boxed_slice(),
            b"prepared",
        )
        .expect("scripted head fits");
        self.admit_attempt(&crate::changes::branch_name(branch), (job, 1), Some(before), head);
        self.send_attempt_push(raw::Git::Push { branch: branch.into(), commit: head, expected: Some(before) });
        head
    }

    /// Admit the sealed copy/offer facts through the same decision as a worker push.
    pub fn admit_copy_push(
        &mut self,
        name: &top::Name,
        attempt: (u64, u64),
        expected: u64,
        commit: u64,
        facts: top::CopyPush,
    ) -> Option<top::OfferAdmission> {
        let answer = self
            .top
            .admit_worker_push(
                &self.env,
                name,
                Some(translate::commit(expected)),
                translate::commit(commit),
                top::Sender::Attempt { task: attempt.0, attempt: attempt.1 },
                facts,
                None,
                &mut self.top_out,
            )
            .expect("copy push admitted");
        self.take_top();
        answer
    }

    /// Unlike an outside move, this delivery belongs to a scripted attempt.
    pub fn push_attempt(
        &mut self,
        name: &top::Name,
        attempt: (u64, u64),
        branch: &[u8],
        path: &[u8],
        content: &[u8],
    ) -> skein_forge::api::Commit {
        let push = self.lease_attempt_push(name, attempt, branch, path, content);
        self.send_attempt_push(push)
    }

    /// Deliver a producer's first push through a lease on the absent branch.
    pub fn push_new_attempt(
        &mut self,
        name: &top::Name,
        attempt: (u64, u64),
        branch: &[u8],
    ) -> skein_forge::api::Commit {
        let push = self.lease_new_attempt_push(name, attempt, branch, b"main", b"file", b"change");
        self.send_attempt_push(push)
    }

    fn send_attempt_push(&mut self, push: raw::Git) -> skein_forge::api::Commit {
        let (commit, answer) = match &push {
            raw::Git::Push { commit, .. } => (*commit, raw::Answer::Pushed(raw::Pushed::Pushed)),
            raw::Git::PushNew { commit, .. } => (*commit, raw::Answer::PushNew { existing: None }),
            _ => unreachable!("a leased push"),
        };
        assert_eq!(self.external(raw::Op::Git(push), 1), answer);
        self.record_wrong_candidate(commit);
        translate::commit(commit)
    }

    /// Admit the worker's lease but let the workload choose when it reaches the forge.
    pub fn lease_attempt_push(
        &mut self,
        name: &top::Name,
        attempt: (u64, u64),
        branch: &[u8],
        path: &[u8],
        content: &[u8],
    ) -> raw::Git {
        let expected = self.branch(branch);
        let commit = self.attempt_commit(expected, path, content);
        self.admit_attempt(name, attempt, Some(expected), commit);
        raw::Git::Push { branch: branch.into(), commit, expected: Some(expected) }
    }

    /// A producer's first push leases the branch while it is absent.
    pub fn lease_new_attempt_push(
        &mut self,
        name: &top::Name,
        attempt: (u64, u64),
        branch: &[u8],
        base: &[u8],
        path: &[u8],
        content: &[u8],
    ) -> raw::Git {
        let commit = self.attempt_commit(self.branch(base), path, content);
        self.admit_attempt(name, attempt, None, commit);
        raw::Git::PushNew { branch: branch.into(), commit }
    }

    fn attempt_commit(&mut self, parent: u64, path: &[u8], content: &[u8]) -> u64 {
        let mut files: Vec<_> = self
            .forge
            .object(parent)
            .expect("branch tip")
            .tree
            .iter()
            .filter(|(key, _)| key.as_ref() != path)
            .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
            .collect();
        files.push(raw::File { path: path.into(), content: content.into() });
        forge::commit_tree(
            &mut self.forge,
            &self.forge_env.limits,
            Some(parent),
            None,
            files.into_boxed_slice(),
            b"delivery",
        )
        .expect("scripted delivery commit")
    }

    pub fn status(&mut self, branch: &[u8], check: raw::Check) {
        self.external(
            raw::Op::Write(raw::Write::Status {
                commit: self.branch(branch),
                context: Box::from(&b"build"[..]),
                state: check,
                description: Box::new([]),
                link: Box::new([]),
            }),
            1,
        );
    }
    pub fn open_pull(&mut self, head: &[u8], base: &[u8]) -> u64 {
        let raw::Answer::Created(number) = self.external(
            raw::Op::Write(raw::Write::OpenPull {
                opens_empty: false,
                title: Box::from(&b"Change"[..]),
                body: Box::from(&b"Description"[..]),
                head: Box::from(head),
                base: Box::from(base),
            }),
            2,
        ) else {
            panic!("fixture pull opened")
        };
        number
    }
    pub fn close(&mut self, number: u64) {
        self.external(raw::Op::Write(raw::Write::Close { number }), 2);
    }

    pub fn delete_branch(&mut self, branch: &[u8]) {
        self.external(raw::Op::Write(raw::Write::DeleteBranch { branch: branch.into() }), 2);
    }

    pub fn merge(&mut self, number: u64, branch: &[u8]) -> skein_forge::api::Commit {
        let head = self.branch(branch);
        let raw::Answer::Merged(merge) =
            self.external(raw::Op::Write(raw::Write::Merge { number, head, how: raw::MergeHow::Style }), 1)
        else {
            panic!("fixture pull merged")
        };
        translate::commit(merge)
    }

    /// Merge at the forge, retaining its preceding pull snapshot for the
    /// connector's next fresh-read chain, whose base read sees the merge.
    pub fn merge_before_pull_read(&mut self, number: u64) -> skein_forge::api::Commit {
        let op = skein_forge::api::Op::Read(skein_forge::api::Read::Pull { number, ci: false });
        let answer = self.external(raw::Op::Read(raw::Read::Pull { number }), 1);
        let skein_forge::api::Answer::Pull(snapshot) =
            translate::answer_as(&op, answer, &self.env.limits.client, 1, self.signatures).expect("pull projection")
        else {
            panic!("fixture pull read")
        };
        let head = self.branch(&snapshot.head);
        let raw::Answer::Merged(merge) = self.external(
            raw::Op::Write(raw::Write::Merge { number, head, how: skein_fake_forge_domain::api::MergeHow::Style }),
            1,
        ) else {
            panic!("fixture pull merged")
        };
        self.pull_snapshot = Some(snapshot);
        translate::commit(merge)
    }
    pub fn resolve(&mut self, branch: &[u8], content: &[u8]) {
        let (head, merged) = self.resolution(branch, content);
        assert_eq!(
            self.external(
                raw::Op::Git(raw::Git::Push { branch: branch.into(), commit: merged, expected: Some(head) }),
                1
            ),
            raw::Answer::Pushed(raw::Pushed::Pushed)
        );
    }

    /// A resolver delivers a merge of the branch and the base through its attempt's lease.
    pub fn resolve_attempt(
        &mut self,
        name: &top::Name,
        attempt: (u64, u64),
        branch: &[u8],
        content: &[u8],
    ) -> skein_forge::api::Commit {
        let (head, merged) = self.resolution(branch, content);
        self.admit_attempt(name, attempt, Some(head), merged);
        self.send_attempt_push(raw::Git::Push { branch: branch.into(), commit: merged, expected: Some(head) })
    }

    fn resolution(&mut self, branch: &[u8], content: &[u8]) -> (u64, u64) {
        let head = self.branch(branch);
        let base = self.branch(b"main");
        let files = self.keep_fixture_landing_file(
            base,
            Box::new([raw::File { path: Box::from(&b"file"[..]), content: Box::from(content) }]),
        );
        let merged =
            forge::merge_commit(&mut self.forge, &self.forge_env.limits, head, base, files, b"Resolve conflict")
                .expect("fixture merge commit");
        (head, merged)
    }
    /// The scripted worker delivers a clean prepare on a new landing branch.
    pub fn prepare_landing(&mut self, task: u64, squash: bool) -> u64 {
        let positions: Vec<_> = (0..self.landing(task).landing.members.len()).collect();
        self.prepare_subset(task, squash, &positions)
    }
    pub fn prepare_subset(&mut self, task: u64, squash: bool, positions: &[usize]) -> u64 {
        let base = self
            .landing(task)
            .landing
            .members
            .iter()
            .filter(|m| m.left.is_none() && m.landed.is_none())
            .find_map(|m| m.base)
            .map(translate::number)
            .expect("round base");
        self.prepare_subset_from(task, squash, positions, base)
    }

    /// Continue stacking from a prefix the scripted worker has pushed but the landing has not yet taken.
    pub fn prepare_subset_from(&mut self, task: u64, squash: bool, positions: &[usize], mut base: u64) -> u64 {
        let row = self.landing(task).clone();
        for (index, member) in row.landing.members.iter().enumerate() {
            if member.left.is_some() || member.landed.is_some() {
                continue;
            }
            if let Some(prefix) = member.candidate {
                base = translate::number(prefix);
                continue;
            }
            if !positions.contains(&index) {
                continue;
            }
            let head = translate::number(member.head.expect("round head"));
            let files = crate::landings::stack_files(&self.forge, base, head, self.forge_env.limits.limits.commits);
            let brings = row.landing.round.upstream.is_some_and(|upstream| {
                let raw::Answer::Commits { commits } =
                    self.inspect(&raw::Read::Commits { before: base, after: translate::number(upstream) })
                else {
                    panic!("upstream commits")
                };
                commits.iter().any(|commit| self.forge.is_ancestor(commit.id, head))
            });
            let squash = squash && !brings;
            let message = if squash {
                format!(
                    "candidate\n\nHead: {}",
                    String::from_utf8(top::commit_text(&translate::commit(head)).into_vec()).expect("hex")
                )
            } else {
                "Prepared merge".to_owned()
            };
            let candidate = forge::commit_tree(
                &mut self.forge,
                &self.forge_env.limits,
                Some(base),
                if squash { None } else { Some(head) },
                files,
                message.as_bytes(),
            )
            .expect("prepare commit");
            let provider = skein_forge::api::Repository {
                forge: member.repository.forge,
                repository: member.repository.repository,
            };
            let adopted = self.top.repository(provider).expect("train repository");
            let repository = [&adopted.owner[..], b"/", &adopted.name[..]].concat();
            if let Some(job) = &row.job
                && job.step.outcome.is_none()
            {
                let name = top::Name {
                    forge: provider.forge,
                    repository: provider.repository,
                    what: top::What::Branch(member.branch.split(|byte| *byte == b'/').map(Box::from).collect()),
                };
                self.admit_attempt(&name, (job.step.task, u64::from(job.step.attempt)), None, candidate);
            }
            let answer = self.external_repository(
                &repository,
                raw::Op::Git(raw::Git::PushNew { branch: member.branch.clone(), commit: candidate }),
                1,
            );
            assert!(
                matches!(answer, raw::Answer::PushNew { existing: None }),
                "seed {}: prepare member {index} onto {base} in {:?}; answer {answer:?}",
                self.seed,
                row.landing
            );
            self.record_wrong_candidate(candidate);
            base = candidate;
        }
        base
    }
    #[must_use]
    pub fn branch(&self, branch: &[u8]) -> u64 {
        self.forge.branch(b"org/repo", branch).expect("fixture branch")
    }

    pub fn external(&mut self, op: raw::Op, user: u64) -> raw::Answer {
        self.external_repository(b"org/repo", op, user)
    }
    fn external_repository(&mut self, repository: &[u8], op: raw::Op, user: u64) -> raw::Answer {
        self.external_repository_at(repository, op, user, Time::ZERO, Wall::EPOCH)
    }
    fn external_repository_at(
        &mut self,
        repository: &[u8],
        op: raw::Op,
        user: u64,
        now: Time,
        wall: Wall,
    ) -> raw::Answer {
        let mut config = self.forge_env.limits.clone();
        config.latency_min = Duration::ZERO;
        config.latency_max = Duration::ZERO;
        let env = Env { now, wall, limits: config };
        self.serial += 1;
        let token = Token::new(self.serial);
        forge::step(
            &mut self.forge,
            &env,
            forge::Event::Call { reply_to: ReplyTo::new(token), user, repository: Box::from(repository), op },
            &mut self.forge_out,
        );
        self.copy_fell();
        let mut answer = None;
        for _ in 0..8 {
            for _ in 0..self.forge_out.len() {
                match self.forge_out.pop().expect("fake output") {
                    forge::Request::Reply { result, .. } => answer = Some(result.expect("fixture succeeds")),
                    hook @ forge::Request::Hook { .. } => self.hear(&hook),
                }
            }
            if !self.forge.is_due(env.now) {
                break;
            }
            forge::fire(&mut self.forge, &env, &mut self.forge_out);
            self.copy_fell();
        }
        self.forge.reclaim();
        answer.expect("fixture answered")
    }

    pub fn run_for(&mut self, seconds: u64) {
        self.run_until(self.env.now.saturating_add(Duration::from_secs(seconds)));
    }

    /// Visit a wall deadline exactly, delivering due timers before returning.
    pub fn run_until_wall(&mut self, wall: Wall) {
        let remaining = wall.as_nanos().checked_sub(self.wall().as_nanos()).expect("future wall deadline");
        self.run_until(self.env.now.saturating_add(Duration::from_nanos(remaining)));
    }

    fn run_until(&mut self, end: Time) {
        for _ in 0..20_000 {
            if !self.iterate(end) {
                return;
            }
        }
        panic!("world did not reach horizon");
    }

    /// Give a scripted step its usual tick, then let an in-flight decision
    /// finish if the forge client's call budget put its reads into the next window.
    pub fn run_change_step(&mut self, task: u64) {
        self.run_for(1);
        let end = self.env.now.saturating_add(self.env.limits.client.window);
        for _ in 0..20_000 {
            if self.seen.iter().any(
                |request| matches!(request, top::Request::ChangeDecision { task: decided, .. } if *decided == task),
            ) {
                return;
            }
            assert!(self.iterate(end), "change {task} step made no decision before {end:?}");
        }
        panic!("change {task} step did not settle");
    }

    /// The scripted root has woken this procedure in the decision that parks or ends a member.
    pub fn wake_landing(&mut self, task: u64) {
        self.landing_steps.insert(task);
        self.owed.insert(task);
    }

    /// The adapter's frozen view, shared by the quiet-point check and its own tests.
    #[must_use]
    pub fn inspection(&self) -> skein_world::inspect::Inspection {
        let mut inspection = skein_world::inspect::Inspection::new("engine", temper_engine_inspect::KINDS);
        // A landing that decides End stays live until the root returns its closing.
        temper_engine_inspect::forge_with_due(&self.top, &mut inspection, |task| {
            self.landing_steps.contains(&task) || self.landing_cancels.contains(&task)
        });
        inspection
    }

    /// At a quiet point, compare the live index with the rows, not with stored links.
    fn check_landing_members(
        &self,
        inspection: &skein_world::inspect::Inspection,
        moment: skein_world::inspect::Moment,
    ) -> Result<(), String> {
        use temper_engine_domain_forge_landing::Phase;
        // Build the expected index from the rows in task order, once per snapshot.
        let mut oldest_by_change = BTreeMap::new();
        for (task, row) in self.top.inspection_landings() {
            if !matches!(row.landing.phase, Phase::Landed | Phase::Cancelled) {
                for member in &row.landing.members {
                    if member.left.is_none() {
                        oldest_by_change.entry(member.change).or_insert(*task);
                    }
                }
            }
        }
        for (change, row) in self.top.inspection_changes() {
            let oldest = oldest_by_change.get(change).copied();
            let indexed = self.top.landing_of(*change);
            if oldest != indexed {
                return Err(inspection.finding(
                    moment,
                    &format!("task {change}"),
                    &format!("membership index names {indexed:?}, expected {oldest:?}"),
                ));
            }
            for (position, ask) in row.asks.iter().enumerate() {
                if row.asks[..position].iter().any(|prior| {
                    prior.landing == ask.landing
                        && std::mem::discriminant(&prior.ask) == std::mem::discriminant(&ask.ask)
                }) {
                    return Err(inspection.finding(
                        moment,
                        &format!("task {change}"),
                        &format!("duplicate ask kind from landing {}", ask.landing),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Return the run's first finding, or check its current frozen state.
    pub fn check(&self) -> Result<(), String> {
        use skein_world::inspect::{Release, Wake};

        if let Some(finding) = &self.finding {
            return Err(finding.clone());
        }
        let mut inspection = self.inspection();
        // All waiter names from the adapter have the form `task N`.
        for wait in inspection.waits_mut() {
            if !self.owed.is_empty()
                && let Some(task) = wait.waiter.strip_prefix("task ").and_then(|task| task.parse().ok())
                && self.owed.contains(&task)
            {
                wait.wakes.push(Wake::Party("root".into()));
            }
        }
        let synthetic = self.synthetic_held_entries();
        if !synthetic.is_empty() {
            let ended: Vec<_> = synthetic
                .iter()
                .map(|number| Wake::Ended(format!("entry {number} of task {}", restarts::ENDED)))
                .collect();
            for wait in inspection.waits_mut() {
                // A room waiting only on the impossible fixture's held rows cannot
                // progress; keep its kind and bound checked, but not that injected deadlock.
                if matches!(wait.kind.as_str(), "change: room" | "landing: room" | "making: room")
                    && !wait.wakes.is_empty()
                    && wait.wakes.iter().all(|wake| ended.contains(wake))
                {
                    wait.wakes.push(Wake::Party("synthetic ended entries".into()));
                }
            }
            for table in inspection.tables_mut().iter_mut().filter(|table| table.name == "forge write entries") {
                for entry in &mut table.entries {
                    if entry.release == Release::Due
                        && synthetic
                            .iter()
                            .any(|number| entry.key == format!("entry {number} (task {})", restarts::ENDED))
                    {
                        // Retain the row for capacity/refusal checks; only its
                        // deliberately broken release rule is left out.
                        entry.release = Release::Kept;
                    }
                }
            }
        }
        let moment = skein_world::inspect::Moment { seed: self.seed, at: self.env.now, iteration: self.iteration };
        inspection.check_violation(moment)?;
        self.check_landing_members(&inspection, moment)?;
        let waits = skein_world::inspect::check_waits(&[&inspection], moment);
        let tables = skein_world::inspect::check_tables(&[&inspection], moment);
        waits.and(tables)?;
        self.check_wait_reports(moment)
    }

    fn iterate(&mut self, end: Time) -> bool {
        let more = self.iterate_inner(end);
        if let Some(finding) = &self.finding {
            panic!("{finding}");
        }
        more
    }

    fn iterate_inner(&mut self, end: Time) -> bool {
        self.iteration = self.iteration.saturating_add(1);
        self.copy_fell();
        self.stop_sweep_faults();
        if let Some((generation, event)) = self.to_top.pop() {
            if generation == self.generation {
                self.event(event);
            } else if matches!(event, top::Event::Client(skein_forge_client::Event::Answered { .. })) {
                self.dropped_answers += 1;
            }
        } else if let Some(event) = self.to_forge.pop() {
            let mut env =
                Env { now: self.forge_env.now, wall: self.forge_env.wall, limits: self.forge_env.limits.clone() };
            if self.timeout_merges > 0
                && matches!(
                    &event,
                    forge::Event::Call {
                        op: raw::Op::Write(raw::Write::Merge { how: raw::MergeHow::FastForwardOnly, .. }),
                        ..
                    }
                )
            {
                self.timeout_merges -= 1;
                env.limits.timeouts = 1000;
            }
            if self.timeout_next_write && matches!(&event, forge::Event::Call { op: raw::Op::Write(_), .. }) {
                self.timeout_next_write = false;
                env.limits.timeouts = 1000;
            }
            self.sweep_call(&event, &mut env.limits);
            if self.restart_scripts.is_some() {
                self.restart_call_config(&event, &mut env);
            }
            let excluded = self.exclude_record_lag(&event);
            if let Some(delay) = self.dispatch_latency
                && matches!(&event, forge::Event::Call { op: raw::Op::Write(raw::Write::Dispatch { .. }), .. })
            {
                env.limits.latency_min = delay;
                env.limits.latency_max = delay;
            }
            forge::step(&mut self.forge, &env, event, &mut self.forge_out);
            if let Some(lag) = excluded {
                forge::lag(&mut self.forge, lag);
            }
            self.copy_fell();
            self.take_forge();
        } else if self.top.is_ready() {
            top::resume(&mut self.top, &self.env, &mut self.top_out);
            self.take_top();
            self.top.reclaim();
        } else if self.forge.is_due(self.env.now) {
            forge::fire(&mut self.forge, &self.forge_env, &mut self.forge_out);
            self.copy_fell();
            self.take_forge();
        } else {
            let due = self.top.next_deadline();
            let wall_due = self.top.next_wall_deadline();
            if due.is_some_and(|time| time <= self.env.now) || wall_due.is_some_and(|wall| wall <= self.env.wall) {
                top::fire(&mut self.top, &self.env, &mut self.top_out);
                self.take_top();
                self.top.reclaim();
            } else if !self.advance_quiet(end, due, wall_due) {
                return false;
            }
        }
        self.forge.reclaim();
        true
    }

    fn advance_quiet(&mut self, end: Time, due: Option<Time>, wall_due: Option<Wall>) -> bool {
        if let Err(finding) = self.check() {
            self.finding = Some(finding);
            return false;
        }
        if self.env.now >= end {
            return false;
        }
        // The checks only read the snapshot, so its deadlines are still current.
        let wall_due = wall_due.map(|wall| {
            self.env.now.saturating_add(Duration::from_nanos(wall.as_nanos().saturating_sub(self.env.wall.as_nanos())))
        });
        let next = due
            .unwrap_or(end)
            .min(wall_due.unwrap_or(end))
            .min(self.forge.next_deadline().unwrap_or(end))
            .min(self.sweep_deadline().unwrap_or(end))
            .min(end);
        self.env.now = next;
        self.env.wall = Wall::from_nanos(next.as_nanos());
        self.forge_env.now = next;
        true
    }

    /// Check the status and changes documents at each decision boundary in the seeded queue world.
    pub fn observe_queue_count(&mut self, project: u32) {
        self.queue_count_project = Some(project);
        self.check_queue_count();
    }

    fn check_queue_count(&self) {
        let Some(project) = self.queue_count_project else { return };
        let scope = jig_domain_people::ApplicationScope::Project(project);
        let limits = top::Limits { changes_rows: 1, ..self.env.limits };
        let Some(top::Document::Changes(changes)) =
            self.top.document(top::changes_subject(project), scope, 1, self.env.wall, &limits)
        else {
            panic!("changes document")
        };
        let Some(top::Document::Status(status)) =
            self.top.document(top::status_subject(project), scope, 1, self.env.wall, &limits)
        else {
            panic!("status document")
        };
        let listed = changes.queues.iter().map(|queue| queue.changes.len()).sum::<usize>();
        let total = u32::try_from(listed).expect("listed changes fit the panel bound") + changes.more;
        assert_eq!(status.queued, total, "seed {} at decision {} (project {project})", self.seed, self.iteration);
    }

    fn step_top(&mut self, event: top::Event) {
        top::step(&mut self.top, &self.env, event, &mut self.top_out);
        self.check_queue_count();
    }

    fn take_top(&mut self) {
        self.check_queue_count();
        self.try_take_top().expect("forge world store check");
    }

    #[expect(clippy::too_many_lines, reason = "one exhaustive connector output dispatcher")]
    fn try_take_top(&mut self) -> Result<(), String> {
        let mut calls = List::with_capacity(self.top_out.len());
        let mut restart = None;
        let mut wrote = false;
        while let Some(request) = self.top_out.pop() {
            self.observe_blame_request(&request);
            match request {
                top::Request::ChoosePlace { request, kind, .. } => {
                    let port = match kind {
                        top::BoxKind::Owned => 8372,
                        top::BoxKind::Fake => 8369,
                    };
                    let place = top::Place {
                        api: top::Address { host: b"127.0.0.1".as_slice().into(), port, tls: None },
                        git: format!("http://127.0.0.1:{port}").into_bytes().into_boxed_slice(),
                        web: None,
                    };
                    self.step_top(top::Event::PlaceChosen { request, place: Some(place), git_program: None });
                }
                top::Request::JudgeChange { task } => {
                    self.top.judge_change(
                        &self.env,
                        task,
                        jig_domain_contract::settings::Budgets::On,
                        &mut self.top_out,
                    );
                    self.check_queue_count();
                }
                top::Request::LandingReady { task } => {
                    self.top.decide_landing(&self.env, task, true, &mut self.top_out);
                    self.check_queue_count();
                }
                top::Request::LoadHistory { load, range, after, most } => self.history_load(load, range, after, most),
                page @ top::Request::HistoryPage { .. } => {
                    self.seen.push(page).expect("world output room");
                }
                top::Request::AdoptAccess { forge, request, .. } => {
                    self.step_top(top::Event::AccessAnswered { forge, request, answer: Ok(()) });
                }
                top::Request::ApplicationPart { request, .. } => {
                    self.step_top(top::Event::Adopt { request });
                }
                top::Request::FollowRun { .. }
                | top::Request::CancelFollow { .. }
                | top::Request::MakingCopied { .. }
                | top::Request::MakingAct { .. }
                | top::Request::ApplicationDone { .. }
                | top::Request::OfferAccepted { .. }
                | top::Request::CiRepairHead { .. }
                | top::Request::MarkedForges
                | top::Request::CopyJudgementErased { .. }
                | top::Request::PartMarked { .. }
                | top::Request::Marked { .. } => {}
                stalled @ top::Request::FollowStalled { .. } => {
                    self.seen.push(stalled).expect("world output capacity");
                }
                top::Request::Waits { task, waits } => {
                    if self.observe_waits {
                        self.seen
                            .push(top::Request::Waits { task, waits: waits.clone() })
                            .expect("world output capacity");
                    }
                    self.keep_wait_report(task, waits);
                }
                top::Request::ApplicationAgain { .. } => panic!("application capacity available"),
                top::Request::FollowAnswer { .. } => panic!("only the root calls the follow tool"),
                top::Request::Adopted { reply_to, result } => {
                    let outcome = match &result {
                        Ok(adopted) => jig_domain_people::Outcome::Adopted { project: adopted.repository.project },
                        Err(_) => jig_domain_people::Outcome::refused(jig_domain_people::Refusal::Unknown),
                    };
                    self.step_top(top::Event::ApplicationAnswered { request: reply_to, outcome });
                    if let Ok(adopted) = &result {
                        self.step_top(top::Event::TakeAdoption {
                            repository: adopted.repository.provider,
                            request: reply_to,
                        });
                    }
                    self.seen.push(top::Request::Adopted { reply_to, result }).expect("world output capacity");
                }
                top::Request::BriefClient { event } => {
                    self.step_top(top::Event::Client(event));
                }
                top::Request::ProjectionEffect { row, entry, .. } => {
                    let mut kept = Queue::uncapped();
                    top::step(&mut self.top, &self.env, top::Event::KeepProjection { row, entry }, &mut kept);
                    self.check_queue_count();
                    for _ in 0..kept.len() {
                        let top::Request::Save { record, .. } = kept.pop().expect("projection keep count") else {
                            panic!("admitted projection saves only")
                        };
                        self.store_record(record);
                        wrote = true;
                    }
                }
                top::Request::Save { record, release, read_afresh } => {
                    if let Some(records) = &mut self.write_records
                        && matches!(record, top::Stored::Writes(_))
                    {
                        records.push(top::Request::Save {
                            record: record.clone(),
                            release,
                            read_afresh: read_afresh.clone(),
                        });
                    }
                    if self.observe_entry_saves && matches!(record, top::Stored::Entry { .. }) {
                        self.seen
                            .push(top::Request::Save { record: record.clone(), release, read_afresh })
                            .expect("world output capacity");
                    }
                    if matches!(record, top::Stored::Writer(_)) {
                        self.writer_saves += 1;
                    }
                    self.store_record(record);
                    wrote = true;
                    if let Some(entry) = release {
                        self.to_top.push((self.generation, top::Event::Committed { entry }));
                    }
                }
                top::Request::SaveTemperRevision { row, ways_moved, .. } => {
                    if ways_moved
                        && let Some((project, way, gates)) = &self.landing_config
                        && *project == row.project
                    {
                        // The file supplies the rules; some scenarios script resolved landing and CI fixtures separately.
                        assert!(configure_landing(&mut self.top, *project, *way, gates.clone(), self.landing_policy));
                        assert!(self.top.project_batch(*project, self.landing_batch));
                    }
                    self.store_record(top::Stored::DotTemperRevision(row));
                    wrote = true;
                }
                top::Request::Erase { key } => {
                    if let Some(records) = &mut self.write_records
                        && matches!(key, top::Key::Writes(_))
                    {
                        records.push(top::Request::Erase { key: key.clone() });
                    }
                    let removed = self.erase_record(&key);
                    wrote = true;
                    // Last rows can be replaced while loaded; release also erases an unwatched client repository.
                    if !matches!(
                        key,
                        top::Key::HistoryLast { .. } | top::Key::Client(skein_forge_client::Key::Repository(_))
                    ) {
                        assert!(removed.is_some(), "erased row {key:?} exists");
                    }
                }
                top::Request::Call { call, repository, op } => {
                    calls.push((call, repository, op)).expect("bounded calls");
                }
                top::Request::Settled { unfinished } => {
                    self.seen.push(top::Request::Settled { unfinished }).expect("world output capacity");
                }
                restored @ top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
                    stage: top::RestartStage::Restored,
                })) => {
                    restart = Some(top::Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::CatchUp)));
                    self.seen.push(restored).expect("world output capacity");
                }
                done @ top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage })) => {
                    if stage == top::RestartStage::Settled {
                        self.settled_generation = Some((self.generation, self.env.now));
                    }
                    self.seen.push(done).expect("world output capacity");
                }
                released @ top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task })) => {
                    self.wait_reports.remove(&task);
                    self.seen.push(released).expect("world output capacity");
                }
                other @ top::Request::LandingDecision { task, decision, entry, .. } => {
                    use temper_engine_domain_forge_landing::Decision;
                    if matches!(decision, Decision::End(_)) {
                        self.landing_cancels.insert(task);
                    }
                    if entry.is_none()
                        && !matches!(
                            decision,
                            Decision::Wait { .. }
                                | Decision::Prepare { .. }
                                | Decision::Hold(_)
                                | Decision::Finish
                                | Decision::Cancel
                                | Decision::End(_)
                        )
                    {
                        self.landing_steps.insert(task);
                    }
                    self.owed.insert(task);
                    self.seen.push(other).expect("world output capacity");
                }
                other @ top::Request::WakeProcedure { task } => {
                    if self.top.landing(task).is_some() {
                        self.landing_steps.insert(task);
                    }
                    self.owed.insert(task);
                    self.seen.push(other).expect("world output capacity");
                }
                other @ (top::Request::ChangeDecision { task, .. }
                | top::Request::OwnerApproval { task, .. }
                | top::Request::RuleApproval { task, .. }
                | top::Request::ReplayJudgement { task, .. }) => {
                    self.owed.insert(task);
                    self.seen.push(other).expect("world output capacity");
                }
                other @ (top::Request::Bound { .. }
                | top::Request::ChangeRelayStalled { .. }
                | top::Request::RelayRefusal { .. }
                | top::Request::PlaygroundActs { .. }
                | top::Request::ResetAct { .. }
                | top::Request::LinkDisagreed { .. }
                | top::Request::ConversionAskDropped { .. }
                | top::Request::LandingUnmade { .. }
                | top::Request::LandingRead(_)
                | top::Request::StartupWarning { .. }
                | top::Request::HoldDropped { .. }
                | top::Request::LinkNoted { .. }
                | top::Request::PersonLinkNoted { .. }
                | top::Request::ForgeKept(_)
                | top::Request::ForgeGone { .. }
                | top::Request::BoxGroup { .. }
                | top::Request::BoxRemove { .. }
                | top::Request::SetUp { .. }
                | top::Request::Connect { .. }
                | top::Request::Replace { .. }
                | top::Request::WelcomeRepository { .. }
                | top::Request::Reachable { .. }
                | top::Request::LinkStart { .. }
                | top::Request::LinkFinish { .. }
                | top::Request::Install { .. }
                | top::Request::Accept { .. }
                | top::Request::Manifest { .. }
                | top::Request::CarriedUnused { .. }
                | top::Request::EraseCarried { .. }
                | top::Request::Resource { .. }
                | top::Request::Taken { .. }
                | top::Request::Refused { .. }
                | top::Request::ResourceRefused { .. }
                | top::Request::HeadRefused { .. }
                | top::Request::FullTableFact { .. }
                | top::Request::UnreadableAreas { .. }
                | top::Request::CatchUpLanding { .. }
                | top::Request::CatchUpMade { .. }
                | top::Request::LostReadFailed { .. }
                | top::Request::MakeFailed { .. }
                | top::Request::Outcome { .. }
                | top::Request::ContinueRelease { .. }
                | top::Request::ContinueGoalBranch { .. }
                | top::Request::Up(_)
                | top::Request::Retained { .. }
                | top::Request::ReleaseFailed { .. }
                | top::Request::StepDependents { .. }
                | top::Request::CloserChecked { .. }
                | top::Request::ProjectAfter { .. }
                | top::Request::GoalUntopic { .. }
                | top::Request::ProjectionFailed { .. }
                | top::Request::LandingNews { .. }
                | top::Request::WorkLanded { .. }
                | top::Request::CopyChangeEnded { .. }
                | top::Request::AskDropped { .. }
                | top::Request::Decided { .. }
                | top::Request::StatusRun { .. }
                | top::Request::TierRun { .. }
                | top::Request::WarmJob(_)
                | top::Request::MarkedBases
                | top::Request::TierDecision { .. }
                | top::Request::FileRedFinding { .. }
                | top::Request::FileVerdict { .. }
                | top::Request::ReturnFinding(_)
                | top::Request::RecheckAcceptance { .. }
                | top::Request::AskFinding { .. }
                | top::Request::SettleFindingHolding { .. }
                | top::Request::HoldingBackstop { .. }
                | top::Request::FailRepair { .. }
                | top::Request::WithdrawOwnerAsk { .. }
                | top::Request::Reviewed { .. }
                | top::Request::News { .. }
                | top::Request::Read { .. }
                | top::Request::BriefReady { .. }
                | top::Request::BriefReadRefused { .. }
                | top::Request::BriefSized { .. }
                | top::Request::BriefTaken { .. }
                | top::Request::Drift { .. }) => {
                    self.seen.push(other).expect("world output capacity");
                }
            }
        }
        if wrote {
            self.check_commit()?;
        }
        for (call, repository, op) in calls.into_boxed() {
            self.submit(call, repository, op);
        }
        if let Some(event) = restart {
            self.event(event);
        }
        Ok(())
    }

    fn submit(&mut self, call: Token, repository: skein_forge::api::Repository, op: skein_forge::api::Op) {
        assert_eq!(repository.forge, REPO.forge);
        assert!(repository.repository == REPO.repository || repository.repository == 0 || repository.repository == 3);
        self.calls += 1;
        self.observe_blame_call(repository, &op);
        self.call_ops.push(op.clone());
        if let Some((from, until)) = self.unavailable
            && self.env.wall >= from
            && self.env.wall < until
        {
            self.to_top.push((
                self.generation,
                top::Event::Client(skein_forge_client::Event::Answered {
                    free: 0,
                    rate: None,
                    call,
                    cost: 1,
                    result: Err(skein_forge::api::Error::Unavailable),
                }),
            ));
            return;
        }
        if self.restart_scripts.is_some()
            && let Some(error) = self.restart_refusal(&op)
        {
            self.to_top.push((
                self.generation,
                top::Event::Client(skein_forge_client::Event::Answered {
                    free: 0,
                    rate: None,
                    call,
                    cost: 1,
                    result: Err(error),
                }),
            ));
            return;
        }
        if let Some(result) = self.scripted_read(&op) {
            self.to_top.push((
                self.generation,
                top::Event::Client(skein_forge_client::Event::Answered { free: 0, rate: None, call, cost: 1, result }),
            ));
            return;
        }
        if let skein_forge::api::Op::Write(_) = op {
            self.writes += 1;
            if self.lose_writes {
                self.to_top.push((
                    self.generation,
                    top::Event::Client(skein_forge_client::Event::Answered {
                        free: 0,
                        rate: None,
                        call,
                        cost: 1,
                        result: Err(skein_forge::api::Error::Timeout),
                    }),
                ));
                return;
            }
        }
        self.serial += 1;
        let token = Token::new(self.serial);
        let raw = translate::op(&op, &self.env.limits.client);
        let name = translate::locate_name(&op).unwrap_or_else(|| {
            Box::from(if repository.repository == 3 { b"org/second".as_slice() } else { b"org/repo".as_slice() })
        });
        self.pending
            .insert(token, Pending { client: call, op, generation: self.generation, repository: name.clone() })
            .expect("world call slots");
        self.to_forge.push(forge::Event::Call { reply_to: ReplyTo::new(token), user: 1, repository: name, op: raw });
    }

    fn scripted_read(
        &self,
        op: &skein_forge::api::Op,
    ) -> Option<Result<skein_forge::api::Answer, skein_forge::api::Error>> {
        match op {
            skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch })
                if self.read_script.branch_read.as_ref().is_some_and(|(named, _)| named == branch) =>
            {
                Some(
                    self.read_script
                        .branch_read
                        .as_ref()
                        .expect("scripted branch view")
                        .1
                        .map(skein_forge::api::Answer::Commit),
                )
            }
            skein_forge::api::Op::Read(skein_forge::api::Read::PullFiles { page, .. })
                if self.read_script.files_excess.is_some()
                    && self.read_script.files_page.is_none_or(|refused| refused == *page) =>
            {
                Some(Err(skein_forge::api::Error::TooLarge(self.read_script.files_excess.expect("scripted refusal"))))
            }
            skein_forge::api::Op::Read(skein_forge::api::Read::Compare { .. })
                if self.read_script.comparisons_too_large =>
            {
                Some(Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed())))
            }
            skein_forge::api::Op::Read(skein_forge::api::Read::Commits { .. }) => self.read_script.ancestry.clone(),
            _ => None,
        }
    }

    fn scripted_artifact(
        &mut self,
        op: &skein_forge::api::Op,
        result: &mut Result<skein_forge::api::Answer, skein_forge::api::Error>,
    ) -> Option<&mut Vec<(u64, top::Event)>> {
        let skein_forge::api::Op::Read(skein_forge::api::Read::Artifact { max_bytes, .. }) = op else { return None };
        let script = self.read_script.artifact.as_mut()?;
        if let Ok(skein_forge::api::Answer::File { bytes, truncated, .. }) = result {
            let end = script.bytes.len().min(*max_bytes as usize);
            *bytes = script.bytes[..end].into();
            *truncated = end < script.bytes.len();
        }
        script.held.as_mut()
    }

    fn take_forge(&mut self) {
        for _ in 0..self.forge_out.len() {
            match self.forge_out.pop().expect("counted fake output") {
                forge::Request::Reply { to, result } => {
                    let token = to.into_token();
                    if self.neighbour_reply(token) {
                        continue;
                    }
                    let pending = self.pending.remove(&token).expect("pending call");
                    self.interleave_after(&pending.op, result.is_ok());
                    self.sweep_after_read(&result);
                    let result = match result {
                        Ok(answer) => {
                            let mut answer =
                                translate::answer_as(&pending.op, answer, &self.env.limits.client, 1, self.signatures);
                            if let Ok(skein_forge::api::Answer::Run(run)) = &mut answer {
                                let raw::Answer::Jobs(jobs) = self
                                    .forge
                                    .inspect(
                                        &self.forge_env.limits,
                                        &pending.repository,
                                        &raw::Read::Jobs { run: run.id },
                                    )
                                    .expect("run jobs")
                                else {
                                    panic!("jobs answer")
                                };
                                run.jobs = translate::run_jobs(jobs);
                            }
                            if matches!(
                                &pending.op,
                                skein_forge::api::Op::Read(
                                    skein_forge::api::Read::PullFor { .. } | skein_forge::api::Read::Pull { .. }
                                )
                            ) && let Ok(skein_forge::api::Answer::Pull(pull)) = &mut answer
                                && let Some(snapshot) = self.pull_snapshot.take()
                            {
                                *pull = snapshot;
                            }
                            answer
                        }
                        Err(raw::Error::TooLarge)
                            if matches!(
                                &pending.op,
                                skein_forge::api::Op::Read(
                                    skein_forge::api::Read::PullFiles { .. } | skein_forge::api::Read::Compare { .. }
                                )
                            ) =>
                        {
                            let limit = u64::from(self.env.limits.client.answer_bytes);
                            Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::at_least(
                                skein_forge::api::Bound::AnswerBytes,
                                limit,
                                limit.saturating_add(1),
                            )))
                        }
                        Err(error) => {
                            Err(translate::error(error, forge::time(&self.forge_env.limits, self.forge_env.now)))
                        }
                    };
                    let mut result = if self.lose_rerun_answer
                        && matches!(&pending.op, skein_forge::api::Op::Write(skein_forge::api::Write::Rerun { .. }))
                    {
                        self.lose_rerun_answer = false;
                        Err(skein_forge::api::Error::Timeout)
                    } else {
                        result
                    };
                    if self.restart_scripts.is_some() {
                        if self.restart_loses_answer(&pending.op, &result) {
                            continue;
                        }
                        self.restart_answer(&pending.op, &result);
                    }
                    let artifact = self.scripted_artifact(&pending.op, &mut result);
                    let event = (
                        pending.generation,
                        top::Event::Client(skein_forge_client::Event::Answered {
                            free: 0,
                            rate: None,
                            call: pending.client,
                            cost: 1,
                            result,
                        }),
                    );
                    if let Some(held) = artifact {
                        held.push(event);
                    } else if matches!(pending.op, skein_forge::api::Op::Read(skein_forge::api::Read::Compare { .. }))
                        && let Some(held) = &mut self.held_compares
                    {
                        held.push(event);
                    } else {
                        self.to_top.push(event);
                    }
                }
                hook @ forge::Request::Hook { .. } => self.hear(&hook),
            }
        }
    }

    /// Every connector call is unavailable in this interval; external changes
    /// still reach the fake, without inventing a delivery (domain/forge/keeping-up.md, 5).
    pub fn unavailable(&mut self, from: Wall, until: Wall) {
        assert!(until > from);
        self.unavailable = Some((from, until));
    }

    /// Answer writes as timed out, then apply their copies after this delay.
    /// Updates may arrive beyond their lifetime (domain/forge/updates.md, 1).
    pub fn land_writes_late(&mut self, after: Duration) {
        self.forge_env.limits.landing = 1000;
        self.forge_env.limits.land_min = after;
        self.forge_env.limits.land_max = after;
    }

    /// The fake makes these merges, then loses their answers (`Config::timeouts`).
    pub fn timeout_merges(&mut self, count: u32) {
        self.timeout_merges = count;
    }

    /// Lose writes in transit, with no copy reaching the forge.
    pub fn lose_writes(&mut self) {
        self.lose_writes = true;
    }

    /// Answer subsequent writes normally; already sent copies keep their timers.
    pub fn answer_writes(&mut self) {
        self.lose_writes = false;
        self.forge_env.limits.landing = 0;
    }
}

fn key(row: &top::Stored) -> top::Key {
    match row {
        top::Stored::HistoryProject(row) => top::Key::HistoryProject { project: row.project },
        top::Stored::HistoryEvent(row) => top::Key::HistoryEvent { project: row.project, number: row.number },
        top::Stored::HistoryChange(row) => {
            top::Key::HistoryChange { project: row.project, change: row.change, number: row.number }
        }
        top::Stored::HistoryLanding(row) => {
            top::Key::HistoryLanding { project: row.project, landing: row.landing, number: row.number }
        }
        top::Stored::HistoryLast(row) => {
            top::Key::HistoryLast { project: row.project, number: row.number, change: row.change }
        }
        top::Stored::Landing(row) => top::Key::Landing(row.landing.task),
        top::Stored::Receipt { key, .. } => top::Key::Receipt(key.clone()),
        top::Stored::Call { key, .. } => top::Key::Call(*key),
        top::Stored::Repository(row) => top::Key::Repository(row.provider),
        top::Stored::Hold(row) => top::Key::Hold(row.name.clone()),
        top::Stored::LimitHold(row) => top::Key::LimitHold(row.task),
        top::Stored::Copy(row) => top::Key::Copy(row.task),
        top::Stored::Names { task, .. } => top::Key::Names(*task),
        top::Stored::Subscription(row) => top::Key::Subscription { task: row.task, topic: row.topic.clone() },
        top::Stored::BranchHead(row) => top::Key::BranchHead(row.name.clone()),
        top::Stored::PullState(row) => top::Key::PullState(row.name.clone()),
        top::Stored::Ci(row) => top::Key::Ci { repository: row.repository, head: row.head },
        top::Stored::Landed { commit, .. } => top::Key::Landed(*commit),
        top::Stored::ProposedEffect(row) => top::Key::ProposedEffect(row.number),
        top::Stored::Entry { entry, .. } => top::Key::Entry(entry.number),
        top::Stored::Client(row) => top::Key::Client(match row {
            skein_forge_client::Stored::Live(row) => skein_forge_client::Key::Live(row.watch.resource.clone()),
            skein_forge_client::Stored::Repository(row) => skein_forge_client::Key::Repository(row.repository),
            skein_forge_client::Stored::Writer(_) => {
                unreachable!("the connector keeps the client's writer as Stored::Writer")
            }
        }),
        top::Stored::Closer(row) => top::Key::Closer(row.task),
        top::Stored::Change(row) => top::Key::Change(row.task),
        top::Stored::ChangeCold(row) => top::Key::ChangeCold(row.task),
        top::Stored::ChangeHot(row) => top::Key::ChangeHot(row.task),
        top::Stored::Issue(row) => top::Key::Issue(row.goal),
        top::Stored::RefusedSetting(key) => top::Key::Setting(*key),
        top::Stored::Setting(row) => top::Key::Setting(row.key),
        top::Stored::Making(row) => top::Key::Making(row.key.clone()),
        top::Stored::Binding { address, .. } => top::Key::Binding(address.clone()),
        top::Stored::Dismissed { party, what } => top::Key::Dismissed { party: *party, what: *what },
        top::Stored::Flight { task, entry } => top::Key::Flight { task: *task, entry: *entry },
        top::Stored::Release(row) => top::Key::Release(row.task),
        top::Stored::Application { token, .. } => top::Key::Application(*token),
        top::Stored::Writer(row) => top::Key::Writer(row.forge),
        top::Stored::Forge(row) => top::Key::Forge(row.number),
        top::Stored::PersonLink(row) => top::Key::PersonLink { forge: row.forge, person: row.person },
        top::Stored::WaitingFile(row) => top::Key::WaitingFile { task: row.task, number: row.number },
        top::Stored::WaitingPiece { task, number, index, .. } => {
            top::Key::WaitingPiece { task: *task, number: *number, index: *index }
        }
        top::Stored::HandedFile(row) => top::Key::HandedFile { task: row.task, number: row.number },
        top::Stored::HandedPiece { task, number, index, .. } => {
            top::Key::HandedPiece { task: *task, number: *number, index: *index }
        }
        top::Stored::ForgeNumber { .. } => top::Key::ForgeNumber,
        top::Stored::Red(row) => top::Key::Red { goal: row.goal, key: row.key.clone() },
        top::Stored::RedNumber { .. } => top::Key::RedNumber,
        top::Stored::RedPass(row) => top::Key::RedPass { change: row.change, key: row.key.clone() },
        top::Stored::Playground(_) => top::Key::Playground,
        top::Stored::Follow(row) => top::Key::Follow { project: row.project, follow: row.follow },
        top::Stored::Tier(row) => top::Key::Tier { repository: row.repository, tier: row.tier.clone() },
        top::Stored::PersonBrief(row) => top::Key::PersonBrief { party: row.party, project: row.project },
        top::Stored::ProjectFacts(row) => top::Key::ProjectFacts { project: row.project },
        top::Stored::DotTemperRevision(row) => top::Key::DotTemperRevision { project: row.project },
        top::Stored::RepositoryRevision(row) => {
            top::Key::RepositoryRevision { forge: row.repository.forge, repository: row.repository.repository }
        }
        top::Stored::KeptDocuments(row) => top::Key::KeptDocuments { work: row.work },
        top::Stored::Documents(row) => top::Key::Documents { work: row.work },
        top::Stored::PendingDocumentsChange(row) => {
            top::Key::PendingDocumentsChange { work: row.work, order: row.order }
        }
        top::Stored::PendingOfferDocuments(row) => {
            top::Key::PendingOfferDocuments { name: row.name.clone(), order: row.order }
        }
        top::Stored::Escalation(row) => top::Key::Escalation { task: row.task },
        top::Stored::Device(row) => top::Key::Device { party: row.party, number: row.number },
        top::Stored::LandedDraft(row) => top::Key::LandedDraft { repository: row.repository, path: row.path.clone() },
        top::Stored::Dial(row) => top::Key::Dial { party: row.party, project: row.project },
        top::Stored::Decided(row) => top::Key::Decided { project: row.project, number: row.number },
        top::Stored::ChatCard(row) => top::Key::ChatCard { chat: row.chat, card: row.card },
        top::Stored::Finding(row) => top::Key::Finding { project: row.project, number: row.number },
        top::Stored::Looked(row) => top::Key::Looked { party: row.party, project: row.project },
        top::Stored::LandingLog(row) => top::Key::LandingLog { repository: row.repository },
        top::Stored::Milestone(row) => top::Key::Milestone(row.task),
        top::Stored::Verification(row) => top::Key::Verification { repository: row.repository, commit: row.commit },
        top::Stored::Writes(row) => top::Key::Writes(row.name.clone()),
    }
}

fn scenario_config(
    mut config: forge::Config,
    branches: u32,
    turn: bool,
    tiered: bool,
    protection: Option<&raw::Protection>,
) -> forge::Config {
    config.limits.branches = branches;
    if tiered {
        config.limits.statuses = 16;
        config.limits.content_bytes = 512;
        config.limits.commits = 32;
    }
    config.limits.workflows = u32::from(turn || tiered);
    config.limits.workflow_runs = if tiered {
        16
    } else if turn {
        4
    } else {
        0
    };
    config.limits.bypassing_users =
        protection.map_or(0, |rule| u32::try_from(rule.bypassing_users.len()).expect("fixture bypass list"));
    config
}

fn repository_config(repositories: u32) -> forge::Config {
    let mut config = fake_config();
    config.limits.repositories = repositories;
    config
}

/// Bounded Forgejo fixture shared by the connector and root worlds.
#[must_use]
pub fn fake_config() -> forge::Config {
    forge::Config {
        runner_labels: None,
        setup_faults: 0,
        lost: 0,
        limits: forge::Limits {
            workflows: 0,
            workflow_runs: 0,
            repositories: 1,
            users: 3,
            labels: 2,
            items: 64,
            comments: 32,
            dependencies: 2,
            reviews: 8,
            branches: 4,
            commits: 16,
            files: 4,
            statuses: 4,
            contexts: 4,
            bypassing_users: 0,
            pages: 1,
            name_bytes: 64,
            title_bytes: 64,
            body_bytes: 1024,
            content_bytes: 128,
            page_size: 2,
            calls: 4,
            hooks: 8,
            observations: 64,
        },
        latency_min: Duration::from_millis(10),
        latency_max: Duration::from_millis(50),
        held_reads: None,
        settle_min: Duration::from_secs(2),
        settle_max: Duration::from_secs(2),
        late: 0,
        late_min: Duration::from_secs(1),
        late_max: Duration::from_secs(3),
        unavailable: 0,
        timeouts: 0,
        landing: 0,
        land_min: Duration::from_secs(1),
        land_max: Duration::from_secs(3),
        rate_limit: 0,
        rate_window: Duration::from_secs(10),
        ci: 3,
        made_checks: forge::Config::test().made_checks,
        made_workflows: forge::Config::test().made_workflows,
        made_manual_merges: forge::Config::test().made_manual_merges,
        hook_min: Duration::ZERO,
        hook_max: Duration::ZERO,
        hooks_late: 0,
        hooks_lost: 0,
        resolution: Duration::from_secs(1),
        skew: forge::Skew::Ahead(Duration::from_secs(20)),
        status_updates: false,
        edit_updates: false,
        pull_base_at_push: false,
    }
}

fn configure_landing(
    domain: &mut top::Domain,
    project: u32,
    way: temper_engine_domain_forge_change::Way,
    gates: Box<[top::RepositoryGates]>,
    policy: temper_engine_domain_forge_landing::Project,
) -> bool {
    domain.project_landing(
        project,
        way,
        gates,
        policy,
        top::AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_millis(7_200_000),
        },
    )
}

fn configured_forge() -> top::Configured {
    top::Configured {
        number: REPO.forge,
        kind: top::Kind::Forgejo,
        mode: top::Mode::Connected,
        admin_connect: false,
        bot: Box::new([]),
        owned: None,
        git: Box::new([]),
        web: None,
        read_only: false,
        asked: false,
    }
}

fn workflows(turn: bool, tier: Option<Box<[raw::Workflow]>>) -> Box<[raw::Workflow]> {
    if let Some(tier) = tier {
        tier
    } else if turn {
        Box::new([raw::Workflow {
            requirements: Box::new([]),
            fails: Box::new([]),
            flaky: Box::new([]),
            report: None,
            select: None,
            file: Box::from(b"gate.yml".as_slice()),
            jobs: Box::new([Box::from(b"test".as_slice())]),
            latency_min: Duration::from_secs(2),
            latency_max: Duration::from_secs(2),
            silent: 0,
            passes: 1000,
            cue: None,
        }])
    } else {
        Box::new([])
    }
}

#[cfg(test)]
mod records {
    use super::*;

    #[test]
    fn records_survive_a_restart_with_their_numbers() {
        let mut world = World::new(71);
        let mut expected = Vec::new();
        for number in [3, 2] {
            let record = top::ForgeRecord {
                person: None,
                git_program: None,
                link_client: None,
                number,
                kind: top::Kind::Forgejo,
                mode: top::Mode::Managed,
                state: top::ForgeState::Kept,
                place: top::Place {
                    api: top::Address { host: b"forge.example".as_slice().into(), port: 443, tls: None },
                    git: b"https://forge.example".as_slice().into(),
                    web: None,
                },
                read_only: false,
                bot: top::Bot { login: b"temper-bot".as_slice().into(), name: Box::new([]), email: Box::new([]) },
                asked: false,
                first: Some(top::FirstIntent::Empty(top::EmptyIntent {
                    playground: false,
                    sample: false,
                    org: b"org".as_slice().into(),
                    repository: b"repo".as_slice().into(),
                    label: b"Work".as_slice().into(),
                })),
            };
            world
                .stored
                .insert(top::Key::Forge(number), top::Stored::Forge(record.clone()))
                .expect("fixture store room");
            expected.push(record);
        }
        world.stored.insert(top::Key::ForgeNumber, top::Stored::ForgeNumber { last: 9 }).expect("fixture number room");
        for _ in 0..2 {
            world.take_seen();
            world.restart();
            for record in &expected {
                assert_eq!(world.top.record(record.number), Some(record));
                assert!(world.seen().contains(&top::Request::ForgeKept(record.clone())));
            }
            let listed: Vec<_> = world.top.forges().rows.iter().map(|row| row.number).collect();
            assert_eq!(listed, [1, 2, 3]);
            assert_eq!(world.stored().get(&top::Key::ForgeNumber), Some(&top::Stored::ForgeNumber { last: 9 }));
        }
    }
}
