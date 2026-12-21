//! Child limits and checked route bounds.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::boxed::Box;
use jig_domain_core::accounts;
use jig_domain_core::authority;
use jig_domain_core::brief;
use jig_domain_core::fleet;
use jig_domain_core::notes;
use jig_domain_core::people;
use jig_domain_core::tasks;
use jig_domain_core::views;
use jig_domain_core::{Model, RunCharter, RunPolicy};
use skein_lib::Env;
use temper_engine_domain_forge as forge;
use temper_engine_domain_store::loads;

/// How many of the root's own facts wait to be drained.
pub const FACTS: u32 = 32;
/// A fresh run's transcript tail, in bytes, jig's small-profile figure; each
/// protocol-rendered turn shares this bound.
pub const TRANSCRIPT_TAIL_BYTES: u32 = 2048;

/// Effective carrier bounds for an agent assignment.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AssignmentLimits {
    /// Both Smith's owned charter and its encoded form must fit.
    pub charter_bytes: u64,
    /// A message and its sender, before Smith adds its separator.
    pub message_bytes: usize,
    /// Canonical host feedback for recovered answers, including the tool name.
    pub reply_bytes: u32,
    pub forge_rows: u32,
    pub forge_answer_bytes: u32,
}

/// Root bounds, taken at startup or as settings take effect.
/// `valid` checks child limits, edges and payload capacities.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    /// The most hand-offs one jig core decision routes, sibling continuations included:
    /// the bound of every drain within a step (skein/docs/foundation/programming-model.md, 3; 4.5).
    pub routes: u32,
    /// The admitted `clients.streams`; both watch rooms follow them.
    pub streams: u32,
    /// Admission watermark, in backlog entries (skein/docs/foundation/programming-model.md, 7.1).
    pub watermark: u32,
    /// Public admission bounds.
    pub public_watermark: u32,
    /// Public index bounds copied into the core.
    pub public: jig_domain_core::PublicIndexLimits,
    /// Retention horizons forwarded from the engine's jig limits.
    pub retention: jig_domain_core::RetentionLimits,
    pub waits: jig_domain_core::Figures,
    /// The byte budget for transcripts and turns.
    /// Past it, a due task’s activation waits: pacing, as the watermark is in entries.
    pub transcript_memory: u64,
    /// Per-commit store edges, payload byte bounds and journal admission counts.
    pub journal: JournalLimits,
    /// Assignment bounds, independent of stored run-policy and local reply sizes.
    pub assignment: AssignmentLimits,
    /// Paged store reads; every startup page must fit whole.
    pub loads: loads::Limits,
    /// Authentic task/funding room, also bounding root current-claim proof slots; transport
    /// evidence belongs to root.
    pub tasks: tasks::Limits,
    /// Deployment/project policy and finding room, supplied at startup.
    pub authority: authority::Limits,
    /// Identity, session and keyed request room.
    pub people: people::Limits,
    /// Worker attempts and unacknowledged turns.
    pub fleet: fleet::Limits,
    /// Maximum named decisions awaiting a turn or task end across live tasks.
    pub call_records: u32,
    /// Required task section gathering and cuts.
    pub brief: BriefLimits,
    /// Secret-free credential policy.
    pub accounts: accounts::Limits,
    /// Bounded notes indexes and pages kept by the core.
    pub notes: notes::Limits,
    /// Configured typed document construction bounds and served versions.
    pub documents: jig_domain_core::documents::DocumentLimits,
    /// Maximum configured templates accepted by the core.
    pub templates: u32,
    /// Configured policy byte budget, copied unchanged into the core.
    pub policy_bytes: u64,
    /// Configured settled-call byte budget, independent of journal capacity.
    pub call_answer_bytes: u32,
    /// The longest host answer the local agent takes, its `host_reply_text`;
    /// `None` in a process with no local agent's metadata.
    pub host_reply_bytes: Option<u32>,
    /// Settings history and value bounds parsed by jig.
    pub settings: jig_domain_core::settings::Limits,
    /// The deployment's `checkout.rerun_processes`, used to judge project landing settings.
    pub rerun_processes: u32,
    /// Forge connector subtree and its bounded outbox.
    pub forge: forge::Limits,
}

impl Limits {
    /// Replace just the root's live figures.
    #[must_use]
    pub const fn with_live_from(mut self, next: &Self) -> Self {
        self.forge = self.forge.with_live_from(&next.forge);
        self.rerun_processes = next.rerun_processes;
        self
    }
}

/// Root brief configuration, including temper's source and forge budgets.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BriefLimits {
    pub briefs: u32,
    pub sections: u32,
    pub parts: u32,
    pub read_bytes: u32,
    pub budgets: BriefBudgets,
    pub brief_bytes: u32,
    pub gather: skein_lib::Duration,
}

/// Byte ceilings for the root's core sections and its forge connector.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BriefBudgets {
    pub document: u32,
    pub task: u32,
    pub dependencies: u32,
    pub ci: u32,
    pub reviews: u32,
    pub pull: u32,
    pub attempts: u32,
    pub plan: u32,
    pub notes: u32,
    pub preferences: u32,
    pub now: u32,
    pub holdings: u32,
}

/// A task read's room: its worker's
/// reply bound, else the local agent's, within the core and journal bounds;
/// the documents' window where neither names one.
#[must_use]
pub fn task_read_room(limits: &Limits, reply: Option<u32>) -> u32 {
    match reply {
        None => limits.documents.text_bytes,
        Some(reply) => {
            let carrier = jig_domain_core::reads::run_task::answer_carrier_bound(&core_limits(limits))
                .expect("admitted task-read carrier fits u64");
            let journal = u64::from(limits.journal.transcript_bytes).saturating_sub(carrier);
            reply.min(limits.call_answer_bytes).min(u32::try_from(journal).expect("room is within u32 journal"))
        }
    }
}

#[must_use]
pub fn environment_core(env: &Env<Limits>) -> Env<jig_domain_core::Limits> {
    env.with(core_limits(&env.limits))
}

/// The store map's bytes at or above which new party work is refused, as
/// jig's `crates/jig-protocol-config/src/profile/standard.rs` sets it, within
/// the map budget of the profile temper's boxes take, until temper's
/// configuration names its own.
pub const FILL_MARK: u64 = 1_073_741_824;
/// The largest shipped client's watch room, the terminal's, above jig's
/// small profile's 4.
pub const WATCHES_PER_STREAM: u32 = 48;
/// Views for one admitted stream; `views_for` scales both watch rooms.
/// Live runs and provisional text retain jig's small profile's limits.
pub const VIEWS: views::Limits = views::Limits {
    runs: 4,
    watchers: WATCHES_PER_STREAM,
    watchers_per_party: WATCHES_PER_STREAM,
    subjects_per_change: 32,
    text_bytes: 65_536,
    facts: 32,
};

/// Both watch rooms follow the admitted streams; saturation makes `views::valid` refuse overflow.
#[must_use]
pub const fn views_for(streams: u32) -> views::Limits {
    let room = streams.saturating_mul(WATCHES_PER_STREAM);
    views::Limits { watchers: room, watchers_per_party: room, ..VIEWS }
}

/// The effective core bounds shared by the root and its store.
#[must_use]
pub fn core_limits(limits: &Limits) -> jig_domain_core::Limits {
    jig_domain_core::Limits {
        retention: limits.retention,
        waits: limits.waits,
        public: limits.public,
        routes: limits.routes,
        fill_mark: FILL_MARK,
        load_bytes: limits.loads.read_bytes,
        documents: limits.documents,
        templates: limits.templates,
        settings: limits.settings,
        connectors: 1,
        resume_bytes: limits.journal.transcript_bytes,
        run_bytes: limits.journal.run_bytes,
        policy_bytes: limits.policy_bytes,
        escalation_reason_bytes: limits
            .tasks
            .result_bytes
            .min(limits.journal.result_bytes)
            .min(limits.journal.transcript_bytes)
            .min(limits.people.words),
        tasks: limits.tasks,
        authority: limits.authority,
        load_slots: limits.loads.loads,
        call_records: limits.call_records,
        call_answer_bytes: limits.call_answer_bytes,
        people: people::Limits { spec_bytes: limits.tasks.spec_bytes, ..limits.people },
        fleet: limits.fleet,
        brief: brief_limits(&limits.brief),
        brief_parts: limits.brief.parts,
        brief_core_budgets: jig_domain_core::CoreBriefBudgets {
            tail: TRANSCRIPT_TAIL_BYTES,
            task: limits.brief.budgets.task,
            dependencies: limits.brief.budgets.dependencies,
            attempts: limits.brief.budgets.attempts,
            plan: limits.brief.budgets.plan,
            notes: limits.brief.budgets.notes,
            preferences: limits.brief.budgets.preferences,
            now: limits.brief.budgets.now,
            holdings: limits.brief.budgets.holdings,
        },
        accounts: limits.accounts,
        notes: limits.notes,
        views: views_for(limits.streams),
    }
}

/// One policy at its configured bound, including its largest owned row carrier.
/// `store::owned_bytes(Write::Save)` excludes the outer Record slot: project
/// policies add their name, while settings values add `ConfiguredPolicy` and a
/// single-item revision adds `Item` (`store/settings_bytes.rs`). Whole changes
/// still pass the existing request and per-write admission separately.
#[must_use]
pub fn policy_row_bound(limits: &Limits) -> Option<u64> {
    let project = limits.policy_bytes.checked_add(u64::try_from(people::NAME_BYTES).ok()?)?;
    let setting = limits
        .policy_bytes
        .checked_add(u64::try_from(size_of::<jig_domain_core::ConfiguredPolicy>()).ok()?)?
        .checked_add(u64::try_from(size_of::<jig_domain_core::settings::Item>()).ok()?)?;
    Some(project.max(setting))
}

#[must_use]
pub fn brief_limits(limits: &BriefLimits) -> brief::Limits {
    brief::Limits {
        briefs: limits.briefs,
        sections: limits.sections,
        read_bytes: limits.read_bytes,
        brief_bytes: limits.brief_bytes,
        gather: limits.gather,
    }
}

#[must_use]
pub fn payload_slots(limits: &Limits) -> Option<u32> {
    limits
        .fleet
        .turns
        .checked_add(limits.fleet.attempts)?
        .checked_mul(2)?
        .checked_add(limits.fleet.calls.checked_mul(2)?)
}

/// The watermark's default: the journal's unanswered commits plus the
/// outputs at its door, so that outputs waiting for release don't keep a
/// person's reads out (skein's programming-model.md, 7.1).
#[must_use]
pub const fn default_watermark(journal: &JournalLimits) -> u32 {
    journal.commits.saturating_add(journal.deliveries)
}

#[cfg(test)]
mod run_policy_tests;

#[must_use]
pub fn run_policy_bytes(policy: &RunPolicy) -> Option<u64> {
    if policy.call_timeout == skein_lib::Duration::ZERO
        || policy.model.name.is_empty()
        || policy.model.window == 0
        || policy.model.output == 0
        || policy.model.price_unit == 0
    {
        return None;
    }
    let mut bytes = u64::try_from(size_of::<RunCharter>())
        .ok()?
        .checked_add(skein_lib::len_u64(policy.instructions.len()))?
        .checked_add(skein_lib::len_u64(policy.model.name.len()))?
        .checked_add(
            skein_lib::len_u64(policy.alternatives.len()).checked_mul(u64::try_from(size_of::<Model>()).ok()?)?,
        )?;
    for model in &policy.alternatives {
        if model.name.is_empty() || model.window == 0 || model.output == 0 || model.price_unit == 0 {
            return None;
        }
        bytes = bytes.checked_add(skein_lib::len_u64(model.name.len()))?;
    }
    Some(bytes)
}

#[must_use]
pub fn run_carriers_bound(limits: &Limits) -> Option<u64> {
    u64::from(limits.tasks.contract_choices)
        .checked_mul(u64::try_from(size_of::<tasks::Verdict>()).ok()?)?
        .checked_add(
            u64::from(limits.tasks.authority_grants).checked_mul(u64::try_from(size_of::<tasks::Grant>()).ok()?)?,
        )?
        .checked_add(
            u64::from(limits.tasks.authority_grants)
                .checked_mul(u64::try_from(size_of::<tasks::ResourceScope>()).ok()?)?,
        )?
        .checked_add(
            u64::from(limits.tasks.authority_grants)
                .checked_mul(2)?
                .checked_mul(u64::from(limits.tasks.authority_segments))?
                .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?
        .checked_add(u64::from(limits.tasks.authority_bytes))?
        .checked_add(
            u64::from(limits.tasks.executor_kinds)
                .checked_mul(u64::try_from(size_of::<tasks::AuthorityExecutor>()).ok()?)?,
        )
}

#[must_use]
pub fn run_policy_bound(policy: &RunPolicy, limits: &Limits) -> Option<u64> {
    run_policy_bytes(policy)?.checked_add(run_carriers_bound(limits)?)?.checked_add(
        u64::from(tasks::MODELS).checked_mul(
            u64::try_from(size_of::<Option<u32>>())
                .ok()?
                .checked_add(u64::try_from(size_of::<authority::AccountBinding>()).ok()?)?,
        )?,
    )
}

#[must_use]
pub fn run_charter_bytes(charter: &RunCharter) -> Option<u64> {
    let mut bytes = run_policy_bytes(&charter.policy)?
        .checked_add(
            skein_lib::len_u64(charter.sources.len()).checked_mul(u64::try_from(size_of::<Option<u32>>()).ok()?)?,
        )?
        .checked_add(
            skein_lib::len_u64(charter.accounts.len())
                .checked_mul(u64::try_from(size_of::<authority::AccountBinding>()).ok()?)?,
        )?;
    match &charter.contract {
        tasks::Contract::Report { .. } | tasks::Contract::Job { .. } => {}
        tasks::Contract::Approval { state, .. } => bytes = bytes.checked_add(skein_lib::len_u64(state.len()))?,
        tasks::Contract::Verdict { choices } | tasks::Contract::Change { choices, .. } => {
            bytes = bytes.checked_add(
                skein_lib::len_u64(choices.len()).checked_mul(u64::try_from(size_of::<tasks::Verdict>()).ok()?)?,
            )?;
        }
    }
    bytes = bytes
        .checked_add(
            skein_lib::len_u64(charter.authority.grants.len())
                .checked_mul(u64::try_from(size_of::<tasks::Grant>()).ok()?)?,
        )?
        .checked_add(
            skein_lib::len_u64(charter.authority.note_resources.len())
                .checked_mul(u64::try_from(size_of::<tasks::ResourceScope>()).ok()?)?,
        )?
        .checked_add(
            skein_lib::len_u64(charter.authority.delegation.kinds.len())
                .checked_mul(u64::try_from(size_of::<tasks::AuthorityExecutor>()).ok()?)?,
        )?;
    for grant in &charter.authority.grants {
        bytes = bytes.checked_add(
            skein_lib::len_u64(grant.pattern.segments.len())
                .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?;
        for segment in &grant.pattern.segments {
            bytes = bytes.checked_add(skein_lib::len_u64(segment.len()))?;
        }
        let terminal = match &grant.pattern.last {
            tasks::Last::Exact(bytes) | tasks::Last::Open(bytes) => bytes.len(),
        };
        bytes = bytes.checked_add(u64::try_from(terminal).ok()?)?;
    }
    for scope in &charter.authority.note_resources {
        bytes = bytes.checked_add(
            skein_lib::len_u64(scope.pattern.segments.len())
                .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?;
        for segment in &scope.pattern.segments {
            bytes = bytes.checked_add(skein_lib::len_u64(segment.len()))?;
        }
        let terminal = match &scope.pattern.last {
            tasks::Last::Exact(bytes) | tasks::Last::Open(bytes) => bytes.len(),
        };
        bytes = bytes.checked_add(u64::try_from(terminal).ok()?)?;
    }
    Some(bytes)
}

#[must_use]
pub fn row_bound(limits: &Limits) -> Option<u64> {
    let tasks = limits.tasks;
    let mut bytes = u64::try_from(size_of::<tasks::TaskRecord>()).ok()?;
    for retained in [
        u64::from(tasks.spec_bytes),
        u64::from(tasks::HOLD_ACCOUNT_BYTES),
        u64::from(tasks.result_bytes).checked_mul(3)?,
        u64::from(tasks.inbox_bytes),
        u64::from(tasks.inbox_messages).checked_mul(u64::try_from(size_of::<tasks::Word>()).ok()?)?,
        // Saved names own their path segments and bytes, including the forge/repository pair.
        u64::from(tasks.saved_resources).checked_mul(
            u64::try_from(size_of::<tasks::SavedResource>())
                .ok()?
                .checked_add(
                    u64::from(tasks.authority_segments).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                )?
                .checked_add(u64::from(tasks.authority_bytes))?,
        )?,
        u64::from(tasks.parameters).checked_mul(u64::try_from(size_of::<tasks::Parameter>()).ok()?)?,
        u64::from(tasks.inputs)
            .checked_add(u64::from(tasks.dependencies).checked_mul(2)?)?
            .checked_add(u64::from(tasks.delegates))?
            .checked_mul(8)?,
        u64::from(tasks.contract_choices).checked_mul(u64::try_from(size_of::<tasks::Verdict>()).ok()?)?,
        u64::from(tasks.authority_grants).checked_mul(u64::try_from(size_of::<tasks::Grant>()).ok()?.checked_add(
            u64::from(tasks.authority_segments).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?)?,
        u64::from(tasks.authority_grants).checked_mul(
            u64::try_from(size_of::<tasks::ResourceScope>()).ok()?.checked_add(
                u64::from(tasks.authority_segments).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
            )?,
        )?,
        u64::from(tasks.authority_bytes),
        u64::from(tasks.executor_kinds).checked_mul(u64::try_from(size_of::<tasks::AuthorityExecutor>()).ok()?)?,
    ] {
        bytes = bytes.checked_add(retained)?;
    }
    let people = limits.people;
    Some(
        bytes
            .max(u64::from(people.identity_bytes))
            .max(u64::from(people.words))
            // A retained change and its queued copies own both whole word fields.
            .max(
                u64::from(tasks.spec_bytes)
                    .checked_mul(2)?
                    .checked_add(u64::try_from(size_of::<forge::ChangeRow>()).ok()?)?
                    .checked_add(skein_lib::len_u64(2 * forge::LOGGED_TITLE_BYTES))?
                    .checked_add(u64::from(forge::EFFECT_ACCOUNT_BYTES))?
                    .checked_add(u64::from(tasks::HOLD_ACCOUNT_BYTES))?,
            )
            .max(u64::from(limits.forge.client.answer_bytes))
            .max(u64::from(people.holdings).checked_mul(u64::try_from(size_of::<people::Holding>()).ok()?)?),
    )
}

/// Whether the root's entrance limits are representable, agree with its children
/// and satisfy their validity predicates.
/// Startup refuses limits it rejects.
#[must_use]
pub fn valid(limits: &Limits) -> bool {
    let Some(brief_fetches) = brief_fetches(limits) else {
        return false;
    };
    let Some(row) = row_bound(limits) else { return false };
    if limits.watermark == 0
        || limits.transcript_memory == 0
        || limits.brief.parts == 0
        || limits.brief.gather == skein_lib::Duration::ZERO
        || limits.forge.brief_sections < brief_fetches
        || limits.forge.brief_bytes < limits.brief.read_bytes
        || limits.forge.named_calls < limits.call_records
        || limits.call_records == 0
        || limits.loads.loads < 2
        || limits.loads.rows < 2
        || limits.journal.result_bytes < limits.brief.brief_bytes
        || limits.forge.client.op_bytes < limits.tasks.result_bytes
        || limits.journal.result_bytes < limits.tasks.result_bytes
        || limits.journal.result_bytes < limits.people.words
        || limits.people.inbox_entries == 0
        || u64::from(limits.journal.transcript_bytes) < row
    {
        return false;
    }
    jig_domain_core::valid(&core_limits(limits))
        && forge::valid(&limits.forge)
        && loads::valid(&limits.loads)
        && journal_valid(&limits.journal)
        && jig_domain_core::settings::revision_bound(&core_limits(limits)).is_some()
        && jig_domain_core::reads::answer_bound(&core_limits(limits), &[]).is_some()
        && payload_slots(limits).is_some()
        && limits.call_records.checked_add(limits.tasks.tasks).is_some()
        && inbox_slots(limits).is_some()
}

fn brief_fetches(limits: &Limits) -> Option<u32> {
    limits.brief.briefs.checked_mul(limits.brief.sections)?.checked_mul(2)
}
fn inbox_slots(limits: &Limits) -> Option<u32> {
    limits.tasks.tasks.checked_mul(2)?.checked_add(limits.tasks.inbox_messages)
}

/// Store edges and admission bounds supplied by the root, immutable across
/// journal calls. Its journal is uncapped.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct JournalLimits {
    /// The store's commits in flight: sent and unanswered, an edge enforced
    /// by the root. Also counted in the default admission watermark.
    pub commits: u32,
    /// Held-delivery count retained in root configuration; the root's uncapped journal
    /// does not use it for admission.
    pub held: u32,
    /// Maximum unique writes per commit, including its automatically saved deployment header; a
    /// decision has one fewer slot.
    pub writes: u32,
    /// The door's outputs, counted in the admission watermark's default; no decision's cap.
    pub deliveries: u32,
    /// Maximum transcript bytes or deep owned bytes in a wrapped child row; excess writes return
    /// ownership.
    pub transcript_bytes: u32,
    /// Maximum owned result text or assignment section text admitted to a held delivery.
    pub result_bytes: u32,
    /// Maximum deeply owned run charter bytes in a held assignment.
    pub run_bytes: u32,
}

/// Whether the journal's store and admission limits are usable.
/// Commits, writes, deliveries and run bytes must be nonzero; one write slot
/// is reserved for the deployment header. Heap sums do not constrain admission.
#[must_use]
pub const fn journal_valid(limits: &JournalLimits) -> bool {
    limits.commits != 0 && limits.writes != 0 && limits.deliveries != 0 && limits.run_bytes != 0
}
