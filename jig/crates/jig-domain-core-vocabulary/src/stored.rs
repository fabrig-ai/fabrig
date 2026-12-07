//! The core's durable run and call identities (domain/engine/decisions.md, 1.4 and domain/engine/executors.md).

pub use jig_domain_contract::ops::CallKey;
pub use jig_domain_link::{
    OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};

pub mod fit;
mod refusals;
#[cfg(test)]
mod tests;

pub use refusals::{CallRefusal, RefusalContext};

use crate::{Deployment, Limits};

/// Owner of a retained named-call answer when the call is asked again.
#[derive(Debug)]
pub enum CallReplay {
    /// The core kept the whole answer in its own vocabulary.
    Core(CallPart),
    /// The numbered connector kept the answer under the same key.
    Connector { connector: u16 },
}
use alloc::boxed::Box;
use skein_lib::Wall;

/// The reader a message passed to, and the task that did not read it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MessagePass {
    pub addressed: u64,
    pub reader: jig_domain_tasks::Party,
    pub question: bool,
}

impl MessagePass {
    fn valid(self, deployment: &Deployment) -> bool {
        self.addressed != 0
            && self.addressed <= deployment.tasks
            && match self.reader {
                jig_domain_tasks::Party::Task(task) => task != 0 && task <= deployment.tasks && task != self.addressed,
                jig_domain_tasks::Party::Person(person) => person != 0 && person <= deployment.people,
                jig_domain_tasks::Party::Deployment { .. } => false,
            }
    }
}

/// The core's retained part of a named call answer. A connector owns its
/// answer; the core keeps only its number, while it keeps complete
/// answers for calls routed among its children (domain/engine/executors-tools.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CallPart {
    /// The application made one card and linked it to a held question.
    Carded {
        asker: u64,
        question: u64,
        task: u64,
    },
    /// The application could not make a card for this question.
    CardRefused {
        question: u64,
        why: jig_domain_tasks::CardRefusal,
    },
    SettingsRefused(jig_domain_people::Refusal),
    /// A placed hold can be released only by its owner (domain/tasks/lifecycle-holds.md, 2).
    HoldOwner {
        task: u64,
        hold: u64,
        revision: u64,
        owner: jig_domain_people::HoldOwner,
    },
    /// A release must name again exactly when its effect is uncertain.
    Again {
        task: u64,
        required: bool,
    },
    /// An escalation release exceeded this holder's authority and passed up.
    PassedUp {
        task: u64,
    },
    /// A control committed; the spec revision a following amendment names.
    Revised {
        task: u64,
        revision: u64,
    },
    /// The named revision moved; the caller must decide against this value.
    Moved {
        task: u64,
        now: jig_domain_people::Moved,
    },
    /// An effect kept in the same decision; its settled connector answer may follow.
    Effect {
        connector: u16,
        entry: u64,
        deadline: Wall,
        outcome: Option<crate::effects::connector::OutboxOutcome>,
    },
    /// The application connector owns the answer.
    Connector {
        connector: u16,
    },
    /// The core denied a connector effect after checking its authority.
    EffectDenied {
        answer: jig_domain_authority::Answer,
        findings: Box<[jig_domain_authority::Finding]>,
    },
    /// A waiting effect was refused by its task's current dependencies.
    EffectRefused(jig_domain_tasks::Problem),
    /// A named engine tool was refused before serving it, with the missing authority.
    ToolDenied {
        answer: jig_domain_authority::Answer,
        findings: Box<[jig_domain_authority::Finding]>,
    },
    /// One held descendant decision reached its semantic terminal.
    EscalationDecided {
        task: u64,
        revision: u64,
        outcome: jig_domain_tasks::EscalationOutcome,
    },
    /// A task holder's decision call was refused before mutation.
    EscalationRefused(jig_domain_tasks::Problem),
    /// Proposal entered its proposer's pending state.
    Proposed {
        proposal: u64,
        holder: jig_domain_tasks::ProposalHolder,
    },
    /// Proposal was accepted, rejected, passed or withdrawn.
    ProposalDecided {
        proposal: u64,
        outcome: jig_domain_tasks::ProposalOutcome,
    },
    /// Proposal action or standing failed before mutation.
    ProposalRefused(jig_domain_tasks::Problem),
    /// A named task control change entered the decision.
    Controlled,
    /// A named task control change was refused.
    ControlRefused(jig_domain_tasks::Problem),
    /// A widening needs a holder or violates a ceiling.
    ControlDenied {
        answer: jig_domain_authority::Answer,
    },
    /// Message entered its target's inbox.
    Sent {
        message: u64,
        deferred: bool,
        passed: Option<MessagePass>,
        subject: Option<Box<[u8]>>,
    },
    /// Directing words recorded by this task's run, and names that matched none.
    WordsRecorded {
        recorded: Box<[u64]>,
        unknown: Box<[u64]>,
    },
    /// Reciprocal task references were installed.
    Introduced,
    /// A message or introduction failed admission.
    MessageRefused(jig_domain_tasks::Problem),
    /// One standing interest was installed.
    Subscribed {
        subscription: u64,
    },
    /// One standing interest was removed.
    Unsubscribed,
    /// A standing interest failed admission.
    SubscriptionRefused(jig_domain_tasks::Problem),
    /// All members of an authorized batch, in call order.
    Delegated(Box<[Made]>),
    /// A batch declined by authority, with findings.
    DelegationDenied {
        answer: jig_domain_authority::Answer,
        findings: Box<[jig_domain_authority::Finding]>,
    },
    /// A batch refused by structural or funding admission.
    DelegationRefused(jig_domain_tasks::Problem),
    /// A scoped note was committed at the named revision.
    NoteWritten {
        name: u64,
        revision: u32,
        lines: u32,
        added: u32,
        removed: u32,
        first: u32,
        recorded: Box<[u64]>,
        unknown: Box<[u64]>,
    },
    /// One scoped note was dropped at the revision seen by the run (domain/engine/briefs.md, 2.1).
    NoteDeleted {
        name: u64,
    },
    /// One bounded recall page was answered from the notes child.
    NoteRecalled {
        entries: Box<[jig_domain_notes::Entry]>,
        more: bool,
    },
    /// A note request changed nothing.
    NoteRefused(jig_domain_notes::Refusal),
    /// The named tool is deferred to a later route.
    Unavailable,
}

/// A delegate made by a named call, with the spec revision and resolved allotment.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Made {
    pub task: u64,
    pub revision: u64,
    pub given: Option<u64>,
}

impl CallPart {
    /// Reject malformed restored generic answers before they enter the live
    /// call table. Connector payload bounds remain with their owner.
    #[must_use]
    pub fn valid(
        &self,
        deployment: &Deployment,
        limits: &Limits,
        authority_limits: &jig_domain_authority::Limits,
    ) -> bool {
        if self.excess(limits, authority_limits).is_some() {
            return false;
        }
        match self {
            CallPart::SettingsRefused(why) => settings_refusal_valid(why),
            CallPart::HoldOwner { task, hold, revision, owner } => {
                *task != 0
                    && *task <= deployment.tasks
                    && *hold != 0
                    && *hold <= deployment.messages
                    && *revision != 0
                    && match owner {
                        jig_domain_people::HoldOwner::Party { person } => *person != 0 && *person <= deployment.people,
                        jig_domain_people::HoldOwner::Task { task } => *task != 0 && *task <= deployment.tasks,
                    }
            }
            CallPart::Again { task, .. }
            | CallPart::PassedUp { task }
            | CallPart::Revised { task, .. }
            | CallPart::Moved { task, .. } => *task != 0 && *task <= deployment.tasks,
            CallPart::Effect { entry, .. } => *entry != 0 && *entry <= deployment.connector_rows,
            CallPart::Connector { .. }
            | CallPart::Unavailable
            | CallPart::Introduced
            | CallPart::Unsubscribed
            | CallPart::Controlled
            | CallPart::NoteRefused(_)
            | CallPart::ControlDenied { .. } => true,
            CallPart::Proposed { proposal, .. } | CallPart::ProposalDecided { proposal, .. } => {
                *proposal != 0 && *proposal <= deployment.messages
            }
            CallPart::EscalationDecided { task, revision, .. } => {
                *task != 0 && *task <= deployment.tasks && *revision != 0
            }
            CallPart::NoteDeleted { name } => *name != 0 && *name <= deployment.messages,
            CallPart::Sent { message, deferred, passed, subject } => {
                (match subject {
                    Some(subject) => !*deferred && passed.is_none() && (1..=64).contains(&subject.len()),
                    None => true,
                }) && *message != 0
                    && *message <= deployment.messages
                    && match passed {
                        Some(pass) => !*deferred && pass.valid(deployment),
                        None => true,
                    }
            }
            CallPart::Carded { asker, question, task } => valid_card(*asker, *question, *task, deployment),
            CallPart::CardRefused { why, .. } => valid_card_refusal(*why, deployment),
            CallPart::WordsRecorded { recorded, unknown } => recording_valid(recorded, unknown),
            CallPart::NoteWritten { name, revision, lines, added, first, recorded, unknown, .. } => {
                *name != 0
                    && *name <= deployment.messages
                    && *revision != 0
                    && (*lines == 0 || *first <= *lines)
                    && *added <= *lines
                    && recording_valid(recorded, unknown)
            }
            CallPart::NoteRecalled { entries, .. } => {
                for entry in entries {
                    if !jig_domain_notes::valid_entry(entry, &limits.notes) {
                        return false;
                    }
                }
                true
            }
            CallPart::Subscribed { subscription } => *subscription != 0 && *subscription <= deployment.messages,
            CallPart::Delegated(numbers) => {
                if numbers.is_empty() {
                    return false;
                }
                for (at, &number) in numbers.iter().enumerate() {
                    if number.task == 0 || number.task > deployment.tasks {
                        return false;
                    }
                    for &earlier in numbers.iter().take(at) {
                        if number.task == earlier.task {
                            return false;
                        }
                    }
                }
                true
            }
            CallPart::EffectDenied { answer, .. }
            | CallPart::ToolDenied { answer, .. }
            | CallPart::DelegationDenied { answer, .. } => *answer != jig_domain_authority::Answer::Allow,
            CallPart::EffectRefused(problem)
            | CallPart::MessageRefused(problem)
            | CallPart::ProposalRefused(problem)
            | CallPart::EscalationRefused(problem)
            | CallPart::SubscriptionRefused(problem)
            | CallPart::DelegationRefused(problem)
            | CallPart::ControlRefused(problem) => match problem.task {
                Some(task) => task != 0 && task <= deployment.tasks,
                None => true,
            },
        }
    }
}

fn valid_card(asker: u64, question: u64, task: u64, deployment: &Deployment) -> bool {
    asker != 0
        && asker <= deployment.tasks
        && task != 0
        && task <= deployment.tasks
        && question != 0
        && question <= deployment.messages
}

fn valid_card_refusal(why: jig_domain_tasks::CardRefusal, deployment: &Deployment) -> bool {
    use jig_domain_tasks::{AskedAbove, CardRefusal};
    match why {
        CardRefusal::Linked { to: AskedAbove::Task(task) } => task != 0 && task <= deployment.tasks,
        CardRefusal::Linked { to: AskedAbove::Question(question) } => question != 0 && question <= deployment.messages,
        CardRefusal::NoPerson
        | CardRefusal::Closing
        | CardRefusal::Held
        | CardRefusal::NotOpen
        | CardRefusal::NotHeld
        | CardRefusal::Room => true,
    }
}

fn recording_valid(recorded: &[u64], unknown: &[u64]) -> bool {
    for &number in recorded.iter().chain(unknown) {
        if number == 0 {
            return false;
        }
    }
    true
}

/// A retained named-call decision, keyed by its live run and block name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CallRecord {
    pub key: CallKey,
    pub part: CallPart,
    pub settled: Option<crate::SettledCall>,
}

/// A kept part of a turn in flight (domain/engine/executors-transcripts.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PartKey {
    pub task: u64,
    pub attempt: u64,
    pub number: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PartRecord {
    pub key: PartKey,
    pub turn: u32,
    pub thread: u32,
    pub call: u32,
    pub kind: jig_domain_link::PartKind,
    pub body: Box<[u8]>,
}

/// Core-owned durable rows before the application's store wrapper assigns
/// its own child-family variant (domain/engine/decisions.md, 1.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CoreRecord {
    /// Settings have their own independently versioned store family.
    Settings(crate::settings::Record),
    /// Bounded goal feed metadata, plan row or pending milestone.
    Projection(crate::ProjectionRecord),
    /// Deployment numbers.
    Deployment(Deployment),
    /// One live named call's core answer.
    Call(CallRecord),
    /// A part kept until a turn or the task's end retires it.
    Part(PartRecord),
    /// Current claim evidence.
    RunProof(RunProof),
    /// One immutable transcript turn.
    Turn(TurnRecord),
    /// One immutable terminal.
    Terminal(TerminalRecord),
    /// One accepted proposal race.
    ProposalDecision(ProposalDecisionRecord),
    /// One accepted held-chat race.
    EscalationDecision(EscalationDecisionRecord),
}

impl CoreRecord {
    /// The durable address of this core-owned row (domain/engine/decisions.md, 1.4).
    #[must_use]
    pub fn key(&self) -> CoreKey {
        match self {
            Self::Settings(row) => CoreKey::Settings(row.key()),
            Self::Deployment(_) => CoreKey::Deployment,
            Self::Projection(row) => CoreKey::Projection(row.key()),
            Self::Call(row) => CoreKey::Call(row.key),
            Self::Part(row) => CoreKey::Part(row.key),
            Self::RunProof(row) => CoreKey::RunProof(row.task),
            Self::Turn(row) => CoreKey::Turn { task: row.task, attempt: row.attempt, turn: row.turn },
            Self::Terminal(row) => CoreKey::Terminal { task: row.task, attempt: row.attempt },
            Self::ProposalDecision(row) => CoreKey::ProposalDecision { proposer: row.proposer, proposal: row.proposal },
            Self::EscalationDecision(row) => CoreKey::EscalationDecision { task: row.task, revision: row.revision },
        }
    }
}

/// Core-owned fixed-size addresses, ordered within the core's own family.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CoreKey {
    /// Singleton deployment header.
    Deployment,
    /// One bounded row of a retained goal projection.
    Projection(crate::ProjectionKey),
    /// Current claim evidence for one task.
    RunProof(u64),
    /// Live named call answer.
    Call(CallKey),
    /// One immutable turn.
    Turn { task: u64, attempt: u64, turn: u32 },
    /// One immutable terminal.
    Terminal { task: u64, attempt: u64 },
    /// One accepted proposal race.
    ProposalDecision { proposer: jig_domain_people::Proposer, proposal: u64 },
    /// One accepted held-chat race.
    EscalationDecision { task: u64, revision: u64 },
    /// The settings live family and its on-demand history.
    Settings(crate::settings::Key),
    /// A kept part of a turn in flight.
    Part(PartKey),
}

impl CoreKey {
    /// Live families restored after the deployment header (protocol/store/loads.md, 2).
    #[must_use]
    pub const fn live(&self) -> bool {
        match self {
            Self::Projection(_) | Self::RunProof(_) | Self::Call(_) | Self::Part(_) => true,
            Self::Settings(_)
            | Self::Deployment
            | Self::Turn { .. }
            | Self::Terminal { .. }
            | Self::ProposalDecision { .. }
            | Self::EscalationDecision { .. } => false,
        }
    }
}

/// The core's store vocabulary wraps each durable child under one variant.
/// A root wraps this enum once more beside its connector records.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Record {
    /// Rows owned by the core itself.
    Core(CoreRecord),
    /// Task hub and funding rows.
    Tasks(jig_domain_tasks::Stored),
    /// Party identities, roles and keyed replies.
    People(jig_domain_people::Stored),
    /// Scoped note entries and index lines.
    Notes(jig_domain_notes::Record),
    /// The accounts' counter, accounts and their sources (protocol/store/keys.md, 1.4).
    Accounts(jig_domain_accounts::Stored),
}

impl Record {
    /// The durable address owned by the core or its child (domain/engine/decisions.md, 1.4).
    #[must_use]
    pub fn key(&self) -> Key {
        match self {
            Self::Core(row) => Key::Core(row.key()),
            Self::Tasks(row) => Key::Tasks(row.key()),
            Self::People(row) => Key::People(row.key()),
            Self::Notes(row) => Key::Notes(row.key()),
            Self::Accounts(row) => Key::Accounts(row.key()),
        }
    }
}

/// The core's child-first store-key order.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    /// Core-owned address.
    Core(CoreKey),
    /// Task hub address.
    Tasks(jig_domain_tasks::Key),
    /// Party address.
    People(jig_domain_people::Key),
    /// Scoped note address.
    Notes(jig_domain_notes::Key),
    /// Accounts address.
    Accounts(jig_domain_accounts::Key),
}

/// Root to store: an accepted numbered transcript and cumulative priced spend,
/// saved atomically with child task/funding and root latest-turn proof before
/// its worker ACK
/// (domain/engine/decisions.md, 1.1, and domain/engine/executors-transcripts.md, 1). Loads return the same owned shape.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TurnRecord {
    /// A window turn, or the conversation's first.
    pub opens_window: bool,
    /// Positive durable task number owning this transcript.
    pub task: u64,
    /// Positive root-issued activation fence for the transcript.
    pub attempt: u64,
    /// Positive accepted turn number; sequence admission belongs to tasks.
    pub turn: u32,
    /// Cumulative accepted spend for this attempt, not an additional charge; represented by `u64`.
    pub spent: u64,
    /// Highest offered inbox message marked read by this turn, or none.
    pub read: Option<u64>,
    /// Injected wall time when the root accepted the turn; it survives restart without depending on
    /// the process clock.
    pub at: Wall,
    /// Owned transcript bytes, bounded by the worker channel's 8 MiB turn body before writing and by load
    /// page budgets when read.
    pub transcript: Box<[u8]>,
}

/// A process listed without reading its output log (protocol/store/output.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OutputProcess {
    pub attempt: u64,
    pub process: u32,
    pub label: Box<str>,
    pub started: u64,
    pub length: u64,
    pub gaps: u64,
    pub end: Option<OutputEnd>,
}

/// A record of a task's output log (protocol/store/output.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OutputRecord {
    pub attempt: u64,
    pub process: u32,
    pub at: u64,
    pub part: OutputPart,
}

/// Root's accepted terminal identity (worker offer or root-translated
/// unpriced terminal), saved atomically with task and
/// financial writes before ACK; result bytes obey root admission (domain/engine/executors.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TerminalRecord {
    /// Root-issued positive durable task identity.
    pub task: u64,
    /// Root-issued positive attempt identity; unchanged on replay.
    pub attempt: u64,
    /// Accepted cumulative expense for a priced worker offer or unchanged expense for an unpriced
    /// root terminal; child counters change once.
    pub cumulative: u64,
    /// Original bounded worker terminal, even when child lifecycle normalizes it; a refused answer
    /// archives root's unpriced Invalid normalization. A lost claim is `Failed(Lost)` and spends a
    /// try, whether or not a turn was kept.
    pub end: jig_domain_tasks::End,
}

/// Root's latest accepted turn metadata; the full transcript stays only in
/// the immutable turn archive. Fleet fences earlier bodies (domain/engine/executors-transcripts.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TurnProof {
    /// Positive consecutive accepted turn, supplied by the worker.
    pub turn: u32,
    /// Accepted cumulative priced spend; tasks owns all financial counters.
    pub cumulative: u64,
    /// Admitted message fence, taken with the turn and charge.
    pub read: Option<u64>,
}

/// Last settled output number and the last process's committed shape
/// (jig/docs/design/protocol/channel/output.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OutputProof {
    pub number: u32,
    pub process: u32,
    pub length: u64,
    pub ended: bool,
}

/// Root's current claim evidence, store to root on paged startup. At most
/// tasks.tasks rows are kept; each has one latest turn and one terminal.
/// Claim reserves map room before child mutation and replaces this row. Ending
/// erases it atomically; immutable transcript/terminal archives never enter the
/// live map. Startup validates every row or stops, dropping none silently
/// (domain/engine/restart.md and domain/engine/executors-transcripts.md, section 1; domain/tasks/proposals.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunProof {
    /// Positive task identity allocated by root; unique in the live proof table.
    pub task: u64,
    /// Positive current claim identity allocated by root.
    pub attempt: u64,
    /// The conversation's first attempt: this claim's attempt when its run starts
    /// fresh, the previous proof's when it resumes; never zero.
    pub conversation: u64,
    /// Main model endpoint committed with this claim (domain/engine/executors.md, 1, and domain/engine/executors-transcripts.md, 1).
    pub endpoint: Option<u32>,
    /// Application credential numbers lent with this claim.
    pub credentials: Box<[u32]>,
    pub accounts: Box<[jig_domain_authority::AccountBinding]>,
    pub placement: Option<skein_lib::Token>,
    pub account_failure: Option<u32>,
    /// An authenticated account-ending terminal, even if an explicit zero reset already lifted.
    pub account_terminal: bool,
    /// The current window's first turn: the last committed turn of this
    /// conversation that opened a window, by attempt and turn.
    pub window: Option<CurrentWindow>,
    /// An upgrade across a fresh mark crossed this claim: the restart never
    /// adopts it (domain/engine/restart.md step 3 and 7.2). A claim's preparation
    /// writes its own proof, never crossed.
    pub crossed: bool,
    /// Host selected for this claim; engine claims cannot survive a restart.
    pub host: jig_domain_fleet::HostKind,
    /// Highest inbox message offered to this attempt in an assignment or committed relay.
    pub offered: Option<u64>,
    /// Exact offers to this attempt not yet read or refused, bounded by `run_inbox`
    /// even after their entries disappear.
    pub outstanding: Box<[u64]>,
    /// Unheard entries named by retained brief lines, taken by the first fence.
    pub holding_offers: Box<[u64]>,
    /// Latest accepted turn, or none before the first turn; no earlier body is retained.
    pub turn: Option<TurnProof>,
    /// Accepted worker offer or root-translated unpriced terminal; present iff the
    /// child answered this current attempt. At most twice task result bytes before normalization;
    /// cleared on replacement/end. Kept out of line so claim growth does not
    /// reserve the terminal inline in every store record carrier.
    pub terminal: Option<Box<TerminalRecord>>,
    /// Setting number of the worker selected at preparation, none on an engine host.
    pub worker: Option<u32>,
    /// Charter selected at claim, absent on a job or an older proof.
    pub charter: Option<u32>,
    /// Highest part acknowledged for this attempt, including parts a turn retired.
    pub kept_part: u32,
    pub output: Option<OutputProof>,
}

/// Durable current-window position (protocol/store/transcripts.md 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CurrentWindow {
    pub attempt: u64,
    pub turn: u32,
    pub closed: bool,
}

/// Root-owned immutable first accepted decision for one held-chat revision.
/// Saved atomically with semantic task change and keyed people outcome; bounded
/// reason is never restored into a live archive map.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EscalationDecisionRecord {
    /// Child's project, used to authenticate ended reads rather
    /// than trust the caller's project.
    pub project: u32,
    /// Person requester from the accepted bounded semantic context;
    /// current requester/policy-role standing controls replay privacy
    pub requester: u64,
    /// Positive task identity.
    pub task: u64,
    /// Positive checked semantic revision.
    pub revision: u64,
    /// Positive authenticated winning person.
    pub by: u64,
    /// Wall time of the first committed decision.
    pub at: Wall,
    /// Accepted bounded choice; rejection reason fits journal `result_bytes`/`transcript_bytes`
    /// and both child bounds before mutation.
    pub decision: jig_domain_people::EscalationDecision,
}

/// Immutable decision evidence for a person-facing proposal race.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProposalDecisionRecord {
    pub project: u32,
    pub proposer: jig_domain_people::Proposer,
    pub proposal: u64,
    pub kind: jig_domain_tasks::ProposalKind,
    pub by: u64,
    /// Wall time of the first committed decision.
    pub at: Wall,
    pub choice: jig_domain_people::ProposalChoice,
    /// Inclusive task-number range created by this accepted batch, in the same commit.
    pub created: Option<(u64, u64)>,
}

impl RunProof {
    #[must_use]
    pub fn claimed(
        task: u64,
        attempt: u64,
        conversation: u64,
        offered: Option<u64>,
        host: jig_domain_fleet::HostKind,
    ) -> Self {
        Self {
            task,
            attempt,
            conversation,
            endpoint: None,
            credentials: Box::new([]),
            accounts: Box::new([]),
            placement: None,
            account_failure: None,
            account_terminal: false,
            window: None,
            crossed: false,
            host,
            offered,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            turn: None,
            terminal: None,
            worker: None,
            charter: None,
            kept_part: 0,
            output: None,
        }
    }
}

fn settings_refusal_valid(why: &jig_domain_people::Refusal) -> bool {
    use jig_domain_people::{Accepter, Lack, LimitKind, Malformed, Refusal};
    if let Refusal::Stale { newest } = why {
        return *newest > 0;
    }
    if let Refusal::NotWellFormed { at: 0, why: Malformed::Settings { .. } | Malformed::SettingsUnchanged } = why {
        return true;
    }
    if let Refusal::Authority { lacking: Lack::Approver, proposable: Some(Accepter::Nobody) } = why {
        return true;
    }
    if let Refusal::NotOffered = why {
        return true;
    }
    if let Refusal::Limit { which } = why {
        return *which == LimitKind::Arithmetic || *which == LimitKind::SettingsProposals || *which == LimitKind::Words;
    }
    false
}
