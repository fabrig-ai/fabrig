//! Forge documents from retained facts (domain/landing.md, 14; domain/forge/attention.md, 1).
use crate::{Panel, PersonFact, ReceiptRun};
use alloc::boxed::Box;
use core::mem::size_of_val;
use jig_domain_core_vocabulary::waits::Bound;
use temper_engine_domain_forge_landing as policy;
mod landing;
pub use landing::{LandingRound, LandingSearch, LandingSearchTests, SearchPass, SearchSelection};
pub mod changes;
pub use changes::{
    ChangeFrom, ChangesAttending, ChangesLanded, ChangesQueue, ChangesQueued, ChangesSigned, ChangesView, TrainLanding,
};
pub mod follows;
pub use follows::{DependencyView, FollowLagEntry, FollowView, FollowsView, follows_subject};

/// The changes waiting on a person's approval, the party's own scope (domain/forge/change/questions.md, 2).
pub const APPROVALS_SUBJECT: u64 = (1 << 62) | (1 << 37);

/// A project changes subject lies outside task and landing list subjects.
#[must_use]
pub fn changes_subject(project: u32) -> u64 {
    (1 << 62) | (1 << 33) | u64::from(project)
}

/// A project list subject lies outside the task number space.
#[must_use]
pub fn landings_subject(project: u32, ended: bool) -> u64 {
    (1 << 62) | (u64::from(ended) << 32) | u64::from(project)
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Document {
    Findings(crate::Findings),
    Change(Panel),
    Landing(LandingView),
    Landings(LandingsView),
    Follows(FollowsView),
    Changes(ChangesView),
    Status(crate::StatusView),
    Aways(crate::AwaysView),
    Decisions(crate::DecisionsView),
    Dismissals(Box<[PersonFact]>),
    Devices(crate::DevicesView),
    Drafts(crate::DraftsView),
    Copy(Option<Box<crate::CopyView>>),
    Offers(crate::Offers),
    Chats(crate::Chats),
}
/// One landing, its members, gate proofs and the project's turn holder.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingView {
    pub read_hold: Option<Box<[u8]>>,
    pub waits: Option<LandingWait>,
    pub task: u64,
    pub project: u32,
    pub phase: policy::Phase,
    pub members: Box<[LandingMember]>,
    pub preparation: u16,
    pub stale_proofs: u32,
    pub turn: Option<u64>,
    pub train: Option<LandingTrain>,
    pub round: LandingRound,
    pub step: LandingStep,
    pub probe: Option<[u8; 32]>,
}
/// Resolved names for a wait (domain/landing-waits.md, 2, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingWait {
    pub on: LandingWaitFor,
    pub change: Option<u64>,
    pub gate: Option<Box<[u8]>>,
    pub run: Option<u64>,
    pub landing: Option<u64>,
    pub since: Option<skein_lib::Wall>,
    pub bound: Option<Bound>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LandingWaitFor {
    Nothing,
    Release,
    Ready,
    Turn,
    Prepare,
    Prefixes,
    Open,
    Close,
    Delete,
    Post,
    Run,
    Receipt,
    Judgement,
    Merge,
    Record,
    Ancestry,
    Read,
    Room,
}
/// A train is one repository and landing branch (domain/landing-turn.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingTrain {
    pub repository: skein_forge::api::Repository,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub branch: Box<[u8]>,
}
/// The phase refined by the round's durable work (domain/landing.md, 14).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LandingStep {
    Waiting,
    Preparing,
    Proving,
    Proved,
    Turn,
    Landed,
    Held,
    Cancelled,
    Judging,
    Leaving,
    Recording,
    Telling,
    Probing,
    ProbingByTest,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PrefixJudgement {
    pub prefix: [u8; 32],
    pub verdict: temper_engine_domain_forge_change::Status,
    pub gates: Box<[crate::PanelGate]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingMember {
    pub change: u64,
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub branch: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub pull: Option<u64>,
    pub base: Option<[u8; 32]>,
    pub candidate: Option<[u8; 32]>,
    pub landed: Option<[u8; 32]>,
    pub gates: Box<[LandingGate]>,
    pub head: Option<[u8; 32]>,
    pub left: Option<policy::Leave>,
    pub judgement: Option<PrefixJudgement>,
    pub settled: Option<policy::Settlement>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingGate {
    pub name: Box<[u8]>,
    pub blocking: bool,
    pub key: Option<[u8; 32]>,
    pub proof: GateProof,
    pub faults: u32,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum GateProof {
    Unkeyed,
    Keyed,
    Waiting,
    Dispatched { attempt: u16, run: Option<u64> },
    Passed(ReceiptRun),
    Failed(ReceiptRun),
}
/// A project's retained landings, live first, newest task first within each group.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingsView {
    pub now: skein_lib::Wall,
    pub turn_since: Option<skein_lib::Wall>,
    pub project: u32,
    pub turn: Option<u64>,
    pub landings: Box<[LandingLine]>,
    pub refused: Box<[RefusedTrain]>,
    pub refused_more: u32,
}
/// A train's current forming refusal (temper/docs/design/domain/landing-forming.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RefusedTrain {
    pub train: LandingTrain,
    pub since: skein_lib::Wall,
    pub cause: RefusedTrainCause,
    pub changes: Box<[u64]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RefusedTrainCause {
    Landings { landings: u32, holders: Box<[u64]> },
    Jig { make: u64, why: Box<[u8]>, retry: skein_lib::Wall },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingLine {
    pub waits: Option<LandingWait>,
    pub step: Option<LandingStep>,
    pub last_event: Option<skein_lib::Wall>,
    pub task: u64,
    pub phase: policy::Phase,
    pub changes: Box<[u64]>,
    pub repositories: Box<[Box<[u8]>]>,
    pub landed: Box<[[u8; 32]]>,
    pub train: Option<LandingTrain>,
}
impl Document {
    /// Owned storage retained by the root's asking decision (domain/routing.md, 1).
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "each document charges its owned view evidence beside its record")]
    pub fn owned_bytes(&self) -> usize {
        let mut size = size_of::<Self>();
        match self {
            Self::Findings(view) => size = size.saturating_add(findings_bytes(view)),
            Self::Copy(copy) => {
                if let Some(copy) = copy {
                    size = size.saturating_add(copy.owned_bytes());
                }
            }
            Self::Chats(view) => size = size.saturating_add(view.owned_bytes()),
            Self::Offers(view) => {
                size = size.saturating_add(size_of_val(view.rows.as_ref()));
                for row in &view.rows {
                    size = size.saturating_add(row.title.len());
                    for field in [&row.way, &row.prompt].into_iter().flatten() {
                        size = size.saturating_add(field.len());
                    }
                }
            }
            Self::Drafts(view) => {
                size = size.saturating_add(size_of_val(view.rows.as_ref()));
                for draft in &view.rows {
                    size = size
                        .saturating_add(draft.owner.len())
                        .saturating_add(draft.name.len())
                        .saturating_add(draft.row.path.len())
                        .saturating_add(draft.row.branch.len())
                        .saturating_add(draft.row.title.len());
                }
            }
            Self::Follows(view) => {
                size = size.saturating_add(follows::owned_bytes(view));
            }
            Self::Changes(view) => {
                size = size
                    .saturating_add(view.landing.len())
                    .saturating_add(size_of_val(view.queues.as_ref()))
                    .saturating_add(size_of_val(view.landed.as_ref()))
                    .saturating_add(size_of_val(view.landed_default.as_ref()))
                    .saturating_add(changes::attending_bytes(&view.attending));
                for queue in &view.queues {
                    size = size
                        .saturating_add(queue.repository.len())
                        .saturating_add(queue.branch.len())
                        .saturating_add(size_of_val(queue.changes.as_ref()));
                    if let Some(flight) = &queue.in_flight {
                        size = size.saturating_add(flight.title.len()).saturating_add(from_bytes(
                            flight.goal.as_ref(),
                            flight.chat.as_ref(),
                            flight.milestone.as_ref(),
                        ));
                    }
                    for change in &queue.changes {
                        size = size.saturating_add(change.title.len()).saturating_add(from_bytes(
                            change.goal.as_ref(),
                            change.chat.as_ref(),
                            change.milestone.as_ref(),
                        ));
                    }
                }
                for change in &view.landed {
                    size = size.saturating_add(change.title.len()).saturating_add(from_bytes(
                        change.goal.as_ref(),
                        change.chat.as_ref(),
                        change.milestone.as_ref(),
                    ));
                    size = size.saturating_add(size_of_val(change.signed.as_ref()));
                    for sign in &change.signed {
                        if let Some(name) = &sign.name {
                            size = size.saturating_add(name.len());
                        }
                    }
                }
                for change in &view.landed_default {
                    size = size.saturating_add(change.title.len()).saturating_add(from_bytes(
                        change.goal.as_ref(),
                        change.chat.as_ref(),
                        change.milestone.as_ref(),
                    ));
                    size = size.saturating_add(size_of_val(change.signed.as_ref()));
                    for sign in &change.signed {
                        if let Some(name) = &sign.name {
                            size = size.saturating_add(name.len());
                        }
                    }
                }
            }
            Self::Devices(view) => {
                size = size.saturating_add(size_of_val(view.rows.as_ref()));
                for row in &view.rows {
                    size = size.saturating_add(row.label.len()).saturating_add(row.endpoint.len());
                }
            }
            Self::Aways(view) => {
                size = size.saturating_add(size_of_val(view.rows.as_ref()));
            }
            Self::Decisions(view) => {
                size = size
                    .saturating_add(size_of_val(view.rows.as_ref()))
                    .saturating_add(size_of_val(view.asked.as_ref()));
                for row in &view.rows {
                    size = size
                        .saturating_add(row.question.len())
                        .saturating_add(row.took.len())
                        .saturating_add(row.why.len());
                }
            }
            Self::Status(view) => {
                size = size.saturating_add(view.branch.len()).saturating_add(size_of_val(view.recent_main.as_ref()));
                if let Some(brief) = &view.brief {
                    size = size.saturating_add(brief.heap_bytes());
                }
            }
            Self::Dismissals(rows) => {
                size = size.saturating_add(size_of_val(rows.as_ref()));
            }
            Self::Change(panel) => {
                size = size
                    .saturating_add(panel.owner.len())
                    .saturating_add(panel.name.len())
                    .saturating_add(panel.branch.len())
                    .saturating_add(panel.landing.len())
                    .saturating_add(panel.approval_bytes())
                    .saturating_add(panel.gates.len().saturating_mul(size_of::<crate::PanelGate>()));
                if let Some(source) = &panel.source {
                    size = size.saturating_add(source.branch.len());
                }
                if let crate::PanelStep::Queued { ahead, .. } = &panel.step {
                    size = size.saturating_add(size_of_val(ahead.as_ref()));
                }
            }
            Self::Landing(view) => {
                size = size
                    .saturating_add(wait_bytes(view.waits.as_ref()))
                    .saturating_add(phase_bytes(&view.phase))
                    .saturating_add(size_of_val(view.members.as_ref()))
                    .saturating_add(train_bytes(view.train.as_ref()))
                    .saturating_add(view.round.branch.len())
                    .saturating_add(view.round.failure.len())
                    .saturating_add(landing::search_bytes(view.round.search.as_ref()));
                for member in &view.members {
                    size = size
                        .saturating_add(member.owner.len())
                        .saturating_add(member.name.len())
                        .saturating_add(member.branch.len())
                        .saturating_add(member.landing.len())
                        .saturating_add(size_of_val(member.gates.as_ref()));
                    if let Some(judgement) = &member.judgement {
                        size = size.saturating_add(size_of_val(judgement.gates.as_ref()));
                    }
                    for gate in &member.gates {
                        size = size.saturating_add(gate.name.len());
                        if let GateProof::Passed(run) | GateProof::Failed(run) = &gate.proof {
                            size = size.saturating_add(run.url.len());
                        }
                    }
                }
            }
            Self::Landings(view) => {
                size = size.saturating_add(size_of_val(view.landings.as_ref()));
                size = size.saturating_add(size_of_val(view.refused.as_ref()));
                for row in &view.refused {
                    let evidence = match &row.cause {
                        RefusedTrainCause::Landings { holders, .. } => size_of_val(holders.as_ref()),
                        RefusedTrainCause::Jig { why, .. } => why.len(),
                    };
                    size = size
                        .saturating_add(train_bytes(Some(&row.train)))
                        .saturating_add(size_of_val(row.changes.as_ref()))
                        .saturating_add(evidence);
                }
                for row in &view.landings {
                    size = size
                        .saturating_add(phase_bytes(&row.phase))
                        .saturating_add(size_of_val(row.changes.as_ref()))
                        .saturating_add(size_of_val(row.repositories.as_ref()))
                        .saturating_add(size_of_val(row.landed.as_ref()))
                        .saturating_add(train_bytes(row.train.as_ref()))
                        .saturating_add(wait_bytes(row.waits.as_ref()));
                    for name in &row.repositories {
                        size = size.saturating_add(name.len());
                    }
                }
            }
        }
        size
    }
}
fn wait_bytes(wait: Option<&LandingWait>) -> usize {
    match wait {
        Some(LandingWait { gate: Some(gate), .. }) => gate.len(),
        Some(LandingWait { gate: None, .. }) | None => 0,
    }
}
fn train_bytes(train: Option<&LandingTrain>) -> usize {
    match train {
        Some(train) => train.owner.len().saturating_add(train.name.len()).saturating_add(train.branch.len()),
        None => 0,
    }
}
fn findings_bytes(view: &crate::Findings) -> usize {
    let mut size = size_of_val(view.rows.as_ref()).saturating_add(size_of_val(view.areas.as_ref()));
    for row in &view.rows {
        size = size.saturating_add(row.title.len());
        for field in [&row.area, &row.why].into_iter().flatten() {
            size = size.saturating_add(field.len());
        }
    }
    for area in &view.areas {
        size = size.saturating_add(area.name.len()).saturating_add(area.words.len());
        if let Some(owner) = &area.owner {
            size = size.saturating_add(owner.owned_bytes());
        }
    }
    if let Some(triager) = &view.triager {
        size = size.saturating_add(triager.owned_bytes());
    }
    size
}
fn from_bytes(goal: Option<&ChangeFrom>, chat: Option<&ChangeFrom>, milestone: Option<&ChangeFrom>) -> usize {
    let mut size = 0usize;
    for value in [goal, chat, milestone].into_iter().flatten() {
        size = size.saturating_add(value.title.len());
    }
    size
}

fn phase_bytes(phase: &policy::Phase) -> usize {
    match phase {
        policy::Phase::Held { was, .. } => size_of::<policy::Phase>().saturating_add(phase_bytes(was)),
        policy::Phase::Waiting
        | policy::Phase::Preparing
        | policy::Phase::Proving
        | policy::Phase::Proved { .. }
        | policy::Phase::Turn { .. }
        | policy::Phase::Landed
        | policy::Phase::Cancelled => 0,
    }
}
