/// Facts a party keeps.

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum PersonFact {
    /// "Skip" on the project's "To begin".
    ToBegin { project: u32 },
    /// The person started `goal` from `chat`'s document.
    GoalFrom { project: u32, chat: u64, goal: u64, at: u64 },
    /// A legacy fact kept for stored rows and refused on new dismissals.
    KeepAsking { project: u32, subject: temper_protocol_reaches::Subject, at: u64 },
    /// Keep these with no edits on the project's ways.
    Ways { project: u32 },
}

/// A dismissal's answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DismissAnswer {
    Dismissed,
    Refused,
    TooLarge,
}

/// The subject `dismissed`, outside the task numbers.
pub const DISMISSED_SUBJECT: u64 = 1 << 61;
