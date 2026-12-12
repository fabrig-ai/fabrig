//! Typed host-tool vocabulary (temper/docs/design/domain/routing.md, 2).
use alloc::boxed::Box;
use jig_domain_core::{Delegate, RunPolicy};
pub use jig_domain_core_vocabulary::people::{EscalationDecision, ProposalDecision};
use jig_domain_core_vocabulary::tasks;
use temper_engine_domain_forge as forge;

/// A decoded value of temper's settings kinds, retained for its request's decision
/// (temper/docs/design/domain/routing.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct KindValue {
    pub kind: u32,
    pub scope: u32,
    pub number: u32,
    pub value: forge::settings::SizedValue,
}

pub use temper_engine_domain_room::asking;
pub use temper_engine_domain_store::{DocumentAction, FindingToolAnswer, FollowToolAnswer, RedToolAnswer};

/// A run of this policy is given no repository: an asking charter's, or one that
/// names none of inspect, modify and shell (temper/docs/design/domain/agent/charter.md, 2).
#[must_use]
pub fn no_workspace(policy: &RunPolicy) -> bool {
    asking(policy.tools) || !(policy.inspect || policy.modify || policy.shell)
}

/// What a `remember` call does to its person's list (domain/agent/ask-temper.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RememberAction {
    Add { text: Box<[u8]> },
    Change { line: u32, text: Box<[u8]> },
    Drop { line: u32 },
}

/// The form of a `read_ways` call (temper/docs/design/domain/agent/tools-ways.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WaysRead {
    Ways,
    Copy,
    Take { name: Box<[u8]> },
}

/// A list named by a `see` continuation (temper/docs/design/domain/agent/see-pages.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SeeGroup {
    Live,
    Ended,
    Needs,
    Activity,
}

/// The list page whose text a `see` call reads.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SeePage {
    pub group: SeeGroup,
    pub cursor: jig_domain_core::reads::Cursor,
}

/// One typed engine tool request from the current worker claim
/// (domain/root.md, section 3, and domain/routing.md, section 2). Later routes extend this vocabulary.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Tool {
    /// Ask whether a goal may decide while its person is away (domain/forge/attention.md, 5).
    Decided(forge::DecidedCall),
    /// File, triage or read findings in the caller's project (domain/agent/tools.md).
    Finding(FindingCall),
    Red(RedCall),
    Follow(FollowCall),
    /// Read related task specifications or proven descendant reports.
    ReadTask {
        task: u64,
        field: jig_domain_core::reads::TaskTextField,
        from: u64,
    },
    /// Read the calling run's models beyond the named.
    ReadModels {
        from: u32,
    },
    /// Read how work runs, the run's copy judged, or the stock's files a copy lacks
    /// (temper/docs/design/domain/agent/tools-ways.md, 1).
    ReadWays {
        read: WaysRead,
        from: u32,
    },
    /// Read settings without retaining a named-call record.
    Settings {
        read: jig_domain_core::SettingsRead,
        from: u32,
    },
    /// Read by one address line, from a byte offset of its answer (domain/agent/ask-temper.md, 1).
    See {
        line: Box<[u8]>,
        from: u32,
        page: Option<SeePage>,
    },
    /// Write the chat's one document whole, or one section of it (domain/agent/ask-temper.md, 3).
    Document {
        action: DocumentAction,
        body: Box<[u8]>,
    },
    /// Keep, change or drop a line about the chat's person (domain/agent/ask-temper.md, 4).
    Remember {
        action: RememberAction,
    },
    /// Propose whole settings to the deployment's owners.
    ProposeSettings {
        against: u32,
        items: Box<[jig_domain_core::settings::Item]>,
        reason: Box<[u8]>,
        kinds: Box<[KindValue]>,
        /// Hold this call's part (domain/agent/ask-temper.md, 2).
        more: bool,
    },
    /// Propose a whole settings file held in an accessible note at this revision.
    ProposeSettingsNote {
        against: u32,
        note: u64,
        revision: u32,
        reason: Box<[u8]>,
    },
    /// Write or correct one scoped note by the revision this run recalled.
    Note {
        entry: jig_domain_core_vocabulary::notes::New,
        headline: Option<Box<[u8]>>,
        recalled: Option<u32>,
        records: Box<[u64]>,
    },
    /// Replace a range of a note's body lines by the revision this run recalled.
    NoteLines {
        entry: jig_domain_core_vocabulary::notes::New,
        headline: Option<Box<[u8]>>,
        recalled: u32,
        range: jig_domain_core_vocabulary::notes::LineRange,
        records: Box<[u64]>,
    },
    /// Read one bounded page of notes by name or description.
    Recall {
        by: jig_domain_core_vocabulary::notes::Recall,
        page: u32,
    },
    /// Queue one checked forge write with a root-derived idempotency key.
    EffectForge {
        repository: skein_forge::api::Repository,
        resource: forge::What,
        write: Box<skein_forge::api::Write>,
    },
    /// A host read resolved in its project before resource authority admission.
    /// A zero file/job `max_bytes` asks for the configured read limit.
    /// An empty `Branch` or `Protection` branch asks for the default branch.
    ReadNamed {
        repository: Option<Box<[u8]>>,
        read: skein_forge::api::Read,
    },
    /// A file at a branch's head: the branch, then the file at the head it answered.
    /// An empty `branch` asks for the default branch; a zero `max_bytes` the configured read limit.
    ReadBranchFile {
        repository: Option<Box<[u8]>>,
        branch: Box<[u8]>,
        path: Box<[u8]>,
        max_bytes: u32,
    },
    /// Observe named tests in the whole runs that judged a logged landing.
    ReadNamedTests {
        repository: Option<Box<[u8]>>,
        commit: skein_forge::api::Commit,
        tests: Box<[Box<[u8]>]>,
    },
    /// Read one adopted forge resource through the connector's bounded fresh lane.
    ReadForge {
        repository: skein_forge::api::Repository,
        read: skein_forge::api::Read,
    },
    /// Ask a covering ancestor or person to carry one action the caller cannot take alone.
    Propose {
        action: ProposedAction,
        reason: Box<[u8]>,
        as_holder: bool,
    },
    /// Decide one pending proposal currently addressed to this task.
    Decide {
        proposer: u64,
        proposal: u64,
        decision: ProposalDecision,
    },
    /// Withdraw this task's still-pending proposal.
    Withdraw {
        proposal: u64,
    },
    /// Resolve one held delegate currently waiting at this task.
    DecideEscalation {
        task: u64,
        revision: u64,
        decision: EscalationDecision,
    },
    /// Expand a goal in the run's words into one ordinary named delegation.
    Goal {
        words: Box<[u8]>,
        recipe: Option<Box<[u8]>>,
        work: RoleWork,
        advisor: bool,
        agree: bool,
    },
    /// Expand a project repository change into one ordinary named delegation.
    Change {
        changes: Box<[ChangeCall]>,
    },
    /// Start work by a way or a held recipe (domain/agent/tools-start.md, 2).
    Start {
        batch: Box<[StartCall]>,
    },
    /// Create one authorized batch of direct task delegates.
    Delegate {
        batch: Box<[Delegate]>,
    },
    /// Amend one live delegate after authority fitting and finite source checks.
    Amend {
        target: u64,
        revision: u64,
        amendment: tasks::Amendment,
        /// The host omitted parameters; jig keeps the current task's before admission.
        keep_parameters: bool,
    },
    /// Cancel one live delegate's whole subtree with a bounded reason.
    Cancel {
        target: u64,
        reason: Box<[u8]>,
    },
    /// Release one held delegate.
    Measure {
        target: u64,
        revision: u64,
    },
    Release {
        target: u64,
        revision: u64,
        again: Option<bool>,
    },
    /// Send whole bounded words to a task the caller references.
    Message {
        target: u64,
        form: MessageForm,
        words: Box<[u8]>,
    },
    /// Defer a holding named by its subject, without sending a word.
    DeferHolding {
        subject: Box<[u8]>,
        until: tasks::DeferUntil,
        words: Box<[u8]>,
    },
    /// Record directing words of this run's own task.
    MarkRead {
        messages: Box<[u64]>,
    },
    /// Give two tasks referenced by the caller reciprocal references.
    Introduce {
        left: u64,
        right: u64,
    },
    /// Add one bounded task-state or timer interest.
    Subscribe {
        kind: tasks::SubscriptionKind,
    },
    /// Subscribe this task to typed connector news, with overlap paths for landings.
    SubscribeForge {
        topic: forge::Topic,
        own_change: Option<u64>,
        paths: Box<[Box<[u8]>]>,
    },
    /// Resolve an owner/name or the project's sole readable adoption before subscribing.
    SubscribeNamedForge {
        repository: Option<Box<[u8]>>,
        topic: forge::Topic,
        own_change: Option<u64>,
        paths: Box<[Box<[u8]>]>,
    },
    /// Remove one current interest by its root-issued number.
    Unsubscribe {
        subscription: u64,
    },
    /// Root-normalized whole-batch shape refusal after bounded ingress.
    Rejected(tasks::Refusal),
    /// Root-normalized message shape refusal before retaining its words.
    RejectedMessage(tasks::Refusal),
    /// Root-normalized control shape refusal before retaining its payload.
    RejectedControl(tasks::Refusal),
    /// Root-normalized proposal shape refusal before retaining its action.
    RejectedProposal(tasks::Refusal),
    /// A note or recall failed bounded ingress.
    RejectedNote(jig_domain_core_vocabulary::notes::Refusal),
    /// The engine records an unavailable answer for a route not yet installed.
    Unavailable,
}

/// A task acts only on its own follows (domain/forge/follows.md, 5 and 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FollowCall {
    Act { follow: u32, act: forge::follows::FollowAct },
    List,
    Show { follow: u32 },
}

/// A goal's red acts; the caller's task is always the goal (forge/reds.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RedCall {
    Record { key: Box<[u8]>, at: Box<[u8]>, why: Box<[u8]> },
    End { key: Box<[u8]>, why: Box<[u8]> },
    List,
}

/// Finding acts never take a project or actor from the agent (domain/areas.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FindingCall {
    File {
        kind: forge::FindingKind,
        severity: forge::Severity,
        area: Option<Box<[u8]>>,
        title: Box<[u8]>,
        body: Box<[u8]>,
        proof: Option<forge::FindingProof>,
        proof_why: Option<Box<[u8]>>,
    },
    Hand {
        number: u32,
        area: Box<[u8]>,
        why: Box<[u8]>,
    },
    Return {
        number: u32,
        why: Box<[u8]>,
    },
    Triage {
        number: u32,
        act: forge::Triage,
    },
    Defer {
        number: u32,
        until: tasks::DeferUntil,
        why: Box<[u8]>,
    },
    List {
        state: Option<forge::FindingState>,
        mine: bool,
    },
    Show {
        number: u32,
    },
}

/// Members that only a standing role may name, at the start of its own way's work.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RoleWork {
    pub way: Option<Box<[u8]>>,
    pub ci: Option<bool>,
    pub up_to_date: Option<bool>,
    pub approvals: Option<Box<[temper_protocol_ways::Approval]>>,
    pub into: Option<u64>,
    pub priority: Option<u32>,
    pub deadline: Option<skein_lib::Duration>,
}

#[expect(clippy::derivable_impls, reason = "the Default derive is banned; no work members are named by default")]
impl Default for RoleWork {
    fn default() -> Self {
        Self { way: None, ci: None, up_to_date: None, approvals: None, into: None, priority: None, deadline: None }
    }
}

/// One member of a `start` call, retaining fields named even when empty.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StartCall {
    pub wake_mark: bool,
    pub call: ChangeCall,
    pub advisor: Option<bool>,
    pub agree: Option<bool>,
}

/// One change of a `change` call (domain/agent/tools-change.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeCall {
    pub words: Box<[u8]>,
    pub recipe: Option<Box<[u8]>>,
    pub work: RoleWork,
    pub repository: Option<Box<[u8]>>,
    pub name: Option<Box<[u8]>>,
    pub landing: Option<ChangeLanding>,
    pub branch: Option<ChangeBranch>,
    pub merge: Option<[u8; 32]>,
    pub after: Box<[ChangeAfter]>,
    /// A named empty list still takes the plan and an executor that accepts it.
    pub after_present: bool,
    /// An obsolete question route was named; it gives an answer notice only.
    pub questions_ignored: bool,
    pub repairs: Option<skein_forge::api::Commit>,
    pub producer: Option<u32>,
    pub llm: ChangeLlm,
    /// An empty object still names this member for grant checks.
    pub llm_present: bool,
}

/// A change's LLM choices by role (domain/agent/tools-change.md, 1; domain/forge/change/README.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeLlm {
    pub producer: Option<tasks::LlmChoice>,
    pub review: Option<tasks::LlmChoice>,
}

#[expect(clippy::derivable_impls, reason = "the Default derive is banned; a change names neither role by default")]
impl Default for ChangeLlm {
    fn default() -> Self {
        Self { producer: None, review: None }
    }
}

impl ChangeCall {
    #[must_use]
    pub fn words(words: Box<[u8]>, repository: Option<Box<[u8]>>) -> Self {
        Self {
            words,
            recipe: None,
            work: RoleWork::default(),
            repository,
            name: None,
            landing: None,
            branch: None,
            merge: None,
            after: Box::new([]),
            after_present: false,
            producer: None,
            llm: ChangeLlm::default(),
            llm_present: false,
            questions_ignored: false,
            repairs: None,
        }
    }
}

/// A change's landing choice (domain/agent/tools-change.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ChangeLanding {
    Goal,
    Branch(Box<[u8]>),
}

/// A change's branch choice (domain/agent/tools-change.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ChangeBranch {
    /// Its requester's held branch: the goal branch it holds in the change's repository.
    Mine,
    /// A supplied ref, kept only so the selected repository can refuse it by name.
    Named(Box<[u8]>),
}

/// A change's dependency within a call (domain/agent/tools-change.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ChangeAfter {
    Task(u64),
    Name(Box<[u8]>),
}

/// Action a worker can submit for an authority holder's decision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "the worker boundary carries jig's bounded amendment whole")]
pub enum ProposedAction {
    Effect { repository: skein_forge::api::Repository, resource: forge::What, write: Box<skein_forge::api::Write> },
    Batch(Box<[Delegate]>),
    Amend { task: u64, revision: u64, amendment: tasks::Amendment },
    Widen { task: u64, authority: tasks::Authority },
    Release { task: u64, hold: u64, revision: u64 },
}

/// The forms of `message` (jig/docs/design/domain/tasks/deferrals.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MessageForm {
    Words,
    Question,
    Answer { question: u64 },
    Defer { question: u64, until: tasks::DeferUntil },
}

/// A run-named tool call. The root fills the task and attempt from the
/// worker envelope before looking up its durable decision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Call {
    pub completion: u32,
    pub position: u32,
    pub tool: Tool,
}
