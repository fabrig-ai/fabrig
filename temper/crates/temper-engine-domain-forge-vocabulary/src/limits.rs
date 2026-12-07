//! Bounded connector top state (domain/root.md, section 9;
//! protocol/configuration/limits.md).

/// GitHub App slugs become bot logins with this suffix (setup/lifecycle.rs).
pub const BOT_LOGIN_SUFFIX: &[u8] = b"[bot]";
/// Bounds `stopped_text`'s Debug: skein `connection::Stopped` is fixed-shape (boundary.rs:109–151).
pub const STOPPED_TEXT_BYTES: u64 = 128;

/// Last connect diagnostics are at most 256 UTF-8 bytes (client/forge/deployment.md).
pub const CONNECT_WHY_BYTES: usize = 256;

/// Admin connects carry names checked at the wire ceiling, independently of the engine's setup name limit.
pub const FIRST_NAME_BYTES: u32 = 1024;

use jig_domain_core_vocabulary::waits::Figures;

/// Figures for a forge used without a core. The root supplies its own instead.
pub const STANDALONE_WAIT_FIGURES: Figures = Figures {
    question: skein_lib::Duration::from_secs(2 * 3600),
    party: skein_lib::Duration::from_secs(8 * 3600),
    news: skein_lib::Duration::from_secs(24 * 3600),
    host: skein_lib::Duration::from_secs(2 * 3600),
    account: skein_lib::Duration::from_secs(2 * 3600),
    step: skein_lib::Duration::from_secs(30 * 60),
    room: skein_lib::Duration::from_secs(30 * 60),
    sign_off: skein_lib::Duration::from_secs(24 * 3600),
};

/// Capacity of each durable top table and its child.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    /// Forges kept at most (temper/docs/design/protocol/forge/README.md, 6).
    pub forges: u32,
    pub repositories: u32,
    pub tasks: u32,
    pub holds: u32,
    /// Deployment ceiling for a hook or hook job, in milliseconds.
    pub hook_timeout_max_ms: u32,
    /// The live copies one person may hold in a project.
    pub live_copies_per_person: u16,
    /// A role file's maximum budget per period, in spend units.
    pub role_budget: u64,
    /// A goal's reds (temper/docs/design/domain/forge/reds.md, 7).
    pub branch_reds: u32,
    pub red_key_bytes: u32,
    pub subscriptions: u32,
    pub entries: u32,
    /// Connector payloads of live named calls, priced independently of outbox entries.
    pub named_calls: u32,
    pub changes: u32,
    pub issues: u32,
    pub resources_per_task: u32,
    pub paths_per_subscription: u32,
    pub name_bytes: u32,
    /// Authority name depth, supplied from `authority.segments` by the root.
    pub authority_segments: u32,
    /// From the root's `authority.segment_bytes`, for landing rule patterns.
    pub authority_segment_bytes: u32,
    pub output: u32,
    pub facts: u32,
    pub adoptions: u32,
    /// Repositories being made or failed (temper/docs/design/domain/forge/adoption.md, 9).
    pub makings: u32,
    pub applications: u32,
    /// Durable member address bindings (protocol/sign-in.md, 5).
    pub bindings: u32,
    pub collaborators: u32,
    /// Live landing procedure rows (domain/landing.md, 12).
    pub landings: u32,
    pub landing_members: u32,
    /// The deployment's `checkout.rerun_processes`, for project landing files.
    pub rerun_processes: u32,
    /// Judged landings retained per repository (domain/after-landing-storage.md, 1).
    pub landings_kept: u32,
    /// Landings retained until every following tier judges them (domain/after-landing-storage.md, 1).
    pub landings_pending: u32,
    /// Queued rows and recent landed changes in the changes document (client/forge/records.md).
    pub changes_rows: u32,
    pub changes_landed: u32,
    /// Recent landed changes into the adopted landing branch (client/forge/records.md, 9).
    pub changes_landed_default: u32,
    pub gates: u32,
    pub receipts_per_gate: u32,
    pub ignored_paths: u32,
    pub key_entries: u32,
    pub key_path_bytes: u32,
    pub trees_in_flight: u32,
    pub tiers: TierLimits,
    /// Project judge tables retained beside committed policy.
    pub judge_projects: u32,
    /// Retained decided and asked rows per project (temper/docs/design/domain/forge/attention.md, 5).
    pub decided_per_project: u32,
    /// Retained findings per project (temper/docs/design/domain/findings.md, 9).
    pub findings_per_project: u32,
    /// Whole-change history retention (temper/docs/design/domain/landing-history.md, 6).
    pub history_days: u32,
    pub history_events: u64,
    // Chat file bounds (temper/docs/design/domain/copies/files.md, 6).
    pub chat_file_bytes: u32,
    pub chat_waiting_files: u32,
    pub chat_waiting_bytes: u32,
    pub chat_incoming_seconds: u32,
    pub chat_hand_files: u32,
    pub chat_hand_bytes: u32,
    pub chat_kept_files: u32,
    pub chat_kept_bytes: u32,
    /// Criteria in each deployment or project judge table.
    pub judge_criteria: u32,
    /// Rules per scope, configured by `forge.landing_rules` (protocol/configuration/settings-kinds.md, 1).
    pub landing_rules: u32,
    /// A project's follows and their bounded work (temper/docs/design/domain/forge/follows.md, 10).
    pub follows: u32,
    /// A project dependency (temper/docs/design/domain/forge/dependencies.md, 2).
    pub dependencies: u32,
    pub follow_paths: u32,
    pub follow_queue: u32,
    pub follow_merge: u32,
    pub follow_commits: u32,
    pub follow_files: u32,
    pub follow_message_bytes: u32,
    pub follow_skips: u32,
    pub follow_reason_bytes: u32,
    /// Pages and answer bytes per walk of two trees.
    pub tree_reads: u32,
    pub tree_bytes: u64,
    /// Roles supplied from jig's `authority.roles`.
    pub roles: u32,
    /// Pending proposals of settings, supplied from jig's `settings.proposals`.
    pub setting_proposals: u32,
    /// Revisions whose replaced values are retained, supplied from jig's `settings.history`.
    pub setting_history: u32,
    /// Connector brief sections gathering concurrently.
    pub brief_sections: u32,
    /// Maximum bytes retained for one gathered brief section.
    pub brief_bytes: u32,
    pub issue_policy: temper_engine_domain_forge_issues::Limits,
    /// The same wait figures as the core (domain/forge/waits.md, 2).
    pub waits: Figures,
    pub change_policy: temper_engine_domain_forge_change::Limits,
    pub queue_window: skein_lib::Duration,
    /// Gap between sittings (temper/docs/design/domain/forge/attention.md, 2).
    pub sitting: skein_lib::Duration,
    pub client: skein_forge_client::Limits,
}

impl Limits {
    pub const STOCK_HOOK_TIMEOUT_MAX_MS: u32 = 3_600_000;
    pub const HOOK_TIMEOUT_MAX_MS_RANGE: core::ops::RangeInclusive<u32> = 1_000..=86_400_000;
    pub const STOCK_LIVE_COPIES_PER_PERSON: u16 = 16;
    pub const STOCK_ROLE_BUDGET: u64 = 10_000;
    pub const LIVE_COPIES_PER_PERSON_RANGE: core::ops::RangeInclusive<u16> = 1..=1_024;

    /// The ceiling for worker items and hook job deadlines, rounded up to seconds.
    #[must_use]
    pub const fn hook_ceiling_seconds(&self) -> u32 {
        self.hook_timeout_max_ms.div_ceil(1_000)
    }

    /// Replace the live figures without changing any table bounds.
    #[must_use]
    pub const fn with_live_from(mut self, next: &Self) -> Self {
        self.hook_timeout_max_ms = next.hook_timeout_max_ms;
        self.live_copies_per_person = next.live_copies_per_person;
        self.role_budget = next.role_budget;
        self.rerun_processes = next.rerun_processes;
        self
    }

    /// A person's devices (temper/docs/design/domain/forge/being-told.md, 1).
    #[must_use]
    pub const fn devices(&self) -> u32 {
        self.bindings.saturating_mul(crate::DEVICES)
    }
    /// Retained decided and asked rows in the family (temper/docs/design/domain/forge/attention.md, 5).
    #[must_use]
    pub const fn findings(&self) -> u32 {
        self.judge_projects.saturating_mul(self.findings_per_project)
    }
    #[must_use]
    pub const fn decided(&self) -> u32 {
        self.judge_projects.saturating_mul(self.decided_per_project)
    }
    /// Eight times members times projects, saturating (temper/docs/design/domain/forge/attention.md, 1).
    #[must_use]
    pub const fn dismissed(&self) -> u32 {
        self.bindings.saturating_mul(self.judge_projects).saturating_mul(8)
    }
}

/// Per-repository tiers and reported failures (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TierLimits {
    pub tiers: u32,
    pub failing_tests: u32,
    pub test_id_bytes: u32,
}

/// Whether entrance limits are coherent and retained row counts fit their types.
/// Names and gates fit the panel; client admissions cover the top's rows.
/// Reconciliation and landing capacities must be representable
/// (temper/docs/design/domain/forge/adoption.md and temper/docs/design/domain/forge/change/README.md and temper/docs/design/domain/forge/effects.md, section 2).
/// Internal output envelopes and retained heap sums do not constrain admission.
#[must_use]
pub fn valid(l: &Limits) -> bool {
    if l.tiers.tiers == 0
        || l.tiers.failing_tests == 0
        // The store's failure and flake lists hold at most 1024 test ids.
        || l.tiers.failing_tests > 1024
        || l.tiers.test_id_bytes == 0
        || match crate::tiers::posting_comments(l) { Some(bound) => bound > 8192, None => true }
        || l.history_days == 0
        || l.history_days > 3650
        || l.history_events == 0
        || l.findings_per_project == 0
        || l.judge_projects.checked_mul(l.findings_per_project).is_none()
        || l.decided_per_project == 0
        || l.judge_projects.checked_mul(l.decided_per_project).is_none()
        || l.forges == 0
        || l.repositories == 0
        || l.tasks == 0
        || l.holds == 0
        || !Limits::HOOK_TIMEOUT_MAX_MS_RANGE.contains(&l.hook_timeout_max_ms)
        || !Limits::LIVE_COPIES_PER_PERSON_RANGE.contains(&l.live_copies_per_person)
        || l.role_budget == 0
        || l.branch_reds == 0
        || l.branch_reds > 256
        || l.red_key_bytes == 0
        || l.red_key_bytes > 512
        || l.branch_reds.checked_mul(l.holds).is_none()
        || l.subscriptions == 0
        || l.entries == 0
        || l.resources_per_task == 0
        || l.name_bytes == 0
        || l.name_bytes > crate::PANEL_NAME_BYTES
        || l.change_policy.gates > crate::PANEL_GATES
        || skein_lib::usize_of(l.change_policy.questions) >= temper_engine_domain_forge_change::QUESTIONS_OPEN
        || l.change_policy.tasks == 0
        || l.queue_window == skein_lib::Duration::ZERO
        || l.sitting == skein_lib::Duration::ZERO
        || l.makings == 0
        || l.makings > 64
        || l.adoptions == 0
        || l.applications == 0
        || l.collaborators == 0
        || l.landings_kept == 0
        || l.landings_pending == 0
        || match l.landings_kept.checked_add(l.landings_pending) { Some(count) => count > 256, None => true }
        || l.changes_rows == 0
        || l.changes_rows > 32
        || l.changes_landed == 0
        || l.changes_landed > 32
        || l.changes_landed_default == 0
        || l.changes_landed_default > crate::landing_log::SHOWN_RECENT_LANDINGS
        || l.landings == 0
        || l.landing_rules == 0
        || crate::follows::capacity(l).is_none()
        || l.follows == 0
        // The follows document carries at most 256 dependencies.
        || l.dependencies == 0
        || l.dependencies > 256
        || l.follow_paths == 0
        || l.follow_paths > 256
        || l.follow_queue == 0
        || l.follow_merge == 0
        || l.follow_commits == 0
        || l.follow_files == 0
        || l.follow_message_bytes == 0
        || l.follow_skips == 0
        || l.follow_reason_bytes == 0
        || l.tree_reads == 0
        || l.tree_bytes == 0
        || l.landing_rules.saturating_mul(l.roles).saturating_mul(2) > 8192
        || l.client.inbox > 256
        || l.brief_sections == 0
        || l.brief_bytes == 0
        || !skein_forge_client::valid(&l.client)
        || l.repositories > l.client.repositories
        // The top's entries, held ones included, are the client's only
        // makes, so a held entry made again always finds the client's room.
        || l.entries > l.client.entries
        || l.holds > l.client.resources
        || crate::reconcile::capacity(l).is_none()
        || !crate::landing::valid(l)
    {
        return false;
    }
    true
}

/// Whether the connection owner's installation row count fits its table capacity.
pub const fn connection_valid(forges: u32, installations: u32) -> bool {
    forges.checked_mul(installations).is_some()
}
