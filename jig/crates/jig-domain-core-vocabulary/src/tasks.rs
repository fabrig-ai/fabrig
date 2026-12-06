//! The tasks child's values at the engine boundary (jig/docs/design/domain/engine/README.md, 3).

pub use jig_domain_tasks::{
    ANSWER_NOTICE_BYTES, AccountWhy, Active, ActivityLine, Added, AddressChange, AgentPart, Amendment,
    AmendmentHistory, AnswerLine, AttemptRow, Authority, AuthorityExecutor, Bound, Budget, Cadence, CadenceState,
    Cancel, Capacity, CapacityAction, CapacityCause, CapacityRefusal, CardLink, Change, ChangeTitle, CharterRef,
    CharterScope, Circle, Class, Closer, Closing, Concluded, ConnectorHolding, Contract, CutDescriptions, Deadline,
    DecidedLlm, DecidedLlmLater, DecidedModel, DecidedProposal, DeferUntil, Deferral, DeferralRefusal, DelegateState,
    Delegation, DelegationContext, Edge, End, EndKind, EndedBy, EndedByParty, EndedByProject, EndedTrackedByProject,
    EndedWorkByProject, Ending, Endings, Escalation, EscalationDecider, EscalationHolder, EscalationOutcome, Exceeded,
    Executor, ExecutorPart, FieldRule, Flags, Fresh, Funder, FundingRecord, Grace, Grant, Guide, HOLD_ACCOUNT_BYTES,
    HOLD_WORDS, Heard, Held, History, Hold, HoldRow, HoldSource, Holding, HoldingState, HostedRun, IdleBound,
    InvalidResult, JobPart, JobSpec, KeptMessage, KeptStart, Key, Last, Limits, Line, LiveRoom, LlmChoice, LlmFault,
    LlmLater, MODELS, MessageKind, Mode, ModelEffort, Models, MoveRefusal, NOW_HEADLINE, NOW_LINE, Name, New, Newest,
    NewsClass, NewsWait, NoticeCredit, NoticeState, Numbers, OpenAttempt, Owner, Parameter, Part, PartKey, PartKind,
    Party, Passed, Pattern, Payer, PeriodTimes, PersonAction, PersonAddress, PersonAnswer, PersonOffer, PersonPart,
    PersonProposal, PersonProposalState, PersonStallNotice, PersonWait, Phase, PlacedHold, PoolSlots, Problem,
    ProcedurePart, Proposal, ProposalAction, ProposalHolder, ProposalKind, ProposalOutcome, ProposalRow, ProposalState,
    QuestionAnswerNotice, QuestionAnswerer, QuestionCredit, QuestionLine, QuestionOffer, QuestionRelay,
    QuestionResolution, REASON_BYTES, REASON_NAMES, REPORT_FLOOR, Reasons, Recipe, RecipeCharter, RecipeCount,
    RecipeExecutor, RecipeName, RecipeTemplate, Recipes, RecurringOverlap, RecurringState, RecurringTemplate, Refusal,
    ReplyHint, ResourceScope, RestoreBound, ResultField, ResultFollowups, ResultKind, ResultRow, ResultsWake,
    Retention, RetentionRow, RetentionStage, Retries, Retry, RetryNotice, Revisions, RoomWait, RunBound, RunContext,
    RunSources, RunStop, SAVED_EFFORTS, SETTINGS_ITEMS, STANDARD_SPEED, STOOD_WORDS, SUMMARY_TEXT, SavedEffort,
    SavedResource, Scope, Scopes, Session, SessionEnd, Setting, SettingEdit, SettingHead, Settings, SettingsOutcome,
    SettingsRevision, Spec, Stage, Status, Stored, Stub, Subscription, SubscriptionKind, SummaryEnding, SummaryEndings,
    SummaryResult, SummaryResultKind, SuspendWhy, Suspended, Suspension, Symbol, Talk, TaskPurpose, TaskRecord,
    TaskResult, TaskSummary, TemplateBudget, TemplateDeadline, Tools, Tracking, Tries, Update, UpdateObject,
    VERDICT_FIELDS, Verdict, WAIT_WORDS, WakePolicy, WakeRule, Was, Why, Word, WorkRecipes, WorkRecord, Writer,
    WriterSlot, finish_requested, freeing_count, hold_words, shaped, stored_bytes, subscription_capacity,
    summary_bytes, terminal_bytes, valid_authority, valid_contract, valid_spec,
};

/// Gathering executor classification.
pub mod gathering {
    pub use jig_domain_tasks::gathering::executor;
}

/// Values shared with the recipe records.
pub mod recipes {
    pub use jig_domain_tasks::recipes::{Edge, WorkOrigin};
}

pub use jig_domain_tasks::timeline;
