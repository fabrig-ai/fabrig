//! Procedure steps, decisions and delegates (jig/docs/design/domain/connectors.md, 2).

use crate::ops::{
    Amend, Amendment, Authority, Cancel, Contract, Deadline, Executor, Flags, Grant, Hold, HoldSource, LlmChoice,
    Message, MessageKind, New, Op, Proposal, Refused, Spec, TaskResult, WakePolicy,
};
use alloc::boxed::Box;

mod waits;
pub use waits::{ReportRefusal, Reported, ReportedBound};

use crate::ops::{
    CharterScope, Funder, Models, Numbers, Party, QuestionContext, Refusal as TaskRefusal, RunContext, SeededGoal,
    Status, Word,
};
use crate::resources::Holding;
use crate::settings::Budgets;
use skein_lib::{List, ReplyTo, Token};

/// A dependency named by a delegate before the core assigns batch task IDs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Dependency {
    /// One member of the same batch, by zero-based position.
    Batch(u32),
    /// A live task already referenced by the creator.
    Existing(u64),
}

/// One proposed direct child before the core supplies its number and funder.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Delegate {
    pub charter: Option<crate::recipes::CharterRef>,
    pub recipe: Option<crate::recipes::Name>,
    pub recipes: Option<Box<crate::recipes::Recipes>>,
    pub executor: Executor,
    pub charter_scope: CharterScope,
    pub spec: Spec,
    pub contract: Contract,
    pub authority: Authority,
    /// When the delegate must end: its authority's wall, or a span after
    /// the decision that makes it (domain/authority-budgets.md, 1). Named with no
    /// wall ends with its creator's.
    pub deadline: Deadline,
    /// An agent child's LLM choice; none for the core to resolve its charter's default within
    /// the child's authority, as at Create (domain/tasks/README.md, 3).
    pub llm: Option<LlmChoice>,
    /// Open connector grants narrowed with the allocated task number.
    pub symbolic_grants: Box<[Grant]>,
    pub dependencies: Box<[Dependency]>,
    pub wake: Option<WakePolicy>,
    /// Whether this delegate's result wakes its requester regardless of policy.
    pub wake_mark: bool,
    pub tracked: Option<u32>,
    pub label: u32,
    pub flags: Flags,
    pub budget: Budget,
}

/// A connector-owned procedure's chosen task action before core admission.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct ProcedureStep {
    /// Replace this procedure task's specification words, within the specification byte bound.
    pub words: Option<Box<[u8]>>,
    /// Dependencies of the procedure's task its work started from; an amendment may never
    /// remove them (jig/docs/design/domain/connectors-procedures.md, 1.1).
    pub started_from: Box<[u64]>,
    pub ops: Box<[Op]>,
    pub notices: Box<[StepNotice]>,
    pub card: Option<StepCard>,
    pub end: StepEnd,
}

impl ProcedureStep {
    #[must_use]
    pub fn new(end: StepEnd) -> Self {
        Self { words: None, started_from: Box::new([]), ops: Box::new([]), notices: Box::new([]), card: None, end }
    }
}

/// Words to the sender of an answer this step takes, spending the question's kept room.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct StepNotice {
    pub question: u64,
    pub target: u64,
    pub words: Box<[u8]>,
}

/// A person task asking the procedure's requester about a question (domain/people/cards.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StepCard {
    pub asker: u64,
    pub question: u64,
    pub words: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StepEnd {
    Result(TaskResult),
    Hold(Hold),
    HoldFrom { why: Hold, source: Box<HoldSource> },
    Wait,
}

/// One procedure decision. Each step commits its task changes with the owner's state.
/// (domain/tasks/lifecycle.md, section 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProcedureDecision {
    /// Replace this procedure task's specification words, within the specification byte bound.
    pub words: Option<Box<[u8]>>,
    pub batch: Box<[New]>,
    pub card: Option<StepCard>,
    pub amendments: Box<[Amend]>,
    pub cancels: Box<[Cancel]>,
    pub messages: Box<[ProcedureMessage]>,
    pub proposals: Box<[Proposal]>,
    /// Dependencies the procedure's work started from (domain/connectors-procedures.md, 1.1).
    pub started_from: Box<[u64]>,
    pub end: StepEnd,
}

impl ProcedureDecision {
    #[must_use]
    pub fn new(end: StepEnd) -> Self {
        Self {
            words: None,
            batch: Box::new([]),
            card: None,
            amendments: Box::new([]),
            cancels: Box::new([]),
            messages: Box::new([]),
            proposals: Box::new([]),
            started_from: Box::new([]),
            end,
        }
    }
}

/// A procedure word, optionally spending the room kept by a question it asked.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProcedureMessage {
    pub message: Message,
    pub notice: Option<u64>,
    /// The core's direct-answer choice for an ordinary question.
    pub answering_person: Option<u64>,
    /// A question this word relays, linked only if still held at commit.
    pub relays: Option<RelayedQuestion>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RelayedQuestion {
    pub asker: u64,
    pub question: u64,
}

impl ProcedureMessage {
    #[must_use]
    pub fn ordinary(message: Message) -> Self {
        Self { message, notice: None, answering_person: None, relays: None }
    }
}

/// The ordinary message forms in a procedure step, including an optional question to link.
#[must_use]
pub fn message_parts(op: &Op) -> Option<(u64, &MessageKind, &[u8], Option<RelayedQuestion>)> {
    match op {
        Op::Message { task, kind, words } => Some((*task, kind, words, None)),
        Op::AskAbove { task, words, asker, question } => {
            Some((*task, &MessageKind::Question, words, Some(RelayedQuestion { asker: *asker, question: *question })))
        }
        Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::DeferHolding { .. }
        | Op::Defer { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Amend { .. }
        | Op::Cancel { .. }
        | Op::Release { .. }
        | Op::Measure { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::SetBudgets { .. }
        | Op::MoveToNewest { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => None,
    }
}

/// How much of the party's available budget to give a member.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Budget {
    Named,
    AsAllowed { cap: Option<u64> },
}

/// What the connector needs to make a task (jig/docs/design/domain/engine/peers.md, 5.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SeedAsk {
    Repair {
        project: u32,
    },
    Procedure {
        project: u32,
    },
    RepairOrProcedure {
        project: u32,
    },
    /// A repair or procedure seed with the named live task's delegation.
    Delegate {
        project: u32,
        owner: u64,
    },
    Pool {
        project: u32,
        person: u64,
    },
}

/// What the engine asks of a procedure connector.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Notification: the seed or its refusal, in the same step; no answer.
    Seeded {
        request: Token,
        seed: Option<Box<RepairSeed>>,
        /// The named owner's delegation for a `Delegate` ask, when the owner has one.
        delegation: Option<Box<DelegationContext>>,
    },
    /// Notification: a seed in the person's deployment pool, or its refusal; no answer.
    PersonSeeded { request: Token, seed: Option<Box<PersonSeed>> },
    /// Notification: start a procedure task with this context; no answer.
    Start { context: Box<RunContext>, step: u64, chat: Option<u64> },
    /// Notification: the task was made; no answer.
    Made { context: Box<RunContext> },
    /// Notification: a message was admitted to the task; no answer.
    Messaged { context: Box<RunContext>, word: Box<Word> },
    /// Notification: the task took a hold, its hold revision moved, or its placement moved
    /// while it stayed held. `context.phase` names why.
    Held { context: Box<RunContext> },
    /// Notification: the task was released from its hold; no answer.
    Released { context: Box<RunContext> },
    /// Notification: the task began closing; `context.phase` carries the pending ending.
    Closing { context: Box<RunContext> },
    /// Notification: the task ended; `context.phase` carries the ending and any result.
    Ended { context: Box<RunContext> },
    /// Notification: a delegate of this procedure task moved between phases; no answer
    /// (jig/docs/design/domain/connectors-procedures.md, 1.8).
    DelegateMoved { task: u64, context: Box<RunContext> },
    /// Notification: a live task after this connector's restore; no answer.
    Restored { context: Box<RunContext> },
    /// Notification: the step committed with these new tasks, question credits and spec revisions.
    StepMade {
        task: u64,
        step: u64,
        first: Option<u64>,
        tasks: Box<[u64]>,
        /// New tasks whose run waits for an account and names none, in `tasks` order.
        no_account: Box<[u64]>,
        questions: Box<[QuestionContext]>,
        /// Positions and readers of ordinary messages passed up to a task that can read them.
        passed: Box<[(u32, Party)]>,
        revisions: Box<[(u64, u64)]>,
        /// The stepping task after the decision, if it still exists.
        context: Option<Box<RunContext>>,
    },
    /// Notification: no part of the step committed; no answer.
    StepRefused {
        task: u64,
        step: u64,
        why: Refused,
        /// The stepping task after the decision, if it still exists.
        context: Option<Box<RunContext>>,
    },
    /// Notification: the question was made or refused in this decision.
    PersonQuestionMade { request: Token, made: Result<u64, PersonQuestionRefused> },
    /// The procedure's admitted waits after a change to its report or standing.
    WaitsChanged { task: u64, waits: Box<[crate::parts::Wait]> },
    /// Notification: the waits report was refused independently of the step; no answer.
    WaitsRefused { task: u64, why: ReportRefusal },
}

impl Ask {
    /// Whether this and the preceding notices cover a delegate move. A late
    /// notice with old phases can replace the connector's previously kept copy.
    #[must_use]
    pub fn covers_delegate_moves(&self, current: &RunContext, covered: bool) -> bool {
        let (told, covers) = match self {
            Self::Start { context, .. }
            | Self::Held { context }
            | Self::Released { context }
            | Self::Closing { context }
            | Self::Ended { context } => (Some(context.as_ref()), true),
            Self::StepMade { context, .. } | Self::StepRefused { context, .. } => (context.as_deref(), true),
            Self::Made { context } | Self::Messaged { context, .. } | Self::Restored { context } => {
                (Some(context.as_ref()), covered)
            }
            Self::Seeded { .. }
            | Self::PersonSeeded { .. }
            | Self::PersonQuestionMade { .. }
            | Self::DelegateMoved { .. }
            | Self::WaitsChanged { .. }
            | Self::WaitsRefused { .. } => {
                return covered;
            }
        };
        let Some(told) = told else { return covered };
        if told.task != current.task {
            return covered;
        }
        if !covers || told.ended_delegates != current.ended_delegates || told.delegates.len() != current.delegates.len()
        {
            return false;
        }
        for (before, after) in told.delegates.iter().zip(&current.delegates) {
            if before.task != after.task || before.phase != after.phase {
                return false;
            }
        }
        true
    }
}

/// A connector's inputs on the procedures port.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// Allocate a task number and check the funding for this kind of work.
    Seed { request: Token, ask: SeedAsk },
    /// Seed a person's task in no project, before the application's task admission.
    SeedPerson { request: Token, person: u64 },
    /// A procedure step's decision.
    Step { task: u64, step: u64, code: u32, decision: ProcedureStep },
    /// Unasked: replace the task's wait report; empty clears it.
    Waits { task: u64, waits: List<Reported> },
    /// Unasked: a procedure is ready to step again.
    Wake { task: u64 },
    /// The connector's translation of a task or tree control.
    Control { reply: ReplyTo, by: Party, control: Control },
    /// Make a batch translated in the root, waiting whole if it lacks resource reports.
    Make {
        /// None lets the engine supply an internal admission reply.
        reply: Option<ReplyTo>,
        reads_project: bool,
        maker: Option<u64>,
        places: Box<[DependencyPlace]>,
        creator: Party,
        batch: Box<[New]>,
    },
    /// Make work an application's own writes depend on. Refuse rather than wait for reports.
    MakeSameDecision {
        /// None lets the engine supply an internal admission reply.
        reply: Option<ReplyTo>,
        creator: Party,
        batch: Box<[New]>,
    },
    /// Make a person question and tell the connector its outcome.
    MakePersonQuestion(Box<PersonQuestion>),
    /// A procedure task’s approval question. The report request cannot make one.
    MakePersonApproval(Box<PersonApproval>),
    /// Make a procedure or person delegate chosen by the application.
    MakeApplicationDelegate {
        /// As with Make, the reply may be left to the engine's admission route.
        reply: Option<ReplyTo>,
        task: u64,
        batch: Box<[New]>,
    },
    /// Apply a party's preflighted question, opening its funding before the making.
    MakePartyPerson(Box<PartyPerson>),
    /// Make connector work with a seed allocated by the core.
    Repair(Box<Repair>),
}

/// A connector's question, made as the calling task or admitted party.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct PersonQuestion {
    pub request: Token,
    pub by: QuestionBy,
    pub project: u32,
    pub address: crate::ops::PersonAddress,
    pub words: Box<[u8]>,
    pub report: u32,
}

/// A task’s approval about its own procedure part.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct PersonApproval {
    pub request: Token,
    pub task: u64,
    pub address: crate::ops::PersonAddress,
    pub words: Box<[u8]>,
    pub state: Box<[u8]>,
    pub part: crate::parts::Part,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QuestionBy {
    Task(u64),
    Party(u64),
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum PersonQuestionRefused {
    Task(TaskRefusal),
    Party(crate::ops::party::Refusal),
}

/// A party's zero-spend person task, admitted with the opens its creation needs.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct PartyPerson {
    pub reply: ReplyTo,
    pub person: u64,
    pub member: New,
    pub opens: (Option<OpenPeriod>, Option<CarvePool>),
}

/// A connector's control on jig's tasks (`jig/docs/design/domain/engine/peers.md`, 5).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Control {
    Cancel(Cancel),
    Fail(Fail),
    Release(Release),
    Compound { project: u32, operations: List<Operation>, period: u64, pool_budget: u64, period_budget: u64 },
}

/// End a live task failed by its application (domain/tasks/lifecycle.md, 13).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Fail {
    pub task: u64,
    pub reason: Box<[u8]>,
}

/// Lift a task's hold and reset its failure counts (domain/tasks/lifecycle-holds.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Release {
    pub task: u64,
    /// Lift only this standing hold revision. `None` leaves the release unfenced.
    pub revision: Option<u64>,
    pub again: Option<bool>,
    pub message: Option<u64>,
}

/// An ended task's stored place, used while admitting an amendment or a party's batch
/// (`jig/docs/design/domain/tasks/README.md`, 4). A stub supplies none of this evidence.
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub struct DependencyPlace {
    pub number: u64,
    pub project: u32,
    pub requester: Party,
    pub root: u64,
    pub depth: u32,
    pub status: Status,
}

/// One connector operation in a project's whole request (jig/docs/design/domain/engine/peers.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    Cancel(Cancel),
    Move(Move),
    /// The engine supplies the amendment's message number in operation order.
    Amend {
        funder: Option<Funder>,
        task: u64,
        stop_run: bool,
        amendment: Box<Amendment>,
    },
    Release(Release),
    Message(Message),
    Stop {
        task: u64,
        hold: u64,
        reason: Box<[u8]>,
    },
}

/// Move a task to a person's tree (domain/tasks/changes.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Move {
    pub task: u64,
    pub reason: Box<[u8]>,
}

/// Authority and accounting view for a run's delegation call.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DelegationContext {
    pub project: u32,
    pub requester: Party,
    /// A held or closing ancestor cannot take a proposal decision.
    pub deciding: bool,
    pub authority: Authority,
    pub numbers: Numbers,
    pub tasks_left: u32,
}

/// The root's translated connector work and its core-allocated seed.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Repair {
    pub seed: RepairSeed,
    pub executor: Executor,
    pub spec: Spec,
    pub contract: Contract,
    pub holdings: Box<[Holding]>,
}

/// A project period to open before making the task.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct OpenPeriod {
    pub reply_to: ReplyTo,
    pub project: u32,
    pub period: u64,
    pub budget: u64,
}

/// A person's pool to carve from the named period before making the task.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct CarvePool {
    pub reply_to: ReplyTo,
    pub project: u32,
    pub person: u64,
    pub period: u64,
    pub budget: u64,
}

/// A person's task in no project (jig/docs/design/domain/authority.md, 6.1).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct PersonSeed {
    pub number: u64,
    pub funder: Funder,
    pub authority: Authority,
    pub opens: (Option<OpenPeriod>, Option<CarvePool>),
}

impl PersonSeed {
    /// The models its authority allows.
    #[must_use]
    pub const fn models(&self) -> Models {
        self.authority.models
    }

    /// The allocated task number.
    #[must_use]
    pub const fn number(&self) -> u64 {
        self.number
    }
}

/// Core-allocated connector work, funded by its project, a person's pool or its requesting task
/// (jig/docs/design/domain/authority.md, 6–6.3).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct RepairSeed {
    pub number: u64,
    pub project: u32,
    pub funder: Funder,
    /// Period and pool opens, in that order, in the decision that makes the task.
    pub opens: (Option<OpenPeriod>, Option<CarvePool>),
    pub authority: Authority,
    pub budget: u64,
}

impl RepairSeed {
    /// The allocated task number for root-owned connector holding translation.
    #[must_use]
    pub const fn number(&self) -> u64 {
        self.number
    }

    /// Make an application-narrowed goal with its task's reservation, never cutting its budget
    /// to fit (jig/docs/design/domain/authority.md, 6.3).
    pub fn goal(
        self,
        task: u64,
        context: &DelegationContext,
        goal: SeededGoal,
        budgets: Budgets,
    ) -> Result<Up, TaskRefusal> {
        if context.tasks_left == 0 {
            return Err(TaskRefusal::Tree);
        }
        if context.authority.delegation.depth == 0 {
            return Err(TaskRefusal::Depth);
        }
        let mut authority = goal.authority;
        authority.delegation.depth = authority.delegation.depth.checked_sub(1).ok_or(TaskRefusal::Depth)?;
        let available = context
            .numbers
            .budget
            .saturating_sub(context.numbers.spent)
            .saturating_sub(context.numbers.spent_below)
            .saturating_sub(context.numbers.reserved);
        if budgets == Budgets::On && available < goal.budget {
            return Err(TaskRefusal::Funding);
        }
        authority.budget.spend = goal.budget;
        Ok(Up::MakeSameDecision {
            reply: None,
            creator: Party::Task(task),
            batch: Box::new([New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: CharterScope::Project,
                number: self.number,
                project: self.project,
                executor: Executor::Agent { charter: goal.charter },
                spec: goal.spec,
                contract: goal.contract,
                numbers: Numbers { budget: goal.budget, spent: 0, spent_below: 0, reserved: 0 },
                authority,
                funder: Funder::Task(task),
                deadline: Deadline::Named,
                label: goal.label,
                flags: goal.flags,
                llm: goal.llm,
                dependencies: Box::new([]),
                holdings: goal.holdings,
                wake: WakePolicy::DEFAULT,
                recurring: None,
                tracked: goal.tracked,
            }]),
        })
    }

    /// Make a single work root beneath a task, with the start's narrowed authority and named spend
    /// (jig/docs/design/domain/authority.md, 6.3).
    #[expect(clippy::too_many_arguments, reason = "the seed binds the work, resolved holdings and current enforcement")]
    pub fn work(
        self,
        task: u64,
        context: &DelegationContext,
        mut delegate: Delegate,
        symbols: Box<[crate::recipes::Symbol]>,
        holdings: Box<[Holding]>,
        wall: skein_lib::Wall,
        budgets: Budgets,
    ) -> Result<Up, TaskRefusal> {
        if self.project != context.project {
            return Err(TaskRefusal::Project);
        }
        if context.tasks_left == 0 {
            return Err(TaskRefusal::Tree);
        }
        let depth = context.authority.delegation.depth.checked_sub(1).ok_or(TaskRefusal::Depth)?;
        if delegate.recipe.is_none()
            || delegate.recipes.is_none()
            || delegate.budget != Budget::Named
            || !delegate.dependencies.is_empty()
            || !delegate.symbolic_grants.is_empty()
        {
            return Err(TaskRefusal::Batch);
        }
        let available = context
            .numbers
            .budget
            .saturating_sub(context.numbers.spent)
            .saturating_sub(context.numbers.spent_below)
            .saturating_sub(context.numbers.reserved);
        let budget = delegate.authority.budget.spend;
        if budgets == Budgets::On && budget > available {
            return Err(TaskRefusal::Funding);
        }
        let kind = match delegate.executor {
            Executor::Agent { charter } => crate::ops::AuthorityExecutor::Charter(charter),
            Executor::Procedure { code, .. } => crate::ops::AuthorityExecutor::Procedure(code),
            Executor::Person(_) | Executor::Job { .. } => return Err(TaskRefusal::Executor),
        };
        if !context.authority.delegation.kinds.contains(&kind) {
            return Err(TaskRefusal::Executor);
        }
        delegate.authority.delegation.depth = delegate.authority.delegation.depth.min(depth);
        if let Deadline::Span(span) = delegate.deadline {
            delegate.authority.budget.deadline =
                Some(skein_lib::Wall::from_nanos(wall.as_nanos().saturating_add(span.as_nanos())));
        }
        Ok(Up::MakeSameDecision {
            reply: None,
            creator: Party::Task(task),
            batch: Box::new([New {
                recipe: delegate.recipe,
                recipes: delegate.recipes,
                symbols,
                charter: delegate.charter,
                cadence: None,
                charter_scope: delegate.charter_scope,
                number: self.number,
                project: self.project,
                executor: delegate.executor,
                spec: delegate.spec,
                contract: delegate.contract,
                numbers: Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
                authority: delegate.authority,
                funder: Funder::Task(task),
                deadline: Deadline::Named,
                label: delegate.label,
                flags: delegate.flags,
                llm: delegate.llm,
                dependencies: Box::new([]),
                holdings,
                wake: delegate.wake.unwrap_or(WakePolicy::DEFAULT),
                wake_mark: delegate.wake_mark,
                recurring: None,
                tracked: delegate.tracked,
            }]),
        })
    }

    /// Ask a person as an application-made delegate (jig/docs/design/domain/authority.md, 6.3).
    pub fn person(
        self,
        task: u64,
        context: &DelegationContext,
        person: crate::ops::PersonAddress,
        spec: Spec,
        contract: Contract,
    ) -> Result<Up, TaskRefusal> {
        let member = self.person_member(task, context, person, spec, contract)?;
        Ok(Up::MakeApplicationDelegate { reply: None, task, batch: Box::new([member]) })
    }

    /// Prepare just the person task when the caller owns the reply and the route.
    pub fn person_member(
        self,
        task: u64,
        context: &DelegationContext,
        person: crate::ops::PersonAddress,
        spec: Spec,
        contract: Contract,
    ) -> Result<New, TaskRefusal> {
        if context.tasks_left == 0 {
            return Err(TaskRefusal::Tree);
        }
        if context.authority.delegation.depth == 0 {
            return Err(TaskRefusal::Depth);
        }
        if self.project != context.project {
            return Err(TaskRefusal::Project);
        }
        Ok(New {
            wake_mark: false,
            recipe: None,
            recipes: None,
            symbols: Box::new([]),
            charter: None,
            cadence: None,
            charter_scope: CharterScope::Project,
            number: self.number,
            project: self.project,
            executor: Executor::Person(person),
            spec,
            contract,
            numbers: Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
            authority: Authority {
                tools: crate::ops::Tools(0),
                models: Models::Named(0),
                grants: Box::new([]),
                delegation: crate::ops::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                budget: crate::ops::Budget { spend: 0, deadline: context.authority.budget.deadline },
                notes: crate::ops::Scopes(0),
                note_resources: Box::new([]),
            },
            funder: Funder::Task(task),
            deadline: Deadline::Named,
            label: 0,
            flags: Flags::PLAIN,
            llm: None,
            dependencies: Box::new([]),
            holdings: Box::new([]),
            wake: WakePolicy::DEFAULT,
            recurring: None,
            tracked: None,
        })
    }

    /// Root-made procedure delegate, checking its requester's room, depth and funding,
    /// without requiring an agent-selectable delegation kind (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
    /// Its spend is the seed's budget cut to what the requester has left; a spend of 0 is
    /// refused `Funding` only with budgets on (jig/docs/design/domain/authority-budgets.md, 2).
    #[expect(clippy::too_many_arguments, reason = "the seed binds the delegate, its code and current enforcement")]
    pub fn delegate(
        self,
        task: u64,
        context: &DelegationContext,
        connector: u16,
        code: u32,
        spec: Spec,
        contract: Contract,
        budgets: Budgets,
    ) -> Result<Up, TaskRefusal> {
        if context.tasks_left == 0 {
            return Err(TaskRefusal::Tree);
        }
        let mut authority = context.authority.clone();
        authority.delegation.depth = authority.delegation.depth.checked_sub(1).ok_or(TaskRefusal::Depth)?;
        authority.budget.spend = self.budget.min(
            context
                .numbers
                .budget
                .saturating_sub(context.numbers.spent)
                .saturating_sub(context.numbers.spent_below)
                .saturating_sub(context.numbers.reserved),
        );
        if budgets == Budgets::On && authority.budget.spend == 0 {
            return Err(TaskRefusal::Funding);
        }
        Ok(Up::MakeApplicationDelegate {
            reply: Some(ReplyTo::new(Token::new(self.number))),
            task,
            batch: Box::new([New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: CharterScope::Project,
                number: self.number,
                project: self.project,
                executor: Executor::Procedure { connector, code },
                spec,
                contract,
                numbers: Numbers { budget: authority.budget.spend, spent: 0, spent_below: 0, reserved: 0 },
                authority,
                funder: Funder::Task(task),
                deadline: Deadline::Named,
                label: 0,
                flags: Flags::PLAIN,
                llm: None,
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        })
    }
}
