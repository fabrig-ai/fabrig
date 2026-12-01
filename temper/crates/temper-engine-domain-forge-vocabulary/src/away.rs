//! Away spells and decisions (temper/docs/design/domain/forge/attention.md, 4, 5).
use alloc::boxed::Box;
use skein_lib::Wall;
use temper_protocol_reaches::{Kind, Reach};

pub const AWAY_SUBJECT: u64 = 1 << 60;
pub const DECIDED_DAY_NS: u64 = 86_400_000_000_000;
pub const DECIDED_KEPT_NS: u64 = 604_800_000_000_000;
pub const DECISIONS_SHOWN: usize = 128;
pub const DECIDED_QUESTION_BYTES: usize = 400;
pub const DECIDED_OPTION_BYTES: usize = 120;
pub const DECIDED_WHY_BYTES: usize = 400;
pub const DECIDED_OPTIONS: core::ops::RangeInclusive<usize> = 2..=6;
#[must_use]
pub fn decided_subject(project: u32) -> u64 {
    (1 << 62) | (1 << 35) | u64::from(project)
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Away {
    pub party: u64,
    pub project: u32,
    pub since: Wall,
    pub until: Option<Wall>,
    pub landed: u64,
    pub off: Option<Wall>,
    pub main: u64,
}
impl Away {
    #[must_use]
    pub fn on_at(&self, wall: Wall) -> bool {
        self.off.is_none()
            && match self.until {
                Some(until) => until > wall,
                None => true,
            }
    }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Decided {
    pub project: u32,
    pub number: u32,
    pub party: u64,
    pub task: u64,
    pub at: Wall,
    pub question: Box<[u8]>,
    pub options: Box<[Box<[u8]>]>,
    pub took: Option<u8>,
    pub why: Box<[u8]>,
    pub overturned: bool,
    pub reach: Reach,
    pub answered: Option<DecisionAnswer>,
    pub suggestion: Option<Suggestion>,
    pub goal: Option<u64>,
}

/// A question of the chat's work, at its judged head (temper/docs/design/domain/copies/following.md, 4–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecisionAnswer {
    pub asker: u64,
    pub question: u64,
    pub head: Option<Box<[u8]>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Suggestion {
    pub options: Box<[Box<[u8]>]>,
    pub took: u8,
    pub why: Box<[u8]>,
}

/// The retained addition to the ordinary decided reply for a named question.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum DecidedFeedback {
    NotCopy,
    NotOpen(u64),
    NotWork(u64),
    AlreadyJudged(u64),
    Answered { asker: u64, question: u64 },
    Meanwhile(u64),
    NotSent(u64),
    Suggested { question: u64, choice: Box<[u8]> },
}

impl DecidedFeedback {
    #[must_use]
    pub fn owned_bytes(&self) -> u64 {
        match self {
            Self::Suggested { choice, .. } => skein_lib::len_u64(choice.len()),
            Self::NotCopy
            | Self::NotOpen(_)
            | Self::NotWork(_)
            | Self::AlreadyJudged(_)
            | Self::Answered { .. }
            | Self::Meanwhile(_)
            | Self::NotSent(_) => 0,
        }
    }
}

#[must_use]
pub fn decided_answer_bytes(took: Option<&[u8]>, feedback: Option<&DecidedFeedback>) -> Option<u64> {
    let words = match took {
        Some(words) => skein_lib::len_u64(words.len()),
        None => 0,
    };
    words.checked_add(match feedback {
        Some(feedback) => feedback.owned_bytes(),
        None => 0,
    })
}

/// A kept question judgement for the root to render or settle in jig.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum QuestionDecision {
    Answer { asker: u64, question: u64, words: Box<[u8]> },
    Suggest { question: u64, choice: Box<[u8]> },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecidedCall {
    pub question: Box<[u8]>,
    pub options: Box<[Box<[u8]>]>,
    pub took: u8,
    pub why: Box<[u8]>,
    pub kind: Kind,
    pub paths: Box<[Box<[u8]>]>,
    pub under: u8,
    pub answers: Option<u64>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SetAwayAnswer {
    Away,
    TooLarge,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OverturnAnswer {
    Overturned,
    Already,
    Unknown,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecisionView {
    pub number: u32,
    pub task: u64,
    pub at: Wall,
    pub question: Box<[u8]>,
    pub took: Box<[u8]>,
    pub why: Box<[u8]>,
    pub overturned: bool,
    pub reach: Reach,
    pub facts: Option<DecidedTask>,
    pub answered: Option<DecisionAnswer>,
    pub goal: Option<u64>,
    pub goal_title: Option<Box<[u8]>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecidedTask {
    pub title: Box<[u8]>,
    pub milestone: Option<crate::ChangeFrom>,
    pub ended: Option<DecidedEnd>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DecidedEnd {
    pub at: Wall,
    pub done: bool,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AskedView {
    pub number: u32,
    pub task: u64,
    pub at: Wall,
    pub reach: Reach,
    pub answered: Option<DecisionAnswer>,
    pub suggestion: Option<Suggestion>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AwaysView {
    pub rows: Box<[Away]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecisionsView {
    pub project: u32,
    pub rows: Box<[DecisionView]>,
    pub asked: Box<[AskedView]>,
    pub cut: bool,
}
