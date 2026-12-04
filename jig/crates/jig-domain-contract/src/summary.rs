//! The phase rule shared by the project census and task listings (jig/docs/design/domain/engine/views.md, 7).

use crate::ops::Active;

/// The lifecycle input to the census, after the caller determines eligibility and effective hold cause.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stage {
    Active(Active),
    Waiting,
    Closing,
    /// `placed` is true only when the effective cause is a placed hold.
    Held {
        placed: bool,
    },
    /// A non-worker or ended task does not contribute to the census.
    Absent,
}

/// The one census bucket a live agent or job contributes to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Phase {
    Running,
    Queued,
    Idle,
    Waiting,
    Closing,
    Paused,
    Stuck,
}

/// Classify a task for the project census without reading task or project state.
#[must_use]
pub const fn classify(stage: Stage) -> Option<Phase> {
    Some(match stage {
        Stage::Active(Active::Preparing | Active::Claimed { .. } | Active::Running { .. }) => Phase::Running,
        Stage::Active(Active::Due | Active::BackingOff { .. }) => Phase::Queued,
        Stage::Active(Active::Idle) => Phase::Idle,
        Stage::Waiting => Phase::Waiting,
        Stage::Closing => Phase::Closing,
        Stage::Held { placed: true } => Phase::Paused,
        Stage::Held { placed: false } => Phase::Stuck,
        Stage::Absent => return None,
    })
}
