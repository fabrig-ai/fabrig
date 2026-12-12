//! Work rows' states and words (temper/docs/design/client/pages/work.md, 1).

use super::is_change;
use jig_client::contract as c;
use temper_client_protocol_wire::v1 as w;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Running,
    Building,
    Repairing,
    Resolving,
    InReview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    WaitingOnYou,
    Paused,
    Waiting,
    Live(Doing),
}
impl RowState {
    #[must_use]
    pub const fn waits(self) -> bool {
        match self {
            Self::WaitingOnYou | Self::Paused | Self::Waiting => true,
            Self::Live(_) => false,
        }
    }

    /// A way's word changes what a live row says, not how it counts.
    #[must_use]
    pub fn word(self, change: Option<&w::ChangePart>) -> Option<&[u8]> {
        match self {
            Self::Live(doing) => word(Some(doing), change),
            Self::WaitingOnYou | Self::Paused | Self::Waiting => None,
        }
    }
}

pub(super) fn word(doing: Option<Doing>, change: Option<&w::ChangePart>) -> Option<&[u8]> {
    match doing {
        None | Some(Doing::Running | Doing::Building | Doing::InReview) => change?.doing.as_deref(),
        Some(Doing::Repairing | Doing::Resolving) => None,
    }
}

#[must_use]
pub fn doing(chip: &c::Chip, change: Option<&w::ChangePart>) -> Option<Doing> {
    if !is_change(chip) {
        return None;
    }
    let Some(change) = change else { return Some(Doing::Running) };
    Some(match change.step {
        Some(w::ChangeStep::Building) => Doing::Building,
        Some(w::ChangeStep::Repairing) => Doing::Repairing,
        Some(w::ChangeStep::Resolving) => Doing::Resolving,
        Some(w::ChangeStep::Reviewing) => Doing::InReview,
        None => match &change.attention {
            Some(
                w::Attention::Repairing(_)
                | w::Attention::CloseRepairing(_)
                | w::Attention::HeldRepairing(_)
                | w::Attention::ForgeHeldRepairing(_),
            ) => Doing::Repairing,
            Some(
                w::Attention::Held(_) | w::Attention::ForgeHeld(_) | w::Attention::Failed(_) | w::Attention::Reds(_),
            )
            | None => Doing::Running,
        },
    })
}

#[must_use]
pub fn row_state(line: &c::TaskLine, change: Option<&w::ChangePart>, on_you: bool) -> Option<RowState> {
    let chip = &line.chip;
    if chip.details.phase == c::ChipPhase::Ended {
        return None;
    }
    if on_you {
        return Some(RowState::WaitingOnYou);
    }
    match chip.phase {
        c::Phase::Held => {
            if let Some(hold) = &chip.details.details.hold
                && let Some(placed) = &hold.placed
                && placed.mode == c::HoldMode::Stop
                && placed.scope == (c::HoldScope::Subtree { task: chip.task })
                && !placed.lifted
            {
                return Some(RowState::Paused);
            }
            return Some(RowState::Waiting);
        }
        c::Phase::Waiting => return Some(RowState::Waiting),
        c::Phase::Idle
        | c::Phase::Due
        | c::Phase::Preparing
        | c::Phase::Claimed
        | c::Phase::Running
        | c::Phase::BackingOff
        | c::Phase::Active
        | c::Phase::Closing => {}
        c::Phase::Ended | c::Phase::Done | c::Phase::Failed | c::Phase::Cancelled => return None,
    }
    let waiting = match &line.waits_on {
        c::WaitsOn::Party { .. } | c::WaitsOn::Question { .. } | c::WaitsOn::Dependencies { .. } => {
            chip.details.details.live_delegates == 0
        }
        c::WaitsOn::Delegates | c::WaitsOn::News | c::WaitsOn::Nothing => false,
    };
    if waiting {
        return Some(RowState::Waiting);
    }
    Some(RowState::Live(doing(chip, change).unwrap_or(Doing::Running)))
}
