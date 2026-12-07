//! Pure goal closer reports (temper/docs/design/domain/forge/branches-closer.md, 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod policy;
pub mod relay;
mod report;
mod selection;
pub use policy::{
    Acceptance, AcceptanceStands, Child, CloseJob, Closer, Decision, Facts, Hold, LandingCheck, ReportCheck,
    ReportFields, ReportRead, Running, Step, Stepped, step,
};
pub use selection::{PullSelection, SELECTION_JOBS, SelectionProgress, selection_answer, selection_read};
#[cfg(test)]
mod tests;

pub use report::{
    Concluded, GoalFinish, LOG_START_BYTES, Landed, Landing, REPORT_OPENING, Report, SELECTION_LINE_BYTES,
    SELECTION_PREFIX, Selection, Unlanded, Why, first_line, goal_asked, goal_left, left_section, selection_line, words,
};

/// The branch holder for a closer, also the recipient of its questions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Goal(u64),
    Milestone(u64),
}

impl Subject {
    #[must_use]
    pub fn task(self) -> u64 {
        match self {
            Self::Goal(task) | Self::Milestone(task) => task,
        }
    }

    #[must_use]
    pub fn noun(self) -> &'static [u8] {
        match self {
            Self::Goal(_) => b"goal",
            Self::Milestone(_) => b"milestone",
        }
    }
}
