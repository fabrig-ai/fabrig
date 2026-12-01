//! Effect identities, descriptions and verdicts (jig/docs/design/domain/connectors.md, 2).

use crate::ops::{AuthorityExecutor, CallKey, Ending, Party, Proposal};
use crate::resources::SavedResource;
use alloc::boxed::Box;
use skein_lib::{ReplyTo, Token, Wall};

/// The purpose fixes the key independently of retry or outbox numbering.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectPurpose {
    Call {
        attempt: u64,
        completion: u32,
        position: u32,
    },
    Procedure {
        purpose: u64,
    },
    /// A connector's stable goal projection purpose.
    Projection {
        purpose: u64,
    },
}

/// Full deployment identity and the effect's stable purpose.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EffectKey {
    pub deployment: [u8; 16],
    pub task: u64,
    pub origin: EffectPurpose,
    pub purpose: u64,
}

/// What a connector's effect does to its resource.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectForm {
    Creation,
    Transition,
    Set,
}

/// Promise available after an effect's uncertain outcome.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Recovery {
    Keyed,
    Conditional,
    Idempotent,
    Unrecoverable,
}

/// One connector's declared effect kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EffectKind {
    pub kind: u16,
    pub form: EffectForm,
    pub recovery: Recovery,
    pub waits_for_dependencies: bool,
}

/// The inspectable part of a connector-owned effect.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EffectDescription {
    /// Connector number assigned by the application root.
    pub connector: u16,
    /// Stable purpose within the asking task.
    pub purpose: u64,
    /// Authority's resource and state description.
    pub effect: Effect,
}

/// Why a described effect was not admitted, including refusals before authority checked it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectRefusal {
    Authority,
    Obsolete,
    Description,
    Capacity,
    Dependencies,
    Proposal,
    Unavailable,
}

/// An outbox terminal or uncertain write.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OutboxOutcome {
    Made,
    Failed,
    Withdrawn,
    /// A person settled an uncertain effect as not made.
    NotMade,
    Uncertain,
    /// The connector cannot safely retry this entry; a person must resolve it.
    Held {
        entry: u64,
    },
}

/// Ordered from least to most strict: deciding never clears a fact failure.
/// Terminal result of one pure check, ordered by severity; it neither executes the action nor
/// commits a durable decision. (domain/authority-checks.md, section 1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Answer {
    /// Checks permit the action; the caller still owns execution and atomic commitment.
    Allow,
    /// Required facts, budget, account or writer condition are not ready; no action is authorized
    /// yet.
    Wait,
    /// Task authority is insufficient but hard ceilings permit seeking an eligible accepter.
    Propose,
    /// A hard requirement, admission bound or permission failed.
    Refuse,
}

/// Authority layer that supplied a ceiling or permission for a finding. (domain/authority.md, section 6, and domain/authority-checks.md, section 1
/// ).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    /// The acting or creating task's authority.
    Task,
    /// The root-verified person's project role.
    Role,
    /// The live project's ceiling.
    Project,
    /// Immutable deployment rules.
    Deployment,
}

/// Fixed-size reason emitted by a pure check into caller-reserved bounded room; multiple
/// independent reasons may accompany one answer. (domain/authority-checks.md, section 1, and domain/authority.md, sections 9–10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Finding {
    /// Input shape or payload exceeds admission limits.
    Oversized,
    /// No live policy exists for the named project.
    UnknownProject,
    /// The live policy has no named role.
    UnknownRole,
    /// Componentwise authority deficits against this source.
    Authority {
        /** Authority layer against which this condition failed. */
        source: Source,
        /** Independent component deficits against that source. */
        lacks: Lacks,
        /** The first missing delegated executor, when named by the check. */
        executor: Option<AuthorityExecutor>,
    },
    /// A child executor or its closer is not permitted by this source.
    Executor {
        /** Authority layer against which this condition failed. */
        source: Source,
        /** The missing executor; absent in older stored findings. */
        executor: Option<AuthorityExecutor>,
    },
    /// Aggregate lifetime task capacity does not fit this source.
    Tasks {
        /** Authority layer against which this condition failed. */
        source: Source,
    },
    /// Aggregate reserved spend does not fit this source.
    Spend {
        /** Authority layer against which this condition failed. */
        source: Source,
    },
    /// Required accounting or aggregate arithmetic is unrepresentable.
    Arithmetic,
    /// Offered run budget is not above the minimum or available funding is insufficient.
    RunBudget,
    /// Offered run budget exceeds deployment or task authority cap.
    RunCap,
    /// Task deadline is past the supplied wall time.
    Deadline,
    /// A required model account is unusable.
    Account,
    /// A written resource is held by another task or has a pending hold.
    Writer,
    /// Configured family is absent from an applicable authority value.
    Tool,
    /// This source has no grant covering the requested operation.
    Grant {
        /** Authority layer against which this condition failed. */
        source: Source,
    },
    /// The effect's maximum price exceeds funding available at this source.
    Price { source: Source },
    /// The adopted resource is context only or current access forbids a write.
    ResourceAccess,
    /// A connector reports a resource unavailable in the project.
    ResourceUnavailable,
    /// The caller has no verified standing to message the task.
    Reference,
    /// The note scope is absent from this source.
    Scope {
        /** Authority layer against which this condition failed. */
        source: Source,
    },
    /// A pinned required fact is missing, unknown or pending.
    Required { judge: Judge },
    /// A matching pinned required fact failed.
    Failed { judge: Judge },
    /// The effect kind cannot guard a requirement marked as requiring a guard.
    Unguarded { judge: Judge },
    /// The person's role does not allow this request kind.
    Unpermitted,
    /// The person's role may not accept this proposal kind.
    Undecidable,
    /// A funding request's pool budget exceeds the role's period ceiling.
    PeriodSpend,
}

/// A connector's current write relationship for this exact effect. Participating writes are
/// permitted as a participant, subject to the same grant and requirement checks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectAccess {
    Owned,
    Participant,
    Context,
    Unavailable,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EffectResource {
    pub name: Name,
    pub access: EffectAccess,
}

/// A read or effect of one connector, pinned to the state it names.
/// Root-translated connector read or effect with a literal resource and exact state pin, bounded on
/// admission. (domain/authority-checks.md, section 1.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Effect {
    pub connector: u16,
    /// Requested exact kind; grant implications do not remove requirements on this kind.
    pub kind: u16,
    /// Full literal resource name, bounded by segment and byte limits.
    pub name: Name,
    pub state: [u8; 32],
    /// Maximum deployment-unit charge, posted in the effect's deciding commit.
    pub price: Option<u64>,
    /// Connector-verified current access to the resource and object being written.
    pub access: EffectAccess,
    /// Other resources touched by this same effect, each with its own current access.
    pub additional: Box<[EffectResource]>,
    /// Judges this effect kind's condition checks when it is applied.
    pub guards: Box<[Judge]>,
}

/// A connector's judgement for the exact state of the checked effect.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Verdict {
    /// The requirement held when judged.
    Met,
    /// The judge cannot yet say whether it holds.
    Wait,
    /// The requirement failed.
    Refuse,
}

/// Every independent component that failed; a check can name all of them
/// in one bounded finding without losing the stricter answer.
/// Independent component deficits summarized in one fixed-size value; ordering is permission
/// inclusion, not structural equality. (domain/authority.md, sections 4–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "these are independent component deficits, not lifecycle state")]
pub struct Lacks {
    pub tools: bool,
    /// Some requested grant is not covered.
    pub grants: bool,
    pub executors: bool,
    /// Requested lifetime task capacity does not fit.
    pub tasks: bool,
    /// Requested descendant depth does not fit.
    pub depth: bool,
    /// Requested spend does not fit current available funding or authority.
    pub spend: bool,
    /// Requested deadline is later than permitted.
    pub deadline: bool,
    pub notes: bool,
    /// Some requested model is not among the other's.
    pub models: bool,
}

impl Lacks {
    /// Pure query returning whether this bounded value has no entries or deficits; emits no output
    /// and allocates nothing.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        !(self.tools
            || self.grants
            || self.executors
            || self.tasks
            || self.depth
            || self.spend
            || self.deadline
            || self.notes
            || self.models)
    }
}

/// A judge selected by policy. Its parameters name configuration held by that connector.
/// (domain/authority.md, section 10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Judge {
    pub connector: u16,
    pub requirement: u16,
    pub parameters: u32,
}

/// A connector's resource path. Bytes and segment boundaries are literal:
/// empty segments are permitted, with no parsing or normalization here.
/// Owned literal resource segments; callers admit segment count and bytes before value queries
/// that do not perform admission themselves. (domain/authority.md, sections 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Name {
    /// Literal ordered segments, bounded by `Limits::segments` and `Limits::segment_bytes` when
    /// admitted.
    pub segments: Box<[Box<[u8]>]>,
}

/// Who requested the connector-owned effect and when a call must answer.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum EffectOrigin {
    /// A connector-owned goal projection, independent of executable task grants.
    Projection {
        goal: u64,
        entry: Option<u64>,
    },
    Call {
        to: ReplyTo,
        key: CallKey,
        deadline: Wall,
    },
    /// An explicit proposal keeps its connector payload without making it.
    Propose {
        to: ReplyTo,
        key: CallKey,
        reason: Box<[u8]>,
        as_holder: bool,
    },
    /// A holder decision already authenticated by the core's proposal route.
    Accept {
        to: ReplyTo,
        key: Option<CallKey>,
        proposal: Box<Proposal>,
        by: Party,
    },
    Procedure {
        task: u64,
        step: u64,
        entry: Option<u64>,
    },
}

impl EffectOrigin {
    #[must_use]
    pub fn task(&self) -> u64 {
        match self {
            Self::Projection { goal, .. } => *goal,
            Self::Call { key, .. } | Self::Propose { key, .. } => key.task,
            Self::Accept { proposal, .. } => proposal.proposer,
            Self::Procedure { task, .. } => *task,
        }
    }
}

/// Root-verified writer-hold relationship for a run's written resource; authority performs no
/// ownership discovery. (domain/authority-checks.md, section 1.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Writer {
    /// Hold belongs to the running task.
    Task,
    /// Hold belongs to a root-verified ancestor of the running task.
    Ancestor,
    /// Hold is unresolved; run admission waits.
    Pending,
    /// Another task holds the writer; run admission waits.
    Other,
}

/// One workspace resource and its connector-verified writer relationship, admitted under run write/name
/// limits. (domain/authority-checks.md, section 1.3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Write {
    /// Written resource and required connector kind, including saved workspace writes.
    pub effect: Effect,
    /// Connector-verified current writer hold.
    pub held: Writer,
}

/// Numbering for a connector's own outbox, in the deployment's row order.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum EntryNumbers {
    /// Reserve a candidate without advancing the deployment's rows.
    Reserve { request: Token },
    /// Allocate a number even if the connector makes no entry.
    Take { request: Token },
    /// Take a previously reserved candidate as an outbox entry.
    Kept { entry: u64 },
    /// After routing drains, ask what reserved ceiling can be trimmed.
    Review,
    /// The highest candidate still held through that ceiling, or zero if none.
    Held { last: u64 },
}

/// What the engine asks of an effect connector.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Notification in the requesting step; `None` means no number was available.
    EntryNumbered { request: Token, entry: Option<u64> },
    /// Notification of the reserved ceiling, only if it is ahead of the allocated rows.
    EntryCandidateCeiling { through: u64 },
    /// Notification: the owner under which to stage the requested effect; no answer.
    Owner { request: Token, owner: Token },
    /// Judgement: describe this effect, answered by `Up::Described`, `Up::Refused` or `Up::Busy`.
    Describe { owner: Token },
    /// Judgement: describe the kept proposal's effect, answered by `Up::Described`, `Up::Refused` or `Up::Busy`.
    DescribeProposal {
        owner: Token,
        proposal: u64,
        /// The proposing run's call, absent for a procedure proposal.
        call: Option<CallKey>,
    },
    /// Judgement: judge the requirement for this state and resources, answered by `Up::Verdict`.
    Judge { owner: Token, judge: Judge, state: [u8; 32], resources: Box<[Name]>, roster: crate::settings::Roster },
    /// Notification: keep the effect under its outbox key; no answer.
    Keep {
        owner: Token,
        entry: u64,
        task: u64,
        key: EffectKey,
        project: Option<u32>,
        roster: Option<crate::settings::Roster>,
    },
    /// Notification: keep the effect under its proposal number; no answer.
    KeepProposal { owner: Token, proposal: u64, task: u64, project: u32 },
    /// Notification: drop the effect with its reason and findings; no answer.
    Drop {
        owner: Token,
        answer: Answer,
        findings: Box<[Finding]>,
        why: EffectRefusal,
        roster: Option<crate::settings::Roster>,
    },
    /// The answer to `Up::ProjectRoster` in the same step; `None` for an unknown project.
    ProjectRoster { request: Token, facts: Option<crate::settings::Roster> },
    /// Notification: the lowest-numbered live agent task of this charter and label in this project,
    /// when it changes and at restoration. `None` clears the holder for this triple; no answer.
    CharterHolder { project: u32, charter: u32, label: u32, task: Option<u64> },
    /// Notification: drop a terminal proposal's effect; no answer.
    DropProposal { proposal: u64 },
    /// Operation that ends later: resolve an uncertain entry, answered by `Up::Outbox`.
    Resolve { entry: u64, again: bool },
    /// Operation that ends later: settle a closing task's effects, answered by `Up::Closed`.
    Close { task: u64, root: u64, ending: Ending },
    /// Operation that ends later: release a closing task's holds through the entry, answered by `Up::Released`.
    Release { task: u64, root: u64, ending: Ending, entry: u64, saved: Box<[SavedResource]> },
}

/// An effect connector's answers, outbox outcomes and effect starts.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// Consult the project's current members; answered by `Ask::ProjectRoster`.
    ProjectRoster { request: Token, project: u32 },
    /// Number or report the connector's own outbox entries.
    EntryNumbers(EntryNumbers),
    /// The effect's description.
    Described { owner: Token, description: Box<EffectDescription> },
    /// The effect description was refused.
    Refused { owner: Token },
    /// The effect description could not be made this time.
    Busy { owner: Token },
    /// A requirement's verdict for the given state.
    Verdict { owner: Token, judge: Judge, verdict: Verdict, at: Wall, guarded: bool, state: [u8; 32] },
    /// An outbox entry's outcome, including the resolution of an uncertain entry.
    /// `account` gives the connector's words for any hold the outcome brings.
    Outbox { entry: u64, task: u64, outcome: OutboxOutcome, account: Option<Box<[u8]>> },
    /// A closing task's effects are settled.
    Closed { task: u64 },
    /// A closing task's holds are released.
    Released { task: u64 },
    /// Unasked: obtain an owner before staging an effect.
    Owner { request: Token },
    /// Unasked: start an effect for a procedure step or projection.
    Start { owner: Token, origin: EffectOrigin },
}
