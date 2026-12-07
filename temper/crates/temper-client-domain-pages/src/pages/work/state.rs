//! A placed piece's state, separate from its attention (temper/docs/design/client/pages/home.md, 1.1, Work).

use crate::pages::attention;
use jig_client::contract as c;
use skein_lib::Wall;
use temper_client_domain_forge::parts::decode_hold_category;
use temper_client_protocol_wire::v1 as w;

/// A piece of work's displayed state (temper/docs/design/client/pages/home.md, 1.1, Work).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkState {
    NeedsYou,
    Stuck,
    Failed,
    Repairing,
    Landing,
    Moving,
    Waiting,
    Paused,
}

/// The Work tile and purpose tallies list the same live states in this order.
pub(in crate::pages) const TILE_STATE_ORDER: [WorkState; 8] = [
    WorkState::NeedsYou,
    WorkState::Stuck,
    WorkState::Failed,
    WorkState::Repairing,
    WorkState::Landing,
    WorkState::Moving,
    WorkState::Waiting,
    WorkState::Paused,
];

/// Classify a way root and rank its attention independently of the displayed state.
pub(super) fn piece(
    row: &c::TaskLine,
    part: Option<&w::WorkPart>,
    waits: Option<Wall>,
    queued: bool,
    attending: Option<&w::Attention>,
) -> (WorkState, (u8, bool, Wall)) {
    if let Some(at) = waits {
        return (WorkState::NeedsYou, (0, false, at));
    }
    let (own, closing, live, reds) = match part {
        Some(part) => (part.attention.as_ref(), Some(&part.closing), part.live_tasks.as_ref(), part.reds_owed),
        None => (None, None, None, 0),
    };
    let mut rank = attention::order_with_reds(None, reds);
    let mut state = None;
    let mut placed = placed_hold(&row.chip);
    for fact in [own, attending].into_iter().flatten() {
        let (kind, at) = attention::part_order(fact);
        rank = rank.min((kind, at.is_none(), at.unwrap_or(Wall::EPOCH)));
        if let Some((priority, class)) = attention_state(fact) {
            if let Some((previous, _)) = state
                && previous <= priority
            {
                // The higher-priority class is already held.
            } else {
                state = Some((priority, class));
            }
        }
        if let w::Attention::Held(held) = fact
            && let Some(c::HoldCategory::Placed { .. }) = decode_hold_category(&held.hold)
        {
            placed = true;
        }
    }
    // Core facts still identify the root's own hold if neither forge source gave attention.
    if state.is_none()
        && let c::ChipPhase::Held { reason, .. } = row.chip.details.phase
    {
        rank = rank.min((1, false, row.chip.details.details.phase_since));
        if let c::HoldCategory::Placed { .. } = reason {
            placed = true;
        } else {
            return (WorkState::Stuck, rank);
        }
    }
    if let Some((_, state)) = state {
        return (state, rank);
    }
    if closing == Some(&w::GoalClosing::Resolving) {
        return (WorkState::Repairing, rank);
    }
    if queued || closing == Some(&w::GoalClosing::Landing) || live == Some(&w::MilestoneLiveGoals::Landing) {
        return (WorkState::Landing, rank);
    }
    if live == Some(&w::MilestoneLiveGoals::Waiting)
        || (if let c::ChipPhase::Waiting { dependencies, more, holds } = &row.chip.details.phase {
            !dependencies.is_empty() || *more || *holds
        } else {
            false
        })
    {
        return (WorkState::Waiting, rank);
    }
    let only_reds = reds > 0
        && closing == Some(&w::GoalClosing::None)
        && row.chip.details.details.live_delegates == 0
        && row.delegates_total > 0
        && row.delegates_done == row.delegates_total;
    (underway(placed, only_reds), rank)
}

fn attention_state(fact: &w::Attention) -> Option<(u8, WorkState)> {
    match fact {
        w::Attention::Held(held) => match decode_hold_category(&held.hold) {
            Some(c::HoldCategory::Placed { .. }) | None => None,
            Some(_) => Some((0, WorkState::Stuck)),
        },
        w::Attention::ForgeHeld(_) => Some((0, WorkState::Stuck)),
        w::Attention::Failed(_) => Some((1, WorkState::Failed)),
        w::Attention::Repairing(_)
        | w::Attention::CloseRepairing(_)
        | w::Attention::HeldRepairing(_)
        | w::Attention::ForgeHeldRepairing(_) => Some((2, WorkState::Repairing)),
        w::Attention::Reds(_) => None,
    }
}

const fn underway(placed: bool, only_reds: bool) -> WorkState {
    if placed {
        WorkState::Paused
    } else if only_reds {
        WorkState::Repairing
    } else {
        WorkState::Moving
    }
}

fn placed_hold(chip: &c::Chip) -> bool {
    if let c::ChipPhase::Held { reason: c::HoldCategory::Placed { .. }, .. } = chip.details.phase {
        return true;
    }
    false
}
