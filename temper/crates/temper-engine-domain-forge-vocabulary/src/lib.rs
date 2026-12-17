//! The forge connector top's vocabulary: what crosses its edge
//! (temper/docs/design/domain/forge/README.md, section 3).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::must_use_candidate, reason = "the vocabulary exposes the forge top's existing value operations")]
#![expect(clippy::disallowed_macros, reason = "kind 11 requires Default: both flags false with none")]
extern crate alloc;

#[rustfmt::skip]
mod generated {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "generated outbound translations uniformly borrow the domain value"
    )]
    pub(crate) mod client_wire;
}
use alloc::boxed::Box;

/// A landing repair found only flakes (domain/forge/change/repairs.md).
pub const REPAIR_FLAKE: u32 = 1;
pub const REPAIR_NO_TEST: u32 = 2;

/// Task-held forge resource symbols (temper/docs/design/domain/copies/README.md, 2).
pub const GOAL_BRANCH_SYMBOL: u16 = 1;
pub const COPY_SYMBOL: u16 = 2;

pub mod address;
pub mod approvals;
pub mod away;
pub mod boundary;
pub mod brief;
pub mod brief_words;
pub mod change_llm_text;
pub mod change_way;
pub use change_way::WAY_CHANGE;
pub mod change_words;
pub mod checks;
pub mod closer;
pub mod closer_words;
pub mod commit;
pub mod devices;
pub mod dismissed;
pub mod domain;
pub mod effect_words;
pub mod findings;
pub mod follow_check;
pub mod follows;
pub mod forge_user;
pub mod gates;
pub mod held;
pub mod history;
pub mod hold_words;
pub mod items;
pub mod judge;
mod landed_draft_row;
pub mod landing;
pub mod landing_log;
pub mod limits;
pub mod make;
pub mod milestones;
pub use milestones::{MilestoneEnd, MilestoneLanding, MilestoneOutcome, MilestoneRow, MilestoneTotals};
pub mod making;
pub mod panel;
pub mod parts;
pub mod playground_story;
pub mod preparation;
pub mod public;
pub mod purpose;
mod raised;
pub mod reconcile;
pub mod red;
pub mod reds;
pub mod refusal;
pub mod relay_route;
pub mod resources;
pub mod restore;
pub mod result;
pub mod routing;
pub mod settings;
pub mod status;
#[cfg(test)]
mod tests;
pub mod text;
pub mod tier_report;
pub mod tiers;
pub use tiers::{TierAct, TierActRequest, TierRefusal};
mod copies;
pub mod verification;
pub mod views;
pub mod workflows;
pub use copies::*;
pub mod workspace;
pub use workspace::{DocumentEdit, DocumentsChange, EditedDocument};
pub mod writes;
pub use writes::{Actor, Full, Seen, Sender, WRITES, WriteState, Writes, Written};

pub use address::{PULL_ADDRESS_BYTES, compare_address, host, pull_address};
pub use approvals::{ApprovalWait, ShortApproval};
pub use away::{
    AskedView, CardWhy, ChatCard, DECIDED_DAY_NS, DECIDED_KEPT_NS, DECIDED_OPTION_BYTES, DECIDED_OPTIONS,
    DECIDED_QUESTION_BYTES, DECIDED_WHY_BYTES, DECISIONS_SHOWN, DIAL_SUBJECT, Decided, DecidedCall, DecidedEnd,
    DecidedFeedback, DecidedTask, DecisionAnswer, DecisionView, DecisionsView, Dial, DialPosition, DialsView,
    OverturnAnswer, QuestionDecision, SetDialAnswer, decided_answer_bytes, decided_subject,
};
pub use brief_words::{BriefFate, BriefUnread};
pub use closer::CloserRow;
pub use devices::{
    AddDevice, DEVICES, DEVICES_SUBJECT, Device, DeviceAnswer, DeviceRefusal, DeviceView, DevicesView, Push, PushAnswer,
};
pub use dismissed::{DISMISSED_SUBJECT, DismissAnswer, PersonFact};
pub use findings::{
    AnswerFinding, AnswerFindingAnswer, AreaInForce, AreaRevision, AreaRow, AreasInForce, AreasSource, Because,
    BlameAct, BlameMove, BlameStrength, BlamedGoal, BlamedLanding, BlamedMember, CheckFlake, ClaimIntegration,
    ClaimTest, Delivery, EscalateAct, Escalation, FileFinding, FileFindingAnswer, Filer, Finding, FindingAnswer,
    FindingAsk, FindingBlame, FindingClaim, FindingCleared, FindingClearing, FindingDone, FindingHolding, FindingKind,
    FindingProof, FindingProved, FindingRefusal, FindingRepair, FindingReply, FindingRow, FindingSignature,
    FindingState, FindingWrite, Findings, FindingsFilter, FlakeRate, FlakeTrials, HandFinding, HandFindingAnswer,
    Holder, HoldingState, HoldingView, MissedSource, ProofAct, ProofChoice, ProofEvidence, ProvedPerson, ProvedRun,
    ProvedTrials, RepairAct, RepairJudging, Severity, Triage, TriageFinding, TriageFindingAnswer, VerdictFiling,
    findings_subject, owner,
};
pub use follows::{
    FollowAct, FollowCommit, FollowEntry, FollowLag, FollowParity, FollowQuestion, FollowRefusal, FollowRow,
    FollowSkip, FollowState, FollowVerdict,
};
pub use forge_user::{FORGE_PROVIDER, key_user, user_key};
pub use landed_draft_row::{LandedDraft, draft_path};
pub use landing_log::{LOGGED_TITLE_BYTES, SHOWN_RECENT_LANDINGS};
pub use make::{BOT_EMAIL, BOT_LOGIN};
pub use making::{
    MakeFailure, MakeFrom, MakeInto, MakeRefusal, MakeStep, MakingFailed, MakingKey, MakingState, RepositoryMaking,
};
pub use public::{PublicAsk, PublicMade, PublicTask};
pub use status::{
    BRIEF_POINT_BOUND, BRIEF_POINT_BYTES, BRIEF_POINTS, Brief, LookAct, Looked, LookedAnswer, PURPOSE_NAME_BYTES,
    PURPOSE_PIECES, PURPOSES, PersonBrief, PointTone, ProjectFacts, Purpose, RECENT_MAIN, RECENT_SPAN, SITTING,
    StatusRunning, StatusView, status_subject,
};
pub use workflows::{WORKFLOW_BYTES, WORKFLOWS};

pub use boundary::*;
pub use brief::{HOME_SECTION_BYTES, hex, home_access_reason};
pub use commit::commit_text;
pub use domain::{DEFAULT_CHANGE_TITLE, tag, untag};
pub use gates::{GateCandidate, GateLast, GatePattern, Requires, Touched, covers, covers_branch, touched};
pub use judge::{Criterion, Freshness as JudgeFreshness, Reviewer, Verdict as JudgeVerdict};
pub use limits::{
    BOT_LOGIN_SUFFIX, CONNECT_WHY_BYTES, FIRST_NAME_BYTES, Limits, STANDALONE_WAIT_FIGURES, STOPPED_TEXT_BYTES,
    TierLimits, valid,
};
pub use panel::{
    MARKED, PANEL_AHEAD, PANEL_GATES, PANEL_NAME_BYTES, Panel, PanelApproval, PanelCompare, PanelGate, PanelQuestion,
    PanelQuestions, PanelSource, PanelStands, PanelStep, PanelUsed, PanelWait, ReviewFacts, ReviewRead, UnmappedReview,
};
pub use raised::RaisedLines;
pub use reconcile::{MissingLink, Need, RecordKind};
pub use red::{JobLog, RedNews, RedOn, many_remainder, red_news_words};
pub use reds::{RecordRed, Recorder, Red, RedOutcome, RedPass, RedRecorded, RedRefusal, RedReply};
pub use refusal::{RefusalCause, bound_words};
pub use restore::{RestoreFit, RestoreSet};
pub use result::{ChangeResult, ResultText};
pub use settings::ForgeCharters;
pub use temper_engine_domain_forge_landing::CHECK_NAME_BYTES;
pub use temper_engine_domain_forge_landing::{
    Combine as LandingCombine, Hold as LandingHold, Leave as LandingLeave, Phase as LandingPhase,
};
pub use verification::LandingRed;
pub use views::{
    APPROVALS_SUBJECT, ChangeFrom, ChangesAttending, ChangesLanded, ChangesQueue, ChangesQueued, ChangesSignOff,
    ChangesSignOffHistory, ChangesSigned, ChangesView, DependencyView, Document, FollowLagEntry, FollowView,
    FollowsView, GateProof, LandingGate, LandingLine, LandingMember, LandingRound, LandingSearch, LandingSearchTests,
    LandingStep, LandingTrain, LandingView, LandingWait, LandingWaitFor, LandingsView, PrefixJudgement, RefusedTrain,
    RefusedTrainCause, SearchPass, SearchSelection, TrainLanding, WorkLanding, changes_subject, follows_subject,
    landings_subject,
};

/// The prepare job (temper/docs/design/domain/worker/jobs.md).
pub const PREPARE_KIND: u32 = 1;
/// The key job (temper/docs/design/domain/worker/jobs.md).
pub const KEY_KIND: u32 = 2;
/// The merge job (temper/docs/design/domain/worker/jobs.md).
pub const MERGE_KIND: u32 = 3;
/// The close job (temper/docs/design/domain/worker/jobs.md).
pub const CLOSE_KIND: u32 = 4;
/// The finish job (temper/docs/design/domain/copies/offers.md, 4).
pub const FINISH_KIND: u32 = 5;
/// The leased direct landing job (temper/docs/design/domain/worker/jobs.md, kind 10).
pub const LAND_KIND: u32 = 10;

/// The job that prepares a goal landing (temper/docs/design/domain/worker/jobs.md, 2).
pub const HEAD_KIND: u32 = 6;
/// Produce a change that writes method files (temper/docs/design/domain/worker/jobs.md, 2).
pub const WRITE_KIND: u32 = 7;
/// Create-only publication of a batch of ways.
pub const PUBLISH_WAYS_KIND: u32 = 8;
/// The forge-owned procedure that allocates and settles a standalone Save.
pub const PUBLISH_WAYS_CODE: u32 = 8;
/// One proving procedure for a flake's current claim (domain/finding-proofs.md, 11).
pub const FLAKE_TRIALS_CODE: u32 = 9;
/// The read-only trial worker job (domain/worker/jobs.md, 2).
pub const TRIAL_KIND: u32 = 9;
/// The forge's warm procedure (domain/forge/warm-jobs.md, 3).
pub const WARM_CODE: u32 = 10;
/// The read-only job that updates one worker's base (domain/worker/jobs.md, kind 11).
pub const WARM_KIND: u32 = 11;
/// Time added to the hook ceiling for a base update (domain/forge/warm-jobs.md, 3).
pub const WARM_UPDATE_SECONDS: u64 = 3600;
/// Connector configuration (temper/docs/design/protocol/configuration/engine.md, Config).
#[derive(Clone, Debug)]
pub struct Config {
    pub namespace: Box<[u8]>,
    pub writers: Box<[skein_forge_client::Writer]>,
    /// Allowed push service origins, none when push is off.
    pub push: Option<Box<[Box<[u8]>]>>,
}
/// Connector-owned access to one exact effect on an adopted resource.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Access {
    Owned,
    Participant,
    Context,
    Unavailable,
}

/// What a forge write does to its named target.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectForm {
    Creation,
    Transition,
    Set,
}

/// Recovery promise of one forge effect kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Recovery {
    Keyed,
    Conditional,
    Idempotent,
    Unrecoverable,
}

/// An effect kind's declared properties (jig/docs/design/domain/connectors.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EffectKind {
    pub kind: u16,
    pub form: EffectForm,
    pub recovery: Recovery,
    pub waits_for_dependencies: bool,
}

/// Forge writes, in kind order (temper/docs/design/domain/forge/effects.md, 1).
/// Kind 1 is a read, not a write. Each intended write needs its own grant.
pub const EFFECT_KINDS: &[EffectKind] = {
    use EffectForm::{Creation, Set, Transition};
    use Recovery::{Conditional, Idempotent, Unrecoverable};
    &[
        effect_kind(2, Transition, Unrecoverable, false),  // workspace push
        effect_kind(3, Creation, Conditional, false),      // open pull
        effect_kind(4, Transition, Conditional, true),     // merge pull
        effect_kind(5, Creation, Unrecoverable, false),    // post review
        effect_kind(6, Set, Idempotent, false),            // set commit status
        effect_kind(7, Creation, Unrecoverable, false),    // post comment
        effect_kind(8, Creation, Unrecoverable, false),    // create issue
        effect_kind(9, Creation, Unrecoverable, false),    // create branch
        effect_kind(10, Set, Idempotent, false),           // edit pull
        effect_kind(11, Transition, Idempotent, false),    // update pull from base
        effect_kind(12, Set, Idempotent, false),           // close or reopen pull
        effect_kind(13, Set, Idempotent, false),           // edit, close or reopen issue
        effect_kind(14, Set, Idempotent, false),           // set pull reviewers
        effect_kind(15, Set, Idempotent, false),           // delete branch
        effect_kind(16, Creation, Unrecoverable, false),   // dispatch workflow
        effect_kind(17, Transition, Unrecoverable, false), // rerun job
    ]
};

const fn effect_kind(kind: u16, form: EffectForm, recovery: Recovery, waits_for_dependencies: bool) -> EffectKind {
    EffectKind { kind, form, recovery, waits_for_dependencies }
}

fn write_kind(kind: u16) -> Option<EffectKind> {
    for row in EFFECT_KINDS {
        if row.kind == kind {
            return Some(*row);
        }
    }
    None
}

/// Declared form and recovery class, if this is a forge write kind.
#[must_use]
pub fn effect_shape(kind: u16) -> Option<(EffectForm, Recovery)> {
    let row = write_kind(kind)?;
    Some((row.form, row.recovery))
}

/// Whether this forge write kind waits for dependencies.
#[must_use]
pub fn waits_for_dependencies(kind: u16) -> bool {
    match write_kind(kind) {
        Some(row) => row.waits_for_dependencies,
        None => false,
    }
}

/// Connector-owned request and the facts jig may inspect before admitting it.
#[derive(Debug)]
pub struct AgentEffect {
    pub effect: skein_forge_client::Effect,
    pub kind: u16,
    pub state: [u8; 32],
}

/// Classify and bound an agent write in the connector's own vocabulary.
pub fn describe_agent_effect(
    repository: &Repository,
    resource: &What,
    write: skein_forge::api::Write,
    key: Box<[u8]>,
    op_bytes: u32,
) -> Result<AgentEffect, skein_forge::api::Error> {
    let (write, kind, state, valid_resource) = match write {
        skein_forge::api::Write::CreateIssue { title, body, .. } => {
            (skein_forge::api::Write::CreateIssue { key, title, body }, 8, [0; 32], *resource == What::Repository)
        }
        skein_forge::api::Write::Post { number, body, .. } => (
            skein_forge::api::Write::Post { number, key, body },
            7,
            [0; 32],
            *resource == What::Issue(number) || *resource == What::Pull(number),
        ),
        skein_forge::api::Write::Status { commit, context, check, description, link } => (
            skein_forge::api::Write::Status { commit, context, check, description, link },
            6,
            commit,
            *resource == What::Repository,
        ),
        skein_forge::api::Write::OpenPull { .. }
        | skein_forge::api::Write::Review { .. }
        | skein_forge::api::Write::Edit { .. }
        | skein_forge::api::Write::SetReviewers { .. }
        | skein_forge::api::Write::Close { .. }
        | skein_forge::api::Write::Reopen { .. }
        | skein_forge::api::Write::Merge { .. }
        | skein_forge::api::Write::Update { .. }
        | skein_forge::api::Write::CreateBranch { .. }
        | skein_forge::api::Write::Dispatch { .. }
        | skein_forge::api::Write::Rerun { .. }
        | skein_forge::api::Write::DeleteBranch { .. } => return Err(skein_forge::api::Error::Forbidden),
    };
    let access = effect_access(repository, resource, kind);
    let available = match access {
        Access::Owned | Access::Participant => true,
        Access::Context | Access::Unavailable => false,
    };
    if !valid_resource || !available {
        return Err(skein_forge::api::Error::Forbidden);
    }
    let effect = skein_forge_client::Effect { write, condition: skein_forge_client::Condition::None };
    write_kind(kind).expect("permitted agent writes have declared kinds");
    match skein_forge_client::measure::effect(&effect) {
        Some(bytes) if bytes <= u64::from(op_bytes) => {}
        Some(_) | None => return Err(skein_forge::api::Error::Forbidden),
    }
    Ok(AgentEffect { effect, kind, state })
}

/// Describe current access from the forge's adopted role and effect kinds.
#[must_use]
pub fn effect_access(repository: &Repository, what: &What, kind: u16) -> Access {
    let permitted = match kind {
        1 => repository.kinds.read,
        2 => repository.kinds.push,
        3 | 10..=12 => repository.kinds.open,
        4 => repository.kinds.land,
        5 | 14 => repository.kinds.review,
        6 => repository.kinds.status,
        7 => repository.kinds.comment,
        8 | 13 => repository.kinds.issue,
        9 | 15..=17 => repository.kinds.branch,
        _ => false,
    };
    let shared = match what {
        What::Issue(_) | What::Pull(_) => true,
        What::Repository | What::Branch(_) => false,
    };
    match repository.role {
        Role::Context => Access::Context,
        Role::Owned | Role::Adopted | Role::Fork if !permitted => Access::Unavailable,
        Role::Owned | Role::Adopted | Role::Fork if shared => Access::Participant,
        Role::Adopted => Access::Participant,
        Role::Fork if kind == 4 => Access::Participant,
        Role::Owned | Role::Fork => Access::Owned,
    }
}
/// Stable key of one durable connector row.
#[must_use]
pub fn stored_key(row: &Stored) -> Key {
    match row {
        Stored::HistoryProject(row) => Key::HistoryProject { project: row.project },
        Stored::HistoryEvent(row) => Key::HistoryEvent { project: row.project, number: row.number },
        Stored::HistoryChange(row) => {
            Key::HistoryChange { project: row.project, change: row.change, number: row.number }
        }
        Stored::HistoryLanding(row) => {
            Key::HistoryLanding { project: row.project, landing: row.landing, number: row.number }
        }
        Stored::HistoryLast(row) => Key::HistoryLast { project: row.project, number: row.number, change: row.change },
        Stored::Forge(row) => Key::Forge(row.number),
        Stored::PersonLink(row) => Key::PersonLink { forge: row.forge, person: row.person },
        Stored::WaitingFile(row) => Key::WaitingFile { task: row.task, number: row.number },
        Stored::WaitingPiece { task, number, index, piece: _ } => {
            Key::WaitingPiece { task: *task, number: *number, index: *index }
        }
        Stored::HandedFile(row) => Key::HandedFile { task: row.task, number: row.number },
        Stored::HandedPiece { task, number, index, piece: _ } => {
            Key::HandedPiece { task: *task, number: *number, index: *index }
        }
        Stored::ForgeNumber { .. } => Key::ForgeNumber,
        Stored::Red(row) => Key::Red { goal: row.goal, key: row.key.clone() },
        Stored::RedNumber { .. } => Key::RedNumber,
        Stored::RedPass(row) => Key::RedPass { change: row.change, key: row.key.clone() },
        Stored::Playground(_) => Key::Playground,
        Stored::Follow(row) => Key::Follow { project: row.project, follow: row.follow },
        Stored::Tier(row) => Key::Tier { repository: row.repository, tier: row.tier.clone() },
        Stored::Verification(row) => Key::Verification { repository: row.repository, commit: row.commit },
        Stored::LandingLog(row) => Key::LandingLog { repository: row.repository },
        Stored::Milestone(row) => Key::Milestone(row.task),
        Stored::ProjectFacts(row) => Key::ProjectFacts { project: row.project },
        Stored::DotTemperRevision(row) => Key::DotTemperRevision { project: row.project },
        Stored::RepositoryRevision(row) => {
            Key::RepositoryRevision { forge: row.repository.forge, repository: row.repository.repository }
        }
        Stored::KeptDocuments(row) => Key::KeptDocuments { work: row.work },
        Stored::Documents(row) => Key::Documents { work: row.work },
        Stored::PendingDocumentsChange(row) => Key::PendingDocumentsChange { work: row.work, order: row.order },
        Stored::PendingOfferDocuments(row) => Key::PendingOfferDocuments { name: row.name.clone(), order: row.order },
        Stored::PersonBrief(row) => Key::PersonBrief { party: row.party, project: row.project },
        Stored::Device(row) => Key::Device { party: row.party, number: row.number },
        Stored::LandedDraft(row) => Key::LandedDraft { repository: row.repository, path: row.path.clone() },
        Stored::Dial(row) => Key::Dial { party: row.party, project: row.project },
        Stored::Decided(row) => Key::Decided { project: row.project, number: row.number },
        Stored::ChatCard(row) => Key::ChatCard { chat: row.chat, card: row.card },
        Stored::Finding(row) => Key::Finding { project: row.project, number: row.number },
        Stored::Escalation(row) => Key::Escalation { task: row.task },
        Stored::Looked(row) => Key::Looked { party: row.party, project: row.project },
        Stored::Landing(row) => Key::Landing(row.landing.task),
        Stored::Receipt { key, .. } => Key::Receipt(key.clone()),
        Stored::Call { key, .. } => Key::Call(*key),
        Stored::Repository(row) => Key::Repository(row.provider),
        Stored::Hold(row) => Key::Hold(row.name.clone()),
        Stored::LimitHold(row) => Key::LimitHold(row.task),
        Stored::Copy(row) => Key::Copy(row.task),
        Stored::Names { task, .. } => Key::Names(*task),
        Stored::Subscription(row) => Key::Subscription { task: row.task, topic: row.topic.clone() },
        Stored::BranchHead(row) => Key::BranchHead(row.name.clone()),
        Stored::Writes(row) => Key::Writes(row.name.clone()),
        Stored::PullState(row) => Key::PullState(row.name.clone()),
        Stored::Ci(row) => Key::Ci { repository: row.repository, head: row.head },
        Stored::Landed { commit, .. } => Key::Landed(*commit),
        Stored::ProposedEffect(row) => Key::ProposedEffect(row.number),
        Stored::Entry { entry, .. } => Key::Entry(entry.number),
        Stored::Client(row) => Key::Client(match row {
            skein_forge_client::Stored::Live(row) => skein_forge_client::Key::Live(row.watch.resource.clone()),
            skein_forge_client::Stored::Repository(row) => skein_forge_client::Key::Repository(row.repository),
            skein_forge_client::Stored::Writer(_) => {
                unreachable!("the connector keeps the client's writer as Stored::Writer")
            }
        }),
        Stored::Closer(row) => Key::Closer(row.task),
        Stored::Change(row) => Key::Change(row.task),
        Stored::ChangeCold(row) => Key::ChangeCold(row.task),
        Stored::ChangeHot(row) => Key::ChangeHot(row.task),
        Stored::Issue(row) => Key::Issue(row.goal),
        Stored::Release(row) => Key::Release(row.task),
        Stored::Application { token, .. } => Key::Application(*token),
        Stored::Writer(row) => Key::Writer(row.forge),
        Stored::RefusedSetting(key) => Key::Setting(*key),
        Stored::Setting(row) => Key::Setting(row.key),
        Stored::Binding { address, .. } => Key::Binding(address.clone()),
        Stored::Making(row) => Key::Making(row.key.clone()),
        Stored::Dismissed { party, what } => Key::Dismissed { party: *party, what: *what },
        Stored::Flight { task, entry } => Key::Flight { task: *task, entry: *entry },
    }
}
fn llm_bytes(value: Option<&jig_domain_core_vocabulary::tasks::LlmChoice>) -> Option<u64> {
    let Some(choice) = value else { return Some(0) };
    let mut count = skein_lib::len_u64(choice.subagents.as_deref().unwrap_or_default().len());
    if let Some(later) = &choice.later {
        count = count.checked_add(skein_lib::len_u64(later.subagents.as_deref().unwrap_or_default().len()))?;
    }
    count.checked_mul(u64::try_from(size_of::<jig_domain_core_vocabulary::tasks::ModelEffort>()).ok()?)
}

fn child_recipe_bytes(children: &[ChildRecipe]) -> Option<u64> {
    let mut total = u64::try_from(size_of_val(children)).ok()?;
    for child in children {
        total = total.checked_add(skein_lib::len_u64(child.name.len()))?;
        if let Some(word) = &child.doing {
            total = total.checked_add(skein_lib::len_u64(word.len()))?;
        }
    }
    Some(total)
}

/// Checked payload bytes of one connector record for its parent's store page.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one exhaustive connector record payload sum")]
pub fn stored_bytes(record: &Stored) -> Option<u64> {
    use alloc::boxed::Box;
    use core::mem::size_of;
    use temper_engine_domain_forge_change as change;
    fn bytes(value: &[u8]) -> u64 {
        skein_lib::len_u64(value.len())
    }
    fn remark_bytes(remarks: &[GateRemark]) -> Option<u64> {
        let mut total = 0_u64;
        for remark in remarks {
            total = total.checked_add(bytes(&remark.words))?;
        }
        Some(total)
    }
    fn questions(value: &change::Questions) -> Option<u64> {
        let mut held =
            skein_lib::len_u64(value.open.len()).checked_mul(u64::try_from(size_of::<change::Open>()).ok()?)?;
        for open in &value.open {
            held = held.checked_add(bytes(&open.line))?.checked_add(bytes(&open.words))?;
            if let change::Stands::Held { answer, .. } = &open.stands {
                held = held.checked_add(bytes(answer))?;
            }
        }
        held = held.checked_add(
            skein_lib::len_u64(value.waiting.len()).checked_mul(u64::try_from(size_of::<change::Waiting>()).ok()?)?,
        )?;
        for word in &value.waiting {
            held = held.checked_add(bytes(&word.words))?;
        }
        Some(held)
    }
    fn early(value: &change::Early) -> Option<u64> {
        match value {
            change::Early::None => Some(0),
            change::Early::Started(heads) | change::Early::Spent(heads) => {
                skein_lib::len_u64(heads.len()).checked_mul(u64::try_from(size_of::<change::StartedFrom>()).ok()?)
            }
        }
    }
    fn name(value: &Name) -> Option<u64> {
        match &value.what {
            What::Branch(parts) => {
                let mut held =
                    skein_lib::len_u64(parts.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?;
                for part in parts {
                    held = held.checked_add(bytes(part))?;
                }
                Some(held)
            }
            What::Repository | What::Pull(_) | What::Issue(_) => Some(0),
        }
    }
    fn topic(value: &Topic) -> u64 {
        match value {
            Topic::Landings { branch, .. } => bytes(branch),
            Topic::Ci { .. }
            | Topic::Pull { .. }
            | Topic::Participation { .. }
            | Topic::Findings { .. }
            | Topic::Copy { .. }
            | Topic::Documents { .. } => 0,
        }
    }
    match record {
        Stored::HistoryProject(row) => {
            skein_lib::len_u64(row.marks.len()).checked_mul(u64::try_from(size_of::<history::Mark>()).ok()?)
        }
        Stored::HistoryEvent(row) => history::event_bytes(row),
        Stored::Making(row) => {
            let mut held = bytes(&row.key.org).checked_add(bytes(&row.key.name))?;
            match &row.from {
                MakeFrom::Empty => {}
                MakeFrom::Copy { address } => {
                    held = held.checked_add(bytes(address))?;
                }
            }
            if let Some(into) = &row.into {
                held = held.checked_add(bytes(&into.host))?;
            }
            match &row.state {
                MakingState::Waiting | MakingState::Making => {}
                MakingState::Made { branch, .. } | MakingState::Adopting { branch, .. } => {
                    held = held.checked_add(bytes(branch))?;
                }
                MakingState::Failed(failed) => {
                    held = held.checked_add(bytes(&failed.words))?;
                }
            }
            Some(held)
        }
        Stored::Forge(row) => {
            let mut held = bytes(&row.place.api.host)
                .checked_add(bytes(&row.place.git))?
                .checked_add(bytes(&row.bot.login))?
                .checked_add(bytes(&row.bot.name))?
                .checked_add(bytes(&row.bot.email))?;
            if let Some(client) = &row.link_client {
                held = held.checked_add(bytes(client))?;
            }
            if let Some(program) = &row.git_program {
                held = held.checked_add(bytes(program))?;
            }
            if let Some(tls) = &row.place.api.tls {
                held = held.checked_add(bytes(tls))?;
            }
            if let Some(web) = &row.place.web {
                held = held.checked_add(bytes(web))?;
            }
            match &row.first {
                Some(FirstIntent::Empty(first)) => {
                    held = held
                        .checked_add(bytes(&first.org))?
                        .checked_add(bytes(&first.repository))?
                        .checked_add(bytes(&first.label))?;
                }
                Some(FirstIntent::Copies { addresses }) => {
                    held = held.checked_add(
                        skein_lib::len_u64(addresses.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                    )?;
                    for address in addresses {
                        held = held.checked_add(bytes(address))?;
                    }
                }
                Some(FirstIntent::Nothing) | None => {}
            }
            Some(held)
        }
        Stored::Setting(row) => match &row.edit {
            settings::Edit::Set(settings::SizedValue { value: settings::Value::Limits(values), .. }) => {
                let mut held = skein_lib::len_u64(values.len())
                    .checked_mul(u64::try_from(size_of::<jig_domain_core_vocabulary::settings::Override>()).ok()?)?;
                for value in values {
                    held = held.checked_add(bytes(&value.name))?.checked_add(bytes(&value.reason))?;
                }
                Some(held)
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::Rule(rule), .. }) => {
                let mut held = skein_lib::len_u64(rule.pattern.segments.len())
                    .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?;
                for segment in &rule.pattern.segments {
                    held = held.checked_add(bytes(segment))?;
                }
                let last = match &rule.pattern.last {
                    GateLast::Exact(last) | GateLast::Open(last) => last,
                };
                held.checked_add(bytes(last))?
                    .checked_add(
                        skein_lib::len_u64(rule.gates.len())
                            .checked_mul(u64::try_from(size_of::<settings::RuleGate>()).ok()?)?,
                    )?
                    .checked_add(
                        skein_lib::len_u64(rule.approvals.len())
                            .checked_mul(u64::try_from(size_of::<settings::RuleApproval>()).ok()?)?,
                    )?
                    .checked_add(bytes(&rule.sets))
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::Classes(classes), .. }) => {
                let mut held = skein_lib::len_u64(classes.items.len())
                    .checked_mul(u64::try_from(size_of::<temper_protocol_reaches::Item>()).ok()?)?
                    .checked_add(
                        skein_lib::len_u64(classes.sets.len())
                            .checked_mul(u64::try_from(size_of::<temper_protocol_reaches::PathSet>()).ok()?)?,
                    )?;
                for item in &classes.items {
                    held = held.checked_add(bytes(&item.words))?;
                }
                for set in &classes.sets {
                    held = held.checked_add(bytes(&set.name))?.checked_add(
                        skein_lib::len_u64(set.patterns.len())
                            .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                    )?;
                    for pattern in &set.patterns {
                        held = held.checked_add(bytes(pattern))?;
                    }
                }
                Some(held)
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::AgentFigures(value), .. }) => {
                let mut held = u64::from(value.profile.len())
                    .checked_mul(u64::try_from(size_of::<settings::AgentFigure>()).ok()?)?
                    .checked_add(
                        u64::from(value.endpoints.len())
                            .checked_mul(u64::try_from(size_of::<settings::AgentEndpointLimits>()).ok()?)?,
                    )?;
                for figure in &value.profile {
                    held = held.checked_add(bytes(&figure.name))?;
                }
                for endpoint in &value.endpoints {
                    held = held.checked_add(bytes(&endpoint.endpoint))?;
                }
                Some(held)
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::ProjectAreas(value), .. }) => {
                let mut held = skein_lib::len_u64(value.areas.len())
                    .checked_mul(u64::try_from(size_of::<settings::Area>()).ok()?)?;
                for area in &value.areas {
                    held = held
                        .checked_add(bytes(&area.name))?
                        .checked_add(bytes(&area.words))?
                        .checked_add(skein_lib::len_u64(area.owner.owned_bytes()))?;
                }
                Some(held)
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::Follow(follow), .. }) => {
                let mut held = bytes(&follow.source.branch)
                    .checked_add(bytes(&follow.target.branch))?
                    .checked_add(bytes(&follow.check.workflow))?
                    .checked_add(bytes(&follow.check.artifact))?
                    .checked_add(
                        skein_lib::len_u64(follow.source.paths.len())
                            .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                    )?;
                for path in &follow.source.paths {
                    held = held.checked_add(bytes(path))?;
                }
                if let Some(way) = &follow.way {
                    held = held.checked_add(bytes(way))?;
                }
                Some(held)
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::CharterWords(line), .. }) => {
                Some(bytes(line))
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::RunConfinement(projects), .. }) => {
                skein_lib::len_u64(projects.capacity()).checked_mul(4)
            }
            settings::Edit::Set(settings::SizedValue { value: settings::Value::ProjectTriager(value), .. }) => {
                Some(skein_lib::len_u64(value.owner.owned_bytes()))
            }
            settings::Edit::Set(settings::SizedValue {
                value:
                    settings::Value::Dependency(_)
                    | settings::Value::Charter(_)
                    | settings::Value::Questions
                    | settings::Value::Ways
                    | settings::Value::ProjectWords
                    | settings::Value::StatusAgent(_)
                    | settings::Value::Welcome(_)
                    | settings::Value::Landing
                    | settings::Value::Gates
                    | settings::Value::Goal(_),
                ..
            })
            | settings::Edit::Remove
            | settings::Edit::Reset => Some(0),
        },
        Stored::Follow(row) => follows::row_bytes(row),
        Stored::Tier(row) => tiers::row_bytes(row),
        Stored::Verification(row) => verification::row_bytes(row),
        Stored::LandingLog(row) => landing_log::row_bytes(row),
        Stored::Milestone(row) => Some(skein_lib::len_u64(row.name.len())),
        Stored::LimitHold(row) => {
            let bytes = skein_lib::len_u64(row.member.len());
            match &row.set {
                LimitSet::DesignWriters(resource) => bytes.checked_add(name(resource)?),
                LimitSet::Operation
                | LimitSet::Entries
                | LimitSet::Holds
                | LimitSet::Tasks
                | LimitSet::Changes
                | LimitSet::Steps
                | LimitSet::Subscriptions
                | LimitSet::Watches
                | LimitSet::Heads
                | LimitSet::Repositories => Some(bytes),
            }
        }
        Stored::RedPass(row) => Some(skein_lib::len_u64(row.key.len())),
        Stored::Red(row) => skein_lib::len_u64(row.key.len())
            .checked_add(skein_lib::len_u64(row.head.len()))?
            .checked_add(skein_lib::len_u64(row.why.len())),
        Stored::Escalation(row) => {
            let numbers = skein_lib::len_u64(row.findings.len()).checked_mul(4)?;
            match &row.repair {
                Some(words) => numbers.checked_add(skein_lib::len_u64(words.len())),
                None => Some(numbers),
            }
        }
        Stored::Finding(row) => {
            let mut bytes = skein_lib::len_u64(row.title.len()).checked_add(skein_lib::len_u64(row.body.len()))?;
            if let Some(signature) = &row.signature {
                bytes = bytes.checked_add(findings::signature_bytes(signature)?)?;
            }
            if let Some(blame) = &row.blame {
                bytes = bytes.checked_add(findings::blame_bytes(blame)?)?;
            }
            if let Some(repair) = &row.repair {
                bytes = bytes.checked_add(findings::repair_bytes(repair)?)?;
            }
            if let Some(FindingHolding { state: HoldingState::Deferred { words, .. }, .. }) = &row.holding {
                bytes = bytes.checked_add(skein_lib::len_u64(words.len()))?;
            }
            for field in [&row.area, &row.why, &row.reason].into_iter().flatten() {
                bytes = bytes.checked_add(skein_lib::len_u64(field.len()))?;
            }
            bytes.checked_add(row.proof_bytes()?)
        }
        Stored::Decided(row) => {
            let mut bytes = skein_lib::len_u64(row.question.len()).checked_add(skein_lib::len_u64(row.why.len()))?;
            for option in &row.options {
                bytes = bytes.checked_add(skein_lib::len_u64(option.len()))?;
            }
            if let Some(answered) = &row.answered
                && let Some(head) = &answered.head
            {
                bytes = bytes.checked_add(skein_lib::len_u64(head.len()))?;
            }
            Some(bytes)
        }
        Stored::PersonBrief(row) => Some(match &row.brief {
            Some(brief) => skein_lib::len_u64(brief.heap_bytes()),
            None => 0,
        }),
        Stored::ProjectFacts(row) => Some(skein_lib::len_u64(size_of_val(row.recent_main.as_ref()))),
        Stored::Landing(row) => landing::row_bytes(row),
        Stored::Receipt { key, receipt } => landing::receipt_bytes(key, receipt),
        Stored::Call { answer, .. } => match answer {
            CallPayload::Follow { refusal, .. } => Some(match refusal {
                Some(words) => skein_lib::len_u64(words.len()),
                None => 0,
            }),
            CallPayload::Red(reply) => {
                u64::try_from(size_of_val(reply.as_ref())).ok()?.checked_add(reds::reply_bytes(reply)?)
            }
            CallPayload::Finding(reply) => {
                u64::try_from(size_of_val(reply.as_ref())).ok()?.checked_add(findings::reply_bytes(reply)?)
            }
            CallPayload::Decided { took, feedback, .. } => decided_answer_bytes(took.as_deref(), feedback.as_ref()),
            CallPayload::Effect { .. } | CallPayload::Refused(_) => Some(0),
            CallPayload::Read(answer) => match answer.as_ref() {
                Ok(answer) => skein_forge::measure::answer(answer),
                Err(_) => Some(0),
            },
        },
        Stored::Repository(row) => {
            let mut held = skein_lib::len_u64(row.contexts.len())
                .checked_mul(u64::try_from(size_of::<u32>()).ok()?)?
                .checked_add(bytes(&row.host))?
                .checked_add(bytes(&row.owner))?
                .checked_add(bytes(&row.name))?
                .checked_add(bytes(&row.prefix))?
                .checked_add(bytes(&row.landing))?
                .checked_add(bytes(&row.settings.default_branch))?;
            held = held.checked_add(
                skein_lib::len_u64(row.workflows.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
            )?;
            for workflow in &row.workflows {
                held = held.checked_add(bytes(workflow))?;
            }
            match &row.protection {
                Protection::Rule(rule) => {
                    held = held.checked_add(bytes(&rule.branch))?.checked_add(
                        skein_lib::len_u64(rule.contexts.len())
                            .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                    )?;
                    for context in &rule.contexts {
                        held = held.checked_add(bytes(context))?;
                    }
                }
                Protection::Unknown | Protection::Absent => {}
            }
            Some(held)
        }
        Stored::Application { outcome, .. } => match outcome {
            ApplicationOutcome::WaysPushed(row) => Some(bytes(&row.branch)),
            ApplicationOutcome::WaysWriteFailed(row) => Some(bytes(&row.words)),
            ApplicationOutcome::WaysWriting(row) => {
                let branch = match &row.target {
                    Some(target) => bytes(&target.branch),
                    None => 0,
                };
                match &row.problem {
                    Some(words) => branch.checked_add(bytes(words)),
                    None => Some(branch),
                }
            }
            ApplicationOutcome::Follow(words) => Some(match words {
                Some(words) => bytes(words),
                None => 0,
            }),
            ApplicationOutcome::OpenRefused(reason) => match reason {
                OpenRefusal::NoRepository | OpenRefusal::NotARepository | OpenRefusal::NamePast { .. } => Some(0),
                OpenRefusal::CopyRef { branch } => Some(bytes(branch)),
                OpenRefusal::UnderPrefix { owner, name, prefix } => {
                    bytes(owner).checked_add(bytes(name))?.checked_add(bytes(prefix))
                }
                OpenRefusal::Several(names) => {
                    let mut held = skein_lib::len_u64(names.len())
                        .checked_mul(u64::try_from(size_of::<DraftRepository>()).ok()?)?;
                    for name in names {
                        held = held.checked_add(bytes(&name.owner))?.checked_add(bytes(&name.name))?;
                    }
                    Some(held)
                }
            },
            ApplicationOutcome::File(answer) => Some(match answer {
                FileAnswer::Sent { .. } => 0,
                FileAnswer::Refused(words) => bytes(words),
            }),
            ApplicationOutcome::Work(work) => match work {
                WorkOutcome::Started { way, source, ignored, .. } => {
                    let mut held = bytes(way).checked_add(bytes(source))?.checked_add(
                        skein_lib::len_u64(ignored.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                    )?;
                    for words in ignored {
                        held = held.checked_add(bytes(words))?;
                    }
                    Some(held)
                }
                WorkOutcome::Refused { words } => Some(bytes(words)),
                WorkOutcome::Unread | WorkOutcome::Moved { .. } => Some(0),
            },
            ApplicationOutcome::Opened { .. }
            | ApplicationOutcome::OfferLanding { .. }
            | ApplicationOutcome::OfferStarted { .. }
            | ApplicationOutcome::LandRefused { .. }
            | ApplicationOutcome::CoreRefused(_)
            | ApplicationOutcome::ForgeRefused(_)
            | ApplicationOutcome::MakeKept
            | ApplicationOutcome::MakeRefused(_) => Some(0),
            ApplicationOutcome::Adopted(row) => {
                let mut held = bytes(&row.owner).checked_add(bytes(&row.name))?;
                match &row.protection {
                    Protection::Unknown | Protection::Absent => {}
                    Protection::Rule(rule) => {
                        held = held.checked_add(bytes(&rule.branch))?.checked_add(
                            skein_lib::len_u64(rule.contexts.len())
                                .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                        )?;
                        for context in &rule.contexts {
                            held = held.checked_add(bytes(context))?;
                        }
                    }
                }
                Some(held)
            }
        },
        Stored::Hold(row) => {
            let mut bytes = name(&row.name)?;
            if let Some(drift) = &row.drift {
                match &drift.change {
                    DriftChange::Retargeted { before, after, .. } => {
                        bytes = bytes
                            .checked_add(skein_lib::len_u64(before.len()))?
                            .checked_add(skein_lib::len_u64(after.len()))?;
                    }
                    DriftChange::Branch { .. } | DriftChange::PullClosed { .. } => {}
                }
            }
            Some(bytes)
        }
        Stored::Names { resources, .. } => {
            let mut held = skein_lib::len_u64(resources.len()).checked_mul(u64::try_from(size_of::<Name>()).ok()?)?;
            for resource in resources {
                held = held.checked_add(name(resource)?)?;
            }
            Some(held)
        }
        Stored::Subscription(row) => {
            let tasks = match &row.goal_tasks {
                Some(tasks) => skein_lib::len_u64(tasks.len()).checked_mul(8)?,
                None => 0,
            };
            let mut held = topic(&row.topic).checked_add(tasks)?.checked_add(
                skein_lib::len_u64(row.paths.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
            )?;
            for path in &row.paths {
                held = held.checked_add(bytes(path))?;
            }
            Some(held)
        }
        Stored::Device(row) => bytes(&row.endpoint).checked_add(bytes(&row.label)),
        Stored::Binding { address, subject } => bytes(address).checked_add(bytes(subject)),
        Stored::BranchHead(row) => name(&row.name),
        Stored::Writes(row) => {
            use writes::Operation as Op;
            let mut held = name(&row.name)?.checked_add(
                skein_lib::len_u64(row.entries.len()).checked_mul(u64::try_from(size_of::<Written>()).ok()?)?,
            )?;
            for entry in &row.entries {
                held = match &entry.operation {
                    Op::Open { base, .. } => held.checked_add(bytes(base))?,
                    Op::Retarget { from, to, .. } => held.checked_add(bytes(from))?.checked_add(bytes(to))?,
                    Op::Push { .. }
                    | Op::Create { .. }
                    | Op::Delete { .. }
                    | Op::Update { .. }
                    | Op::MergedInto { .. }
                    | Op::Merge { .. }
                    | Op::Close { .. }
                    | Op::Reopen { .. }
                    | Op::Writer { .. }
                    | Op::Compare { .. } => held,
                };
            }
            Some(held)
        }
        Stored::PendingOfferDocuments(row) => name(&row.name),
        Stored::PendingDocumentsChange(row) => {
            let change = &row.change;
            let mut held = bytes(&change.patch).checked_add(
                skein_lib::len_u64(change.files.len()).checked_mul(u64::try_from(size_of::<EditedDocument>()).ok()?)?,
            )?;
            for file in &change.files {
                held = held.checked_add(bytes(&file.name))?;
            }
            Some(held)
        }
        Stored::Documents(row) => bytes(&row.reference).checked_add(match &row.saved {
            Some(CopySave { outcome: CopyLanding::Explained(failure), .. }) => bytes(&failure.diagnostic.output),
            Some(_) | None => 0,
        }),
        Stored::KeptDocuments(row) => match &row.state {
            KeptState::Reading => Some(0),
            KeptState::Kept { files, .. } => {
                let mut held =
                    skein_lib::len_u64(files.len()).checked_mul(u64::try_from(size_of::<DocumentFile>()).ok()?)?;
                for file in files {
                    held = held.checked_add(bytes(&file.name))?.checked_add(bytes(&file.bytes))?;
                }
                Some(held)
            }
        },
        Stored::DotTemperRevision(row) => temper_revision_bytes(&row.files, row.refused.as_ref()),
        Stored::RepositoryRevision(row) => temper_revision_bytes(&row.files, row.refused.as_ref()),
        Stored::PullState(row) => name(&row.name),
        Stored::HandedFile(row) => Some(bytes(&row.name)),
        Stored::HandedPiece { piece, .. } => Some(bytes(&piece.bytes)),
        Stored::LandedDraft(row) => bytes(&row.path).checked_add(bytes(&row.branch))?.checked_add(bytes(&row.title)),
        Stored::ChatCard(_)
        | Stored::Copy(_)
        | Stored::HistoryChange(_)
        | Stored::HistoryLanding(_)
        | Stored::HistoryLast(_)
        | Stored::RedNumber { .. }
        | Stored::RefusedSetting(_)
        | Stored::Dial(_)
        | Stored::Looked(_)
        | Stored::Dismissed { .. }
        | Stored::PersonLink(_)
        | Stored::WaitingFile(_)
        | Stored::WaitingPiece { .. }
        | Stored::ForgeNumber { .. }
        | Stored::Playground(_)
        | Stored::Ci(_)
        | Stored::Landed { .. }
        | Stored::Writer(_)
        | Stored::Flight { .. } => Some(0),
        Stored::ProposedEffect(row) => {
            let resource = match &row.resource {
                What::Branch(branch) => {
                    let mut total = 0_u64;
                    for segment in branch {
                        total = total.checked_add(bytes(segment))?;
                    }
                    total
                }
                What::Repository | What::Pull(_) | What::Issue(_) => 0,
            };
            skein_forge_client::measure::effect(&row.entry.effect)?.checked_add(resource)
        }
        Stored::Entry { entry, .. } => skein_forge_client::measure::effect(&entry.effect),
        Stored::Client(row) => skein_forge_client::measure::stored(row),
        Stored::Closer(row) => {
            let closed = match &row.closer.closed {
                Some(tasks) => skein_lib::len_u64(tasks.len()),
                None => 0,
            };
            let caught_up = match &row.closer.caught_up {
                Some(tasks) => skein_lib::len_u64(tasks.len()),
                None => 0,
            };
            let mut total = closed
                .checked_add(caught_up)?
                .checked_add(skein_lib::len_u64(row.close_changes.len()))?
                .checked_add(skein_lib::len_u64(row.catch_up_changes.len()))?
                .checked_add(skein_lib::len_u64(row.superseded.len()))?
                .checked_add(skein_lib::len_u64(row.landing_changes.len()))?
                .checked_mul(8)?
                .checked_add(skein_lib::len_u64(row.closer.selections.len()).checked_mul(
                    u64::try_from(size_of::<temper_engine_domain_forge_closer::PullSelection>()).ok()?,
                )?)?;
            for selection in &row.closer.selections {
                let held = match &selection.progress {
                    temper_engine_domain_forge_closer::SelectionProgress::Jobs { attempts, .. } => {
                        skein_lib::len_u64(attempts.len())
                            .checked_mul(u64::try_from(size_of::<skein_forge::api::JobAttempt>()).ok()?)?
                    }
                    temper_engine_domain_forge_closer::SelectionProgress::Done { line: Some(line) } => bytes(line),
                    temper_engine_domain_forge_closer::SelectionProgress::Done { line: None }
                    | temper_engine_domain_forge_closer::SelectionProgress::Pull
                    | temper_engine_domain_forge_closer::SelectionProgress::Checks => 0,
                };
                total = total.checked_add(held)?;
            }
            let goal_left = match &row.closer.goal_left {
                Some(line) => bytes(line),
                None => 0,
            };
            let goal_asked = match &row.closer.goal_asked {
                Some(block) => bytes(block),
                None => 0,
            };
            let acceptance = skein_lib::len_u64(row.closer.acceptance.set.len())
                .checked_add(skein_lib::len_u64(row.closer.acceptance.left.len()))?
                .checked_mul(4)?;
            total
                .checked_add(row.relay.held_bytes()?)?
                .checked_add(goal_left)?
                .checked_add(goal_asked)?
                .checked_add(acceptance)
        }
        Stored::Change(row) => skein_lib::len_u64(row.signed.len())
            .checked_add(match &row.source {
                Some(source) => bytes(source),
                None => 0,
            })?
            .checked_add(match &row.opened_source {
                Some(source) => bytes(&source.branch),
                None => 0,
            })?
            .checked_mul(u64::try_from(size_of::<SignOff>()).ok()?)?
            .checked_add(skein_lib::len_u64(row.repair_tasks.len()).checked_mul(8)?)?
            .checked_add(u64::try_from(size_of::<ChangeRow>()).ok()?)?
            .checked_add(match &row.owner_words {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(change_way::owned_bytes(row.way_policy.as_deref())?)?
            .checked_add(skein_lib::len_u64(row.resolution_tasks.len()).checked_mul(8)?)?
            .checked_add(child_recipe_bytes(&row.child_recipes)?)?
            .checked_add(match &row.ending {
                Some(Ending::Failed { line }) => bytes(line),
                Some(Ending::Landed | Ending::NoChange | Ending::Cancelled) | None => 0,
            })?
            .checked_add(history::job_bytes(row.job.as_ref())?)?
            .checked_add(bytes(&row.branch))?
            .checked_add(bytes(&row.base))?
            .checked_add(bytes(&row.title))?
            .checked_add(match &row.goal_title {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(match &row.draft {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(bytes(&row.body))?
            .checked_add(change_claim_bytes(&row.claims)?)?
            .checked_add(u64::try_from(size_of_val(row.reverts.as_ref())).ok()?)?
            .checked_add(bytes(&row.report))?
            .checked_add(bytes(&row.raised.lines))?
            .checked_add(skein_lib::len_u64(views::changes::work_title_bytes(row.work.as_ref())))?
            .checked_add(match &row.follows {
                Some(follows) => skein_lib::len_u64(follows.commits.len()).checked_mul(32)?,
                None => 0,
            })?
            .checked_add(match &row.follow_check {
                Some(check) => follow_check::stored_bytes(check)?,
                None => 0,
            })?
            .checked_add(
                skein_lib::len_u64(row.change.gates.len())
                    .checked_mul(u64::try_from(size_of::<change::Gate>()).ok()?)?,
            )?
            .checked_add(skein_lib::len_u64(row.change.clean.len()).checked_mul(32)?)?
            .checked_add(u64::try_from(size_of_val(row.change.capped_reviews.as_ref())).ok()?)?
            .checked_add(
                skein_lib::len_u64(row.change.gate_failures.len())
                    .checked_mul(u64::try_from(size_of::<change::GateFailure>()).ok()?)?,
            )?
            .checked_add(
                skein_lib::len_u64(row.verdicts.len())
                    .checked_mul(u64::try_from(size_of::<change::GateReport>()).ok()?)?,
            )?
            .checked_add(
                skein_lib::len_u64(row.gate_remarks.len()).checked_mul(u64::try_from(size_of::<GateRemark>()).ok()?)?,
            )?
            .checked_add(remark_bytes(&row.gate_remarks)?)?
            .checked_add(bytes(&row.result.checks.bytes))?
            .checked_add(bytes(&row.result.failed.bytes))?
            .checked_add(bytes(&row.result.repairs.bytes))?
            .checked_add(match &row.delegate_words {
                Some(words) => bytes(&words.bytes),
                None => 0,
            })?
            .checked_add(bytes(&row.result.reviews.bytes))?
            .checked_add(match &row.effect_account {
                Some(account) => bytes(&account.words),
                None => 0,
            })?
            .checked_add(match &row.producer_failure {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(runner_ci_bytes(row.runner_ci.as_ref())?)?
            .checked_add(close_failure_bytes(row.close_failures.as_ref())?)?
            .checked_add(change_repair_bytes(row.delegate.as_ref(), row.previous.as_ref(), &row.asks)?)?
            .checked_add(change_state_bytes(&row.change.state, 0)?),
        Stored::ChangeHot(row) => skein_lib::len_u64(row.signed.len())
            .checked_mul(u64::try_from(size_of::<SignOff>()).ok()?)?
            .checked_add(skein_lib::len_u64(row.repair_tasks.len()).checked_mul(8)?)?
            .checked_add(u64::try_from(size_of::<ChangeHot>()).ok()?)?
            .checked_add(bytes(&row.raised.lines))?
            .checked_add(match &row.owner_words {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(match &row.copy_update {
                Some(_) => u64::try_from(size_of::<CopyUpdate>()).ok()?,
                None => 0,
            })?
            .checked_add(match &row.copy_landing_repair {
                Some(repair) => u64::try_from(size_of::<CopyLandingRepair>())
                    .ok()?
                    .checked_add(bytes(&repair.words))?
                    .checked_add(asked_settlement_bytes(&repair.handed.ask)?)?
                    .checked_add(match &repair.regate {
                        Some(regate) => match &regate.receipt.check {
                            Check::Gate(name) | Check::Tier(name) => bytes(name),
                        },
                        None => 0,
                    })?,
                None => 0,
            })?
            .checked_add(skein_lib::len_u64(row.resolution_tasks.len()).checked_mul(8)?)?
            .checked_add(child_recipe_bytes(&row.child_recipes)?)?
            .checked_add(match &row.ending {
                Some(Ending::Failed { line }) => bytes(line),
                Some(Ending::Landed | Ending::NoChange | Ending::Cancelled) | None => 0,
            })?
            .checked_add(history::job_bytes(row.job.as_ref())?)?
            .checked_add(questions(&row.questions)?)?
            .checked_add(early(&row.change.early)?)?
            .checked_add(match &row.merge_result {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(match &row.follow_check {
                Some(check) => follow_check::stored_bytes(check)?,
                None => 0,
            })?
            .checked_add(
                skein_lib::len_u64(row.change.gates.len())
                    .checked_mul(u64::try_from(size_of::<change::Gate>()).ok()?)?,
            )?
            .checked_add(skein_lib::len_u64(row.change.clean.len()).checked_mul(32)?)?
            .checked_add(u64::try_from(size_of_val(row.change.capped_reviews.as_ref())).ok()?)?
            .checked_add(
                skein_lib::len_u64(row.change.gate_failures.len())
                    .checked_mul(u64::try_from(size_of::<change::GateFailure>()).ok()?)?,
            )?
            .checked_add(
                skein_lib::len_u64(row.verdicts.len())
                    .checked_mul(u64::try_from(size_of::<change::GateReport>()).ok()?)?,
            )?
            .checked_add(
                skein_lib::len_u64(row.gate_remarks.len()).checked_mul(u64::try_from(size_of::<GateRemark>()).ok()?)?,
            )?
            .checked_add(remark_bytes(&row.gate_remarks)?)?
            .checked_add(bytes(&row.result.checks.bytes))?
            .checked_add(bytes(&row.result.failed.bytes))?
            .checked_add(bytes(&row.result.repairs.bytes))?
            .checked_add(match &row.delegate_words {
                Some(words) => bytes(&words.bytes),
                None => 0,
            })?
            .checked_add(bytes(&row.result.reviews.bytes))?
            .checked_add(match &row.effect_account {
                Some(account) => bytes(&account.words),
                None => 0,
            })?
            .checked_add(match &row.producer_failure {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(runner_ci_bytes(row.runner_ci.as_ref())?)?
            .checked_add(close_failure_bytes(row.close_failures.as_ref())?)?
            .checked_add(change_repair_bytes(row.delegate.as_ref(), row.previous.as_ref(), &row.asks)?)?
            .checked_add(change_state_bytes(&row.change.state, 0)?),
        Stored::ChangeCold(row) => u64::try_from(size_of::<ChangeCold>())
            .ok()?
            .checked_add(change_way::owned_bytes(row.way_policy.as_deref())?)?
            .checked_add(match &row.source {
                Some(source) => bytes(source),
                None => 0,
            })?
            .checked_add(match &row.opened_source {
                Some(source) => bytes(&source.branch),
                None => 0,
            })?
            .checked_add(bytes(&row.branch))?
            .checked_add(bytes(&row.base))?
            .checked_add(bytes(&row.title))?
            .checked_add(match &row.goal_title {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(match &row.draft {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(bytes(&row.body))?
            .checked_add(change_claim_bytes(&row.claims)?)?
            .checked_add(u64::try_from(size_of_val(row.reverts.as_ref())).ok()?)?
            .checked_add(bytes(&row.report))?
            .checked_add(skein_lib::len_u64(views::changes::work_title_bytes(row.work.as_ref())))?
            .checked_add(llm_bytes(row.producing_llm.as_ref())?)?
            .checked_add(llm_bytes(row.review_llm.as_ref())?)?
            .checked_add(match &row.close {
                Some(words) => bytes(words),
                None => 0,
            })?
            .checked_add(match &row.follows {
                Some(follows) => skein_lib::len_u64(follows.commits.len()).checked_mul(32)?,
                None => 0,
            }),
        Stored::Issue(row) => {
            let before = match &row.before {
                Some(before) => before.milestones.len(),
                None => 0,
            };
            let mut held = u64::try_from(row.state.milestones.len().checked_add(before)?)
                .ok()?
                .checked_mul(u64::try_from(size_of::<temper_engine_domain_forge_issues::MilestoneKey>()).ok()?)?;
            if let Some(view) = &row.desired {
                held =
                    held.checked_add(bytes(view.title.as_bytes()))?
                        .checked_add(bytes(view.goal_text.as_bytes()))?
                        .checked_add(skein_lib::len_u64(view.plan.len()).checked_mul(
                            u64::try_from(size_of::<temper_engine_domain_forge_issues::PlanItem>()).ok()?,
                        )?)?
                        .checked_add(skein_lib::len_u64(view.milestones.len()).checked_mul(
                            u64::try_from(size_of::<temper_engine_domain_forge_issues::Milestone>()).ok()?,
                        )?)?;
                for item in &view.plan {
                    held = held.checked_add(bytes(item.text.as_bytes()))?;
                }
                for milestone in &view.milestones {
                    held = held.checked_add(bytes(milestone.text.as_bytes()))?;
                }
                if let Some(finished) = &view.finished {
                    held = held.checked_add(bytes(finished.as_bytes()))?;
                }
            }
            Some(held)
        }
        Stored::Release(row) => {
            let comment = match &row.comment {
                Some(comment) => bytes(comment),
                None => 0,
            };
            let pending = match &row.pending {
                Some((_, Some(resource))) => name(resource)?,
                Some((_, None)) | None => 0,
            };
            comment.checked_add(pending)
        }
    }
}

fn change_claim_bytes(claims: &[ChangeClaim]) -> Option<u64> {
    let mut held = u64::try_from(size_of_val(claims)).ok()?;
    for claim in claims {
        if let Some(test) = &claim.test {
            held = held.checked_add(skein_lib::len_u64(test.id.len()))?;
        }
    }
    Some(held)
}

/// Connector-owned description of one goal projection write.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct ProjectionEffect {
    pub resource: What,
    pub kind: u16,
    pub form: EffectForm,
    pub recovery: Recovery,
    pub access: Access,
}

/// Describe the write selected by the issue projection mechanism.
#[must_use]
pub fn describe_projection_effect(
    repository: &Repository,
    write: &skein_forge::api::Write,
) -> Option<ProjectionEffect> {
    let (resource, kind, form) = match write {
        skein_forge::api::Write::CreateIssue { .. } => (What::Repository, 8, EffectForm::Creation),
        skein_forge::api::Write::Edit { number, .. } | skein_forge::api::Write::Close { number } => {
            (What::Issue(*number), 13, EffectForm::Set)
        }
        skein_forge::api::Write::Post { number, .. } => (What::Issue(*number), 7, EffectForm::Creation),
        skein_forge::api::Write::Status { .. }
        | skein_forge::api::Write::OpenPull { .. }
        | skein_forge::api::Write::Review { .. }
        | skein_forge::api::Write::SetReviewers { .. }
        | skein_forge::api::Write::Reopen { .. }
        | skein_forge::api::Write::Merge { .. }
        | skein_forge::api::Write::Update { .. }
        | skein_forge::api::Write::CreateBranch { .. }
        | skein_forge::api::Write::Dispatch { .. }
        | skein_forge::api::Write::Rerun { .. }
        | skein_forge::api::Write::DeleteBranch { .. } => return None,
    };
    let recovery = match skein_forge_client::recovery(write) {
        skein_forge_client::Recovery::Keyed => Recovery::Keyed,
        skein_forge_client::Recovery::Conditional => Recovery::Conditional,
        skein_forge_client::Recovery::Idempotent => Recovery::Idempotent,
        skein_forge_client::Recovery::Unrecoverable => Recovery::Unrecoverable,
    };
    Some(ProjectionEffect { access: effect_access(repository, &resource, kind), resource, kind, form, recovery })
}

/// A canonical member address, bounded as protocol/sign-in.md, 3.1 requires.
#[must_use]
pub fn binding_address(address: &[u8]) -> bool {
    if !(3..=254).contains(&address.len()) || address.first() == Some(&b'@') || address.last() == Some(&b'@') {
        return false;
    }
    let mut at = false;
    for byte in address {
        if !byte.is_ascii_graphic() || byte.is_ascii_uppercase() {
            return false;
        }
        if *byte == b'@' {
            if at {
                return false;
            }
            at = true;
        }
    }
    at
}

fn runner_ci_bytes(ci: Option<&RunnerCi>) -> Option<u64> {
    match ci {
        Some(RunnerCi::Held { words }) => Some(skein_lib::len_u64(words.len())),
        Some(RunnerCi::Counting { attempts }) => skein_lib::len_u64(attempts.len())
            .checked_mul(u64::try_from(size_of::<skein_forge::api::JobAttempt>()).ok()?),
        Some(RunnerCi::Released) | None => Some(0),
    }
}

fn close_failure_bytes(failures: Option<&CloseFailures>) -> Option<u64> {
    match failures {
        Some(failures) => boxed_slices_bytes(&failures.names),
        None => Some(0),
    }
}

fn boxed_slices_bytes(slices: &[Box<[u8]>]) -> Option<u64> {
    let mut total = skein_lib::len_u64(slices.len()).checked_mul(skein_lib::len_u64(size_of::<Box<[u8]>>()))?;
    for slice in slices {
        total = total.checked_add(skein_lib::len_u64(slice.len()))?;
    }
    Some(total)
}

fn repair_bytes(why: &temper_engine_domain_forge_change::Repair) -> Option<u64> {
    if let temper_engine_domain_forge_change::Repair::LandingAt { settled: Some(value), .. } = why {
        boxed_slices_bytes(&value.files)
    } else {
        Some(0)
    }
}

fn asked_settlement_bytes(ask: &temper_engine_domain_forge_change::Ask) -> Option<u64> {
    if let temper_engine_domain_forge_change::Ask::Repair { settled: Some(value), .. } = ask {
        boxed_slices_bytes(&value.files)
    } else {
        Some(0)
    }
}

fn change_repair_bytes(
    delegate: Option<&(u64, temper_engine_domain_forge_change::Delegate)>,
    previous: Option<&PreviousLink>,
    asks: &[temper_engine_domain_forge_change::Handed],
) -> Option<u64> {
    use temper_engine_domain_forge_change as change;
    let mut total = if let Some((_, change::Delegate::Repair(why))) = delegate { repair_bytes(why)? } else { 0 };
    if let Some(PreviousLink { ask: Some(ask), .. }) = previous {
        total = total.checked_add(asked_settlement_bytes(ask)?)?;
    }
    for handed in asks {
        total = total.checked_add(asked_settlement_bytes(&handed.ask)?)?;
    }
    Some(total)
}

fn change_state_bytes(value: &temper_engine_domain_forge_change::State, depth: u32) -> Option<u64> {
    use core::mem::size_of;
    use temper_engine_domain_forge_change as change;
    if depth > 16 {
        return None;
    }
    match value {
        change::State::Judging { target, asked, .. } => skein_lib::len_u64(target.branch.len())
            .checked_add(skein_lib::len_u64(target.base.len()))?
            .checked_add(skein_lib::len_u64(asked.len()).checked_mul(8)?),
        change::State::NoChange { words } => Some(skein_lib::len_u64(words.len())),
        change::State::Gating { asked, .. } => {
            skein_lib::len_u64(asked.len()).checked_mul(u64::try_from(size_of::<u64>()).ok()?)
        }
        change::State::Held { was, hold } => u64::try_from(size_of::<change::State>())
            .ok()?
            .checked_add(skein_lib::len_u64(hold.words.len()))?
            .checked_add(change_state_bytes(was, depth.checked_add(1)?)?),
        change::State::Repairing { why, .. } => repair_bytes(why),
        change::State::Taking { .. }
        | change::State::Producing { .. }
        | change::State::Opening { .. }
        | change::State::Recreating { .. }
        | change::State::Reopening { .. }
        | change::State::Checking { .. }
        | change::State::CancellingGates { .. }
        | change::State::Queued { .. }
        | change::State::First { .. }
        | change::State::Ready { .. }
        | change::State::Preparing { .. }
        | change::State::Updating { .. }
        | change::State::WaitingProducer { .. }
        | change::State::Resolving { .. }
        | change::State::WaitingCopy { .. }
        | change::State::Landing { .. }
        | change::State::Ended
        | change::State::Landed { .. }
        | change::State::Red { .. }
        | change::State::Cleared { .. }
        | change::State::Uncleared { .. } => Some(0),
    }
}

pub use history::HistoryRange;

fn temper_revision_bytes(files: &[DotTemperFile], refused: Option<&DotTemperRefusal>) -> Option<u64> {
    let mut held = match refused {
        Some(refused) => skein_lib::len_u64(refused.words.len()),
        None => 0,
    };
    for file in files {
        held =
            held.checked_add(skein_lib::len_u64(file.path.len()))?.checked_add(skein_lib::len_u64(file.bytes.len()))?;
    }
    Some(held)
}
