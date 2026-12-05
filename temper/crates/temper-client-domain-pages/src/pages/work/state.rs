//! A placed piece's state, separate from its attention (temper/docs/design/client/pages/home.md, 1.1, Work).

use super::{Belongs, Card, Facts, Item, Where, has_queued};
use crate::pages::{Root, attention::Attention, chats, goals};
use jig_client::contract as c;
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

/// Classify a placed In flight row from the shared lists, independently of its sort rank.
#[must_use]
pub fn state(root: &dyn Root, facts: &Facts, card: &Card) -> WorkState {
    let mut placed = false;
    match &card.attention {
        Some(Attention::Waits(_)) => return WorkState::NeedsYou,
        Some(Attention::Part(part)) => match part {
            w::Attention::Held(held) => {
                if let Some(reason) = decode_hold_category(&held.hold) {
                    if let c::HoldCategory::Placed { .. } = reason {
                        placed = true;
                    } else {
                        return WorkState::Stuck;
                    }
                }
            }
            w::Attention::ForgeHeld(_) => return WorkState::Stuck,
            w::Attention::Failed(_) => return WorkState::Failed,
            w::Attention::Repairing(_)
            | w::Attention::CloseRepairing(_)
            | w::Attention::HeldRepairing(_)
            | w::Attention::ForgeHeldRepairing(_) => return WorkState::Repairing,
            w::Attention::Reds(_) => {}
        },
        None => {}
    }
    match card.item {
        Item::Milestone(task) => milestone_state(root, task, placed, card.reds_owed),
        Item::Goal(task) => goal_state(root, facts, task, placed, card.reds_owed),
        // Placement only gives chats a card while one of their changes is in a train.
        Item::Chat(_) => WorkState::Landing,
        Item::Change(task) => change_state(facts, task, placed),
    }
}

fn milestone_state(root: &dyn Root, task: u64, mut placed: bool, reds_owed: u32) -> WorkState {
    let mut only_reds = false;
    if let Some(milestones) = root.pages().milestones() {
        if let Some(milestone) = milestones.milestone(task) {
            match milestone.live_goals {
                Some(w::MilestoneLiveGoals::Landing) => return WorkState::Landing,
                Some(w::MilestoneLiveGoals::Waiting) => return WorkState::Waiting,
                None => {}
            }
            if let Some(row) = &milestone.facts
                && row.whole.is_some()
                && let Some(totals) = &milestone.totals
            {
                only_reds =
                    reds_owed > 0 && totals.live == 0 && (totals.done > 0 || totals.failed > 0 || totals.closed > 0);
            }
        }
        if let Some(line) = goals::goal(milestones.lines(), &[], task) {
            placed |= placed_hold(&line.chip);
        }
    }
    underway(placed, only_reds)
}

fn goal_state(root: &dyn Root, facts: &Facts, task: u64, mut placed: bool, reds_owed: u32) -> WorkState {
    let closing = match root.pages().goals() {
        Some(goals) => goals.closing(task),
        None => None,
    };
    if closing == Some(&w::GoalClosing::Landing) {
        return WorkState::Landing;
    }
    let mut only_reds = false;
    if let Some(line) = live_goal(root, task) {
        match goals::state(&line.chip, false, false, line.delegates_total) {
            goals::State::Waits(_) | goals::State::WaitsForRoom => return WorkState::Waiting,
            goals::State::Needs { .. }
            | goals::State::Paused
            | goals::State::Planning
            | goals::State::Running
            | goals::State::Landed
            | goals::State::Closed
            | goals::State::Failed => {}
        }
        placed |= placed_hold(&line.chip);
        only_reds = reds_owed > 0
            && line.delegates_total > 0
            && line.delegates_done == line.delegates_total
            && closing == Some(&w::GoalClosing::None)
            && !has_queued(&facts.changes, Belongs::Goal(task));
    }
    underway(placed, only_reds)
}

fn change_state(facts: &Facts, task: u64, placed: bool) -> WorkState {
    for change in &facts.changes {
        if change.task == task {
            if let Where::Queued { .. } = change.at {
                return WorkState::Landing;
            }
            break;
        }
    }
    underway(placed, false)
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

fn live_goal(root: &dyn Root, task: u64) -> Option<&c::TaskLine> {
    if let Some(goals) = root.pages().goals()
        && let Some(live) = goals.live(root.client())
        && let Some(line) = goals::goal(live.as_slice(), &[], task)
        && !chats::ended(&line.chip)
    {
        return Some(line);
    }
    for milestone in root.pages().milestones()?.drawn() {
        if let Some(line) = goals::goal(milestone.goals.as_slice(), &[], task)
            && !chats::ended(&line.chip)
        {
            return Some(line);
        }
    }
    None
}
