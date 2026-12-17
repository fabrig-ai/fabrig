//! The forge connector's top (jig's domain/connectors.md, sections 2–3, and domain/connectors-effects.md, section 1, and domain/connectors-facts.md, section 1, and domain/connectors-procedures.md, section 1, and domain/connectors.md, sections 7–8;
//! domain/forge/README.md, section 3 and domain/forge/adoption.md and domain/forge/keeping-up.md and domain/forge/effects.md, section 1, and domain/forge/topics.md, section 1 and domain/forge/change/README.md and domain/forge/queues.md and domain/forge/updates.md, section 1 and domain/forge/branches.md and domain/forge/issues.md). It keeps adopted repositories, resource
//! holds, writer slots, subscriptions, procedure and projection rows, and
//! outbox entries. The client alone executes API calls; change and issues
//! decide policy without retained state.
//!
//! `step` accepts one parent or client event. Saves and erases join the
//! parent's decision. `Committed` is the only way a newly enqueued effect
//! reaches the client. `resume` and `fire` drive the client after earlier
//! saves have crossed that barrier. The top never knows tasks beyond numbers,
//! authorization grants. Its public projections encode the visitor records
//! (temper/docs/design/client/forge/README.md, 9).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(test, expect(clippy::disallowed_macros, reason = "step tests use ordinary Rust assertions and fixtures"))]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;

#[rustfmt::skip]
mod generated {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "generated outbound translations uniformly borrow the domain value"
    )]
    pub(crate) mod public;
}

pub use address::{PULL_ADDRESS_BYTES, charter_address, host, pull_address};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::address;
pub use temper_engine_domain_forge_vocabulary::*;
mod adoption;
pub use adoption::{
    AdoptionFacts, DelegateOpening, MilestoneOpening, MilestoneWork, WaysRefusal, WorkDescription, adopted_repository,
};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod approvals;
pub use approvals::role_name;
mod change_history;
pub(crate) mod dot_goal;
pub mod goal_plan;
pub mod history;
pub mod hold_account;
mod landing_proofs;
#[path = "milestones.rs"]
mod milestone_rows;
mod readiness;
mod recheck;
mod report;
pub use report::{Report, WAIT_REPORT, age_words, wait_kind};
mod room;
mod settling;
mod stall;
mod tree_reads;
mod waits;
pub(crate) mod walk;
pub use approvals::{ApprovalWait, ShortApproval};
pub use settling::gates_settled;
pub use temper_engine_domain_forge_vocabulary::boundary;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod brief;
mod brief_ci;
mod brief_decided;
mod brief_document;
mod brief_findings;
pub use brief_words::{BriefFate, BriefUnread};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::brief_words;
mod capabilities;
pub mod jobs;
pub use jobs::CLOSE_HOOK;
mod copy_tree;
mod repository_revision;
mod temper_revision;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod workflows;
pub use copy_tree::CopyTree;
pub use workflows::{WORKFLOW_BYTES, WORKFLOWS, workflow_names};
mod ci;
mod ci_checks;
pub(crate) use ci_checks::ci_checks;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod closer;
mod execution;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::commit;
mod connect;
pub use closer::{CloserPark, CloserRow};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod status;
pub use status::{
    BRIEF_POINT_BOUND, BRIEF_POINT_BYTES, BRIEF_POINTS, Brief, LookAct, Looked, LookedAnswer, PURPOSE_NAME_BYTES,
    PURPOSE_PIECES, PURPOSES, PersonBrief, PointTone, ProjectFacts, Purpose, RECENT_MAIN, RECENT_SPAN, SITTING,
    StatusRunning, StatusView, brief_from_report, record_project_landing, status_subject,
};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod away;
mod cards;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod devices;
pub use devices::{
    AddDevice, DEVICES, DEVICES_SUBJECT, Device, DeviceAnswer, DeviceRefusal, DeviceView, DevicesView, Push, PushAnswer,
};
pub mod findings;
pub use away::{
    AskedView, CardWhy, ChatCard, DECIDED_DAY_NS, DECIDED_KEPT_NS, DECIDED_OPTION_BYTES, DECIDED_OPTIONS,
    DECIDED_QUESTION_BYTES, DECIDED_WHY_BYTES, DECISIONS_SHOWN, DIAL_SUBJECT, Decided, DecidedCall, DecidedFeedback,
    DecisionAnswer, DecisionView, DecisionsView, Dial, DialPosition, DialsView, OverturnAnswer, QuestionDecision,
    SetDialAnswer, decided_answer_bytes, decided_card_words, decided_subject,
};
pub use findings::{
    AnswerFinding, AnswerFindingAnswer, AreaInForce, AreaRevision, AreaRow, AreasInForce, AreasSource, Because,
    BlameAct, Delivery, EscalateAct, Escalation, FileFinding, FileFindingAnswer, Filer, Finding, FindingAnswer,
    FindingDone, FindingKind, FindingRefusal, FindingReply, FindingRow, FindingState, FindingWrite, Findings,
    GoalAcceptance, HandFinding, HandFindingAnswer, Holder, RepairAct, ReturnFinding, Severity, Triage, TriageFinding,
    TriageFindingAnswer, VerdictFiling, findings_subject, owner,
};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod dismissed;
pub use dismissed::{DISMISSED_SUBJECT, DismissAnswer, PersonFact};
mod change_ci;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod domain;
pub use domain::WaitingPiece;
pub use domain::handed_files::{
    ATTEMPT_WORDS as HAND_ATTEMPT_WORDS, HandPiece, PIECE_BYTES as HANDED_PIECE_BYTES,
    closed_words as hand_closed_words,
};
pub use domain::make::{BOT_EMAIL, BOT_LOGIN};
pub use domain::warm::{WarmFailure, WarmReport, WarmRow};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::effect_words;
pub use temper_engine_domain_forge_vocabulary::effect_words::error_words as forge_error_words;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::forge_user;
mod forges;
pub use forge_user::{FORGE_PROVIDER, key_user, user_key};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod follow_check;
pub mod follows;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::gates;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod held;
pub mod items;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::judge;
mod kinds;
pub use follows::{
    FollowAct, FollowCommit, FollowEntry, FollowLag, FollowParity, FollowQuestion, FollowRefusal, FollowRow,
    FollowSkip, FollowState, FollowVerdict, followed,
};
mod forming;
mod train_refusal;
pub use forming::{Selection, WaitingUnit, select_units};
mod close;
pub use close::{CloseRepair, change_attention};
pub mod change_claims;
mod job_history;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod landing;
pub use landing::push_words;
mod landing_history;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod landing_log;
pub mod preparation;
pub use landing_log::{LOGGED_TITLE_BYTES, capture_main, logged_change};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::limits;
mod link;
mod link_account;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod making;
pub use making::{
    MakeFailure, MakeFrom, MakeInto, MakeRefusal, MakeStep, MakingFailed, MakingKey, MakingState, RepositoryMaking,
};
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod panel;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod public;
pub use public::{PublicAsk, PublicMade, PublicTask};

mod playground;
pub use red::{JobLog, RedNews, RedOn, red_news_words};
pub use result::{ChangeResult, ResultText};
pub use temper_engine_domain_forge_vocabulary::purpose;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::red;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::result;
mod conversion;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod reconcile;
mod unmade;
pub use refusal::branch_name;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
use temper_engine_domain_forge_vocabulary::refusal;
mod removal;
pub use refusal::{RefusalCause, bound_words};
pub mod runs;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod views;
pub use reconcile::{MissingLink, Need, RecordKind};
pub mod resources;
pub use domain::temper_dir::{judge_tree, project_charters, revision_files};
pub use settings::ForgeCharters;
pub use temper_engine_domain_forge_vocabulary::settings;
pub use temper_protocol_temper_dir::{CharterRoom, DeploymentCharters, FloorReviewer, WakeRoom};
#[cfg(test)]
mod fuzzy;
#[cfg(test)]
#[path = "tests/public.rs"]
mod public_tests;
mod settle;
mod standing;
#[cfg(test)]
mod tests;
pub use temper_engine_domain_forge_vocabulary::text;
pub mod test_results;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod tiers;
pub use tiers::tier_report_words;
mod topics;
#[expect(hidden_glob_reexports, reason = "the top keeps its module visibility around the shared vocabulary")]
mod verification;
pub use brief::{CHAT_FILES_SECTION_BYTES, DOCUMENTS_SECTION_BYTES, HOME_SECTION_BYTES, hex, home_access_reason};
pub use commit::commit_text;
pub use domain::full::Reservation as RoomReservation;
pub use domain::{
    DEFAULT_CHANGE_TITLE, Domain, RestoreFit, RestoreRow, RestoreSet, StartLink, TaskHold, adoption_up, fire, resume,
    step, tag, untag, writer,
};
pub use gates::{GateCandidate, GateLast, GatePattern, Requires, Touched, covers, covers_branch, touched};
pub use judge::{Criterion, Freshness as JudgeFreshness, Reviewer, Verdict as JudgeVerdict};
pub use limits::{
    BOT_LOGIN_SUFFIX, CONNECT_WHY_BYTES, FIRST_NAME_BYTES, Limits, STOPPED_TEXT_BYTES, TierLimits, valid,
};
pub use panel::{
    MARKED, PANEL_AHEAD, PANEL_GATES, PANEL_NAME_BYTES, Panel, PanelApproval, PanelGate, PanelQuestion, PanelQuestions,
    PanelSource, PanelStands, PanelStep, PanelUsed, PanelWait, ReviewFacts, ReviewRead, UnmappedReview,
};
pub use room::Waiter as RoomWaiter;
pub use temper_engine_domain_forge_landing::CHECK_NAME_BYTES;
pub use temper_engine_domain_forge_landing::{
    Combine as LandingCombine, GateReport, Hold as LandingHold, Leave as LandingLeave, Phase as LandingPhase,
    Stuck as LandingStuck,
};
pub use verification::LandingRed;
pub use views::{
    APPROVALS_SUBJECT, ChangesLanded, ChangesQueue, ChangesQueued, ChangesView, DependencyView, Document,
    FollowLagEntry, FollowView, FollowsView, GateProof, LandingGate, LandingLine, LandingMember, LandingRound,
    LandingSearch, LandingSearchTests, LandingStep, LandingTrain, LandingView, LandingWait, LandingWaitFor,
    LandingsView, PrefixJudgement, RefusedTrain, RefusedTrainCause, SearchPass, SearchSelection, TrainLanding,
    changes_subject, follows_subject, landings_subject,
};
