//! The tasks child: bounded live lifecycle, immutable dependencies and authentic
//! finite funding (programming-model.md, section 4.5; domain/tasks/README.md, sections 2–4 and domain/tasks/lifecycle.md and domain/tasks/README.md, section 5). It keeps live task rows and name indices, retry timers,
//! configured agent charters, period/pool ledgers and optional diagnostic facts.
//! It keeps bounded pointers to ended results named by live work. It never knows protocol bytes, worker channels, connector internals, people
//! authentication or the authority child's policy tables. Root supplies those
//! decisions through independent semantic types.
//!
//! `Domain::new` starts restoring. `Stored::Live`, `Stored::Ledger`, `Stored::Stub`,
//! `Stored::Writer` and `Stored::Pool`
//! enter `Restore`; `Check` validates the complete live graph and authentic
//! financial reservations before the store switches. `Restored` replays bounded
//! activation/adoption outputs after the start's mark is durable. Retained
//! ended rows remain in root storage and cannot re-enter live state

//!
//! Current per-project resource access is a transient connector report cache.
//! Unavailability refuses holds and holds live tasks; context narrowing stops
//! a claimed run writer. Committed effect writers settle normally.
//! `step` receives root-authorized batches, finite-source inputs and
//! lifecycle notifications. Reply-bearing inputs have one terminal reply;
//! notifications can be ignored when stale. Priced turns/terminals preflight
//! the whole lifecycle/financial admission before posting the new cumulative
//! expense delta. Root owns exact transport replay proof and transcript rows;
//! tasks keeps no replay receipt or result-delivery credit

//!
//! `Request::Activate` carries a bounded `RunContext`, not rendered
//! bytes or a second mutable task ledger. Root gathers the brief and
//! claims the task. `Request::Close` awaits root's closing obligations;
//! `Ended`, the retained task row, and original-source
//! posting share one atomic decision. The current root exposes person result notices and
//! delays outward replies/effects until durability; retained result reads
//! remain the root's route (domain/tasks/lifecycle.md, section 7; domain/engine/decisions.md, section 1.6, and domain/engine/executors.md, section 1, and domain/engine/briefs.md, section 1).
//!
//! `fire` expires at most one projected retry timer per call and advances bounded
//! cascades into an uncapped output queue. `valid` checks edge and retained-count
//! representability. `stored_bytes` measures existing row heap
//! without cloning; `Domain::funding` borrows authentic finite accounting without
//! creating a mutable root shadow (domain/tasks/README.md, section 5).
//! Current chat construction supplies a report contract and empty parameters.
//! A held person chat owns one bounded semantic escalation revision/recipient
//! or rejected reason. Root authenticates its read/decision route, resolves
//! eligibility and owns immutable transport history; this child accepts/rejects/
//! passes only the authorized hold revision. A hold revision changes when the
//! task is held anew or its reason changes; passing changes only its recipient.
//! Task spec and person revisions are kept in live and ended rows separately
//! from history (client/domain/contract/documents.md, section 2).
//!
//! | Kept state | Event | Next state | Emits |
//! |---|---|---|---|
//! | unheld | hold begins | hold revision + 1, routing | save, escalation needed |
//! | held | reason changes | hold revision + 1, routing | save, escalation needed |
//! | waiting escalation | pass or reroute | same revision, new recipient | save, wake |
//! | current spec | changed amendment | spec revision + 1 | history, save, message |
//! | person question | changed spec/dependencies/address or holder released | person revision + 1 | save, message |
//! | person inputs | dependency result arrives | person revision + 1 | save |
//! | any revisions | spend, turn, priority, delegate phase | same revisions | ordinary outputs |
//! Agent and procedure executors are routed. The root checks retained inputs
//! before delegation.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;
mod account_holds;
mod activity;
mod admission;
mod attempts;
mod batch;
mod boundary;
mod cadence;
mod capacity;
mod changed;
mod close_project;

mod closer;
mod closing;
mod connector_holdings;
pub use closer::CLOSER_WORDS;
mod compound;
mod context;
mod control;
mod delegate_moves;
pub use compound::{CompoundAdmission, CompoundContext, CompoundTask, Operation};
mod domain;
mod payer;
pub use payer::{Payer, PayerLink};
mod escalation;
mod facts;
mod failed;
mod failures;
mod flags;
pub mod gathering;
mod goals;
pub use gathering::Concluded;
mod grace;
#[doc(hidden)]
pub use flags::shaped;
pub use flags::{Closer, EndedBy, Flags, Retention};
mod funders;
mod hold_origin;
mod hold_words;
pub use hold_words::{HOLD_WORDS, HoldWords, hold_words};
pub use words::KeptMessage;
mod holds;
mod inbox;
pub use inbox::words_address;
mod words;
pub use words::directing_words;
mod decision_holdings;
pub use decision_holdings::DecisionRef;
pub use jig_domain_contract::ops::{AskedAbove, Deferral, Heard, HoldingState, SavedEffort};
mod cards;
pub use cards::{CardLink, CardRefusal, MakingCard};
mod deferrals;
pub use deferrals::DEFERRAL_WORDS;
mod index;
mod inspect;
mod questions;
mod reasons;
pub use index::{
    Edge, EndedByParty, EndedByProject, EndedTrackedByProject, EndedWorkByProject, Endings, Newest, ResultRow, Update,
    UpdateObject,
};
pub use reasons::{ALWAYS_OFFERED_NAMES, REASON_NAMES, Reasons, offered};
mod limits;
mod llm;
mod moving;
mod notice_room;
mod owned;
mod parts;
mod periods;
mod placed;
mod positions;
pub use notice_room::NoticeCredit;
pub use placed::{Mode, Owner, PlacedHold, Scope};
pub use positions::{AnswerLine, ProposalRow, QuestionAnswerNotice, QuestionLine, QuestionResolution};
pub use questions::ANSWER_NOTICE_BYTES;
mod charter_binding;
mod person;
mod person_proposals;
mod procedure;
mod project_charters;
mod proposals;
pub mod recipes;
pub use recipes::{RecipeOrigin, WorkRecord};
mod recurring;
mod refs;
mod retire;
mod room;
pub use room::{LiveRoom, RoomWait, freeing_count};
mod run;
mod runtime;
mod session;
pub use session::{
    Session, SessionEnd, SessionWake, TALK_LAPSE, Talk, TalkState, context_bound, quiet_span, session_end, talk_state,
};
mod settings;
mod settings_moves;
mod standing;
mod summary;
pub mod timeline;
pub use summary::{
    RetentionRow, RetentionStage, SUMMARY_TEXT, SummaryEnding, SummaryEndings, SummaryResult, SummaryResultKind,
    TaskSummary,
};
mod stored;
mod stuck;
pub use stored::failure::{RestoreBound, RestoreCause, RestoreFailure, RestoreLlmWhy};
pub use subscriptions::kept_capacity as subscription_capacity;
mod subscriptions;
#[cfg(test)]
mod tests;
mod value;
mod verdict;
mod waiting;
mod waits;
mod wake;
mod writers;
pub use activity::{
    ActivityLine, DecidedLlm, DecidedLlmLater, DecidedModel, DecidedProposal, EndKind, Fresh, Line, NOW_HEADLINE,
    NOW_LINE, STOOD_WORDS, Why, line_bytes_limit, lines_per_decision,
};
pub use batch::{MakeOrigin, bounded_batch, valid_authority, valid_contract, valid_spec};
pub use jig_domain_contract::ops::{CutDescriptions, RunBound, RunStop};

/// The smallest answer capacity for a new report to a person or role.
pub const REPORT_FLOOR: u32 = 256;
pub use boundary::{
    Accepted, Active, Added, AgentPart, Bound, Cadence, CadenceState, Cause, ChangeTitle, CharterScope, Circle,
    Closing, ConnectorHolding, Contract, Deadline, DelegateState, DelegationContext, End, Ending, Event, Exceeded,
    Executor, ExecutorPart, FieldRule, Hold, HoldSource, Holding, HoldingEntry, HoldingEntryKind, HoldingRef,
    HostedRun, IdleBound, InvalidResult, JobPart, JobSpec, KeptStart, Key, Message, MessageKind, Name, New, NewsClass,
    NewsWait, NoticeState, NumberedEntry, Parameter, Party, Passed, PersonAddress, PersonAnswer, PersonOffer,
    PersonPart, PersonStallNotice, PersonWait, Phase, PoolSlots, Problem, ProcedureDecision, ProcedureInput,
    ProcedureMessage, ProcedurePart, ProcedureTakes, QuestionAnswerer, QuestionCredit, QuestionNotice, QuestionOffer,
    QuestionRelay, RecurringOverlap, RecurringState, RecurringTemplate, Refusal, ReplyHint, Request, ResourceAccess,
    ResultField, ResultFollowups, ResultKind, ResultsWake, Revisions, RunContext, SavedResource, SettingsRevision,
    Spec, Stage, Status, StepEnd, Stored, Stub, Subscription, SubscriptionKind, SuspendWhy, Suspended, Suspension,
    TaskPurpose, TaskRecord, TaskResult, Verdict, WakePolicy, WakeRule, Was, Word, Writer, WriterSlot,
};
pub use boundary::{
    Hint, MessageFamily, Separate, Slot, Spoken, WAIT_WORDS, finish_requested, message_family, procedure_input,
    word_payload_bytes,
};
pub use capacity::{Capacity, CapacityAction, CapacityCause, CapacityRefusal};
pub use charter_binding::{CharterBinding, bound_executor};

pub use control::{
    AddressChange, Amend, Amendment, AmendmentHistory, AttemptRow, BUILD_BYTES, Cancel, Change, ClaimSources,
    DependencyPlace, Fail, GUIDE_TEXT_BYTES, GUIDES, Guide, Held, History, HoldRow, OpenAttempt, Release, RunSources,
    Settings, Tracking, address_admit, check_mark_requester, instruction_admit,
};
mod work_moves;

pub use deferrals::DEFERRAL_HORIZON;
pub use domain::{
    Domain, HoldingAdmission, ViewTask, deadline, fire, step, step_with_charters, step_with_holding_admission,
    step_with_procedure_card, view_phase,
};
pub use escalation::{
    Escalation, EscalationContext, EscalationDecider, EscalationDecision, EscalationHolder, EscalationOutcome,
};
pub use facts::Fact;
pub use failures::{Class, Retries, Retry, Tries};
pub use funders::FundingRecord;
pub use grace::Grace;
pub use holds::{Report as ResourceReport, valid_name};
pub use limits::{Limits, VERDICT_FIELDS, valid};
pub use llm::{
    AccountWhy, CatalogueModel, CharterModels, ChoiceRefusal, DeclaredSpeed, EffortLevels, LlmChoice, LlmFault,
    LlmLater, MODEL_NAME_BYTES, MODELS, ModelEffort, STANDARD_SPEED,
};
/// One possible entry per selected slot: first and later each have a main and up to `MODELS` sub-agents.
pub const SAVED_EFFORTS: u32 = 2 * (1 + MODELS);
pub use moving::Move;
pub use owned::{batch_bytes, phase_bound, phase_bytes, stored_bytes, summary_bytes, task_bytes, terminal_bytes};
pub use parts::{Part, PartKey, PartKind};
pub use periods::PeriodTimes;
pub use proposals::{
    PROPOSAL_WITHOUT_TASK, PersonAction, PersonProposal, PersonProposalState, Proposal, ProposalAction,
    ProposalDecision, ProposalHolder, ProposalKind, ProposalOutcome, ProposalState, SETTINGS_ITEMS, Setting,
    SettingEdit, SettingHead, SettingsDecision, SettingsOutcome,
};
pub use questions::holdings::{holding_entry, pace::HOLDING_PACE};
pub use questions::{OpenQuestion, QuestionTicket, WaitingQuestion};
pub use runtime::{REASON_BYTES, RetryNotice};
pub use value::{
    Authority, AuthorityExecutor, Budget, Delegation, Funder, Grant, Last, Models, Numbers, Pattern, ResourceScope,
    Scopes, Tools,
};
pub use wake::valid as wake_valid;
pub use writers::{ClaimRefusal, InvalidWrite, InvalidWrites};

pub use run::ends::own_question;
pub use run::run_attempt;

/// Maximum bytes in a connector's retained hold account.
pub use hold_origin::ACCOUNT_BYTES as HOLD_ACCOUNT_BYTES;

/// What the core's settings hold, which this child sizes by (domain/engine/settings.md, 8).
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub struct Kept {
    pub revisions: u32,
    pub versions: u32,
}

pub use jig_domain_contract::ops::{DeferUntil, DeferralRefusal};
pub use jig_domain_contract::resources::{ResourceKind, Rule as HoldKind, Taken};

pub use jig_domain_contract::recipes::{
    CharterRef, InvalidRecipe, MoveRefusal, Name as RecipeName, Parameters, Recipe, RecipeCharter, RecipeCount,
    RecipeExecutor, RecipeFault, RecipeTemplate, Recipes, Symbol, TemplateBudget, TemplateDeadline, WorkRecipes,
};

/// A word from a task's own subscription timer (domain/tasks/messages.md, 4).
#[must_use]
pub fn own_timer(task: u64, word: &Word) -> bool {
    word.from == Party::Task(task) && Reasons::of(&word.kind) == Reasons::TIMER
}
