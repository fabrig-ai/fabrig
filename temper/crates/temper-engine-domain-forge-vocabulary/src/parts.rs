//! Pure row-part encodings, shared by the root and service vocabulary
//! (temper/docs/design/client/forge/parts.md, 3–4).
#![expect(clippy::manual_map, reason = "pure encodings spell out optional fields without closures")]
use crate::{MilestoneTotals, generated::client_wire::milestone_totals_to_record};
use alloc::boxed::Box;

use jig_domain_core_vocabulary::documents::TaskLine;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Wall};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_forge_change as change;

pub fn kinds(connector: u16) -> Box<[jig_domain_core_vocabulary::PartKind]> {
    use jig_domain_core_vocabulary::{PartInputs, PartKind};
    let notes = PartInputs { line: false, notes: true, delegates: false, delegate_notes: false, records: false };
    let goal = PartInputs { records: true, ..notes };
    let change = PartInputs { line: false, notes: false, delegates: false, delegate_notes: false, records: true };
    let milestone = PartInputs { line: true, notes: false, delegates: true, delegate_notes: true, records: true };
    let need = PartInputs { line: true, records: false, ..change };
    let work = PartInputs { line: true, ..change };
    Box::new([
        PartKind { owner: wire::FORGE, kind: wire::GOAL_PART, connector, bytes: wire::GOAL_PART_BYTES, inputs: goal },
        PartKind { owner: wire::FORGE, kind: wire::CHAT_PART, connector, bytes: wire::CHAT_PART_BYTES, inputs: notes },
        PartKind {
            owner: wire::FORGE,
            kind: wire::MILESTONE_PART,
            connector,
            bytes: wire::MILESTONE_PART_BYTES,
            inputs: milestone,
        },
        PartKind {
            owner: wire::FORGE,
            kind: wire::CHANGE_PART,
            connector,
            bytes: wire::CHANGE_PART_BYTES,
            inputs: change,
        },
        PartKind { owner: wire::FORGE, kind: wire::NEED_PART, connector, bytes: wire::NEED_PART_BYTES, inputs: need },
        PartKind { owner: wire::FORGE, kind: wire::WORK_PART, connector, bytes: wire::WORK_PART_BYTES, inputs: work },
    ])
}

pub fn goal(
    report: Option<&(Box<[u8]>, Wall)>,
    milestone: Option<u64>,
    own_branch: bool,
    attention: Option<w::Attention>,
    closing: w::GoalClosing,
    reds_owed: u32,
    live_tasks: Option<u32>,
) -> Option<Box<[u8]>> {
    let report = match report {
        Some((headline, at)) => Some(w::GoalReport { headline: headline.clone(), at: at.as_nanos() }),
        None => None,
    };
    let record = w::GoalPart { report, milestone, own_branch, attention, closing, reds_owed, live_tasks };
    record.encode(&w::CEILINGS).ok()
}

pub fn chat(document: Option<&[u8]>) -> Option<Box<[u8]>> {
    let record = w::ChatPart {
        document: match document {
            Some(value) => Some(value.into()),
            None => None,
        },
    };
    record.encode(&w::CEILINGS).ok()
}

#[must_use]
pub fn totals(value: &MilestoneTotals) -> w::MilestoneTotals {
    milestone_totals_to_record(value)
}

fn milestone_goal(line: &TaskLine, headline: Option<Box<[u8]>>) -> Option<w::MilestoneGoal> {
    let line = jig_protocol_engine_clients::translate::task_line(line, &jig_client_protocol_wire::CEILINGS).ok()?;
    let line = line.encode(&jig_client_protocol_wire::CEILINGS).ok()?;
    Some(w::MilestoneGoal { line, headline })
}

pub fn milestone(
    whole: Option<Wall>,
    value: &MilestoneTotals,
    goals: &[(TaskLine, Option<Box<[u8]>>)],
    attention: Option<w::Attention>,
    live_goals: Option<w::MilestoneLiveGoals>,
    waiting_goals: Option<u32>,
) -> Option<Box<[u8]>> {
    let limits = &w::CEILINGS;
    let total = value.done.checked_add(value.failed)?.checked_add(value.closed)?.checked_add(value.live)?;
    let mut kept = List::with_capacity(16);
    let whole = match whole {
        Some(at) => Some(at.as_nanos()),
        None => None,
    };
    let mut record = w::MilestonePart {
        whole,
        totals: totals(value),
        goals: kept.clone(),
        more: total,
        attention,
        live_goals,
        waiting_goals,
    };
    for (line, headline) in goals {
        if kept.len() == 16 {
            break;
        }
        let Some(goal) = milestone_goal(line, headline.clone()) else { break };
        kept.push(goal).ok()?;
        let candidate = w::MilestonePart {
            whole,
            totals: totals(value),
            goals: kept.clone(),
            more: total.saturating_sub(kept.len()),
            attention: record.attention.clone(),
            live_goals: record.live_goals.clone(),
            waiting_goals,
        };
        if candidate.measure(limits).ok()? > wire::MILESTONE_PART_BYTES {
            break;
        }
        record = candidate;
    }
    record.encode(&w::CEILINGS).ok()
}

/// A change row's part (temper/docs/design/client/forge/parts.md, 3).
pub fn change(
    attention: Option<w::Attention>,
    landing: Option<crate::GoalBranchLanding>,
    recipe: Option<&[u8]>,
    step: Option<w::ChangeStep>,
    doing: Option<&[u8]>,
) -> Option<Box<[u8]>> {
    let goal_branch_landing = match landing {
        Some(landing) => Some(w::GoalBranchLanding { goal: landing.goal, at: landing.at.as_nanos() }),
        None => None,
    };
    let recipe = match recipe {
        Some(name) => Some(skein_lib::bytes::copy_of(name)),
        None => None,
    };
    let doing = match doing {
        Some(word) => Some(skein_lib::bytes::copy_of(word)),
        None => None,
    };
    w::ChangePart { attention, goal_branch_landing, recipe, step, doing }.encode(&w::CEILINGS).ok()
}

/// Facts carried by a card's need (temper/docs/design/client/forge/parts.md, 3).
pub fn need_card(row: &crate::ChatCard) -> w::NeedCard {
    w::NeedCard { asker: row.asker, question: row.question, reach: temper_protocol_reaches::reach_record(&row.reach) }
}

/// An inbox need row's part (temper/docs/design/client/forge/parts.md, 3).
pub fn need(record: &w::NeedPart) -> Option<Box<[u8]>> {
    record.encode(&w::CEILINGS).ok()
}

/// A live way root's part (temper/docs/design/client/forge/parts.md, 3).
pub fn work(record: &w::WorkPart) -> Option<Box<[u8]>> {
    if record.measure(&w::CEILINGS).ok()? > wire::WORK_PART_BYTES {
        return None;
    }
    record.encode(&w::CEILINGS).ok()
}

/// A task hold's typed category, never its account or words.
pub fn task_hold(task: u64, since: Wall, reason: tasks::Hold) -> Option<w::AttentionHeld> {
    let hold =
        jig_protocol_engine_clients::translate::chips::hold(reason).encode(&jig_client_protocol_wire::CEILINGS).ok()?;
    Some(w::AttentionHeld { task, since: since.as_nanos(), hold })
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ChangeFact {
    Held { since: Wall, cause: change::Cause },
    Repairing { since: Wall, why: change::Repair },
}

/// The saved step, including repairs the panel calls gating.
#[must_use]
pub fn change_step(row: &change::Change) -> Option<ChangeFact> {
    match &row.state {
        change::State::Held { hold, .. } => Some(ChangeFact::Held { since: hold.since, cause: hold.cause }),
        change::State::Repairing { why, .. } | change::State::WaitingCopy { why, .. } => {
            // Attention tracks the repair's identity, not its sampled evidence.
            let why = if let change::Repair::LandingAt { gate, candidate, below, .. } = why {
                change::Repair::LandingAt { gate: *gate, candidate: *candidate, below: *below, settled: None }
            } else {
                why.clone()
            };
            Some(ChangeFact::Repairing { since: row.since, why })
        }
        change::State::Taking { .. }
        | change::State::Producing { .. }
        | change::State::Opening { .. }
        | change::State::Recreating { .. }
        | change::State::Reopening { .. }
        | change::State::Checking { .. }
        | change::State::Gating { .. }
        | change::State::Ready { .. }
        | change::State::Preparing { .. }
        | change::State::CancellingGates { .. }
        | change::State::Queued { .. }
        | change::State::First { .. }
        | change::State::Updating { .. }
        | change::State::WaitingProducer { .. }
        | change::State::Resolving { .. }
        | change::State::Landing { .. }
        | change::State::Landed { .. }
        | change::State::NoChange { .. }
        | change::State::Ended
        | change::State::Red { .. }
        | change::State::Cleared { .. }
        | change::State::Uncleared { .. }
        | change::State::Judging { .. } => None,
    }
}

/// What the change is doing, independently of its attention or panel step.
#[must_use]
pub fn display_step(state: &change::State) -> Option<w::ChangeStep> {
    let state = if let change::State::Held { was, .. } = state { was.as_ref() } else { state };
    match state {
        change::State::Producing { .. } | change::State::WaitingProducer { .. } => Some(w::ChangeStep::Building),
        change::State::Repairing { .. } => Some(w::ChangeStep::Repairing),
        change::State::Resolving { .. } => Some(w::ChangeStep::Resolving),
        change::State::Gating { .. } | change::State::Judging { .. } | change::State::CancellingGates { .. } => {
            Some(w::ChangeStep::Reviewing)
        }
        change::State::Held { .. } => unreachable!("a change is held only once"),
        change::State::Taking { .. }
        | change::State::Opening { .. }
        | change::State::Recreating { .. }
        | change::State::Reopening { .. }
        | change::State::Checking { .. }
        | change::State::Ready { .. }
        | change::State::Preparing { .. }
        | change::State::Queued { .. }
        | change::State::First { .. }
        | change::State::Updating { .. }
        | change::State::WaitingCopy { .. }
        | change::State::Landing { .. }
        | change::State::Landed { .. }
        | change::State::NoChange { .. }
        | change::State::Ended
        | change::State::Red { .. }
        | change::State::Cleared { .. }
        | change::State::Uncleared { .. } => None,
    }
}

/// The change's own attention, without joining any tasks or descendants.
#[must_use]
pub fn fact(row: &change::Change) -> Option<ChangeFact> {
    match change_step(row) {
        Some(ChangeFact::Repairing { why: change::Repair::TemperDir { .. }, .. }) | None => None,
        Some(fact @ (ChangeFact::Held { .. } | ChangeFact::Repairing { .. })) => Some(fact),
    }
}

impl ChangeFact {
    #[must_use]
    pub const fn since(&self) -> Wall {
        match self {
            Self::Held { since, .. } | Self::Repairing { since, .. } => *since,
        }
    }
}

#[must_use]
pub fn forge_held(since: Wall, cause: change::Cause) -> w::Attention {
    w::Attention::ForgeHeld(forge_hold(since, cause))
}

#[must_use]
pub fn forge_hold(since: Wall, cause: change::Cause) -> w::AttentionForgeHeld {
    w::AttentionForgeHeld {
        since: since.as_nanos(),
        hold: panel_hold(Some(cause)).expect("a forge hold has its panel cause"),
    }
}

#[must_use]
pub fn repairing(why: &change::Repair) -> w::Attention {
    w::Attention::Repairing(w::AttentionRepairing { why: reason_to_record(why) })
}

/// The same repair reason in a change panel and in row attention.
#[must_use]
pub fn reason_to_record(value: &change::Repair) -> w::Reason {
    match value {
        change::Repair::Ci => w::Reason::Ci,
        change::Repair::Review { .. } | change::Repair::Owner { .. } | change::Repair::Approval { .. } => {
            w::Reason::Review
        }
        change::Repair::TemperDir { .. } => unreachable!("projected as gating"),
        change::Repair::Gate(gate) => w::Reason::Gate(w::GateReason { gate: *gate }),
        change::Repair::Semantic => w::Reason::Semantic,
        change::Repair::LandingAt { gate, .. } | change::Repair::Landing { gate } => {
            w::Reason::Landing(w::GateReason { gate: u64::from(*gate) })
        }
    }
}

/// The same forge hold in a change panel and in row attention.
#[must_use]
pub fn panel_hold(value: Option<change::Cause>) -> Option<w::Hold> {
    Some(match value? {
        change::Cause::Stalled => w::Hold::Stalled,
        change::Cause::Repairs => w::Hold::Repairs,
        change::Cause::Questions => w::Hold::Questions,
        change::Cause::Resolutions => w::Hold::Resolutions,
        change::Cause::Updates => w::Hold::Updates,
        change::Cause::BranchMoved => w::Hold::Moved,
        change::Cause::BranchMissing => w::Hold::Missing,
        change::Cause::PullClosed => w::Hold::Closed,
        change::Cause::Retargeted => w::Hold::Retargeted,
        change::Cause::Failed => w::Hold::Failed,
        change::Cause::Runner => w::Hold::Runner,
        change::Cause::RedStands => w::Hold::RedStands,
        change::Cause::CloseRefused => w::Hold::CloseRefused,
        change::Cause::Copy { .. } => w::Hold::Copy,
        change::Cause::GoalBase => w::Hold::GoalBase,
        change::Cause::Rejected => w::Hold::Rejected,
        change::Cause::Authority(cause) => {
            w::Hold::Authority(w::AuthorityHold { reason: change::authority_words(cause) })
        }
    })
}
