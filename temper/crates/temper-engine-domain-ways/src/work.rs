//! Work routing vocabulary (temper/docs/design/domain/ways/values.md, 1, and temper/docs/design/domain/ways/README.md, 6).
use super::{Unresolved, WorkDeadline, WorkValues};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{people, tasks::TemplateBudget};
use temper_engine_domain_forge_vocabulary::{CopyExitTake, DraftRepository};
use temper_protocol_temper_dir as method;
pub use temper_protocol_temper_dir::{Approval as WorkApproval, Freshness as WorkFreshness};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requester {
    Person(u64),
    // The standing role's tool hands the prepared delegate to jig under its call key.
    Task(u64),
}

#[derive(Debug)]
pub enum Refusal {
    Unread,
    Unresolved(Unresolved),
    Damaged { revision: u64, fault: method::Fault },
    Approval(Box<[u8]>),
    Words(Box<[u8]>),
    Core(people::Refusal),
}

/// A start's own values (temper/docs/design/domain/ways/README.md, 2, and temper/docs/design/domain/ways/values.md, 1).
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct StartWork {
    pub project: u32,
    pub way: Option<Box<[u8]>>,
    pub words: Box<[u8]>,
    pub repository: Option<DraftRepository>,
    pub into: Option<u64>,
    pub from: Option<WorkFrom>,
    pub after: Box<[u64]>,
    pub values: WorkValues,
    pub llm: Option<WorkLlm>,
}

/// A person's pushed source, with an optional commit in lowercase hexadecimal.
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct WorkFrom {
    pub branch: Box<[u8]>,
    pub at: Option<Box<[u8]>>,
}

/// A chat starts its own recipe, independently of the offered ways.
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct StartChat {
    pub project: u32,
    pub words: Box<[u8]>,
    pub budget: Option<TemplateBudget>,
    pub deadline: Option<WorkDeadline>,
    pub llm: Option<WorkLlm>,
    pub after: Box<[u64]>,
}

/// Model flags and account number as given by the starter, including values that are not offered.
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct WorkLlm {
    pub model: Option<Box<[u8]>>,
    pub effort: Option<Box<[u8]>>,
    pub speed: Option<Box<[u8]>>,
    pub account: Option<u32>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WorkWays {
    pub state: WorkWaysState,
    pub refused: Option<Box<[u8]>>,
    pub offered: Box<[OfferedWorkWay]>,
    pub ignored: Box<[Box<[u8]>]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WorkWaysState {
    Own { revision: u64, source: Box<[u8]> },
    Stock,
    Unread,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OfferedWorkWay {
    pub name: Box<[u8]>,
    pub start: Option<Box<[u8]>>,
    pub inputs: Box<[Box<[u8]>]>,
    pub takes: Box<[CopyExitTake]>,
    pub headline: Box<[u8]>,
    pub line: Option<Box<[u8]>>,
    pub default: bool,
    pub ignored: Box<[Box<[u8]>]>,
}

#[must_use]
pub fn creation(project: u32, words: Box<[u8]>) -> StartWork {
    StartWork {
        project,
        way: None,
        words,
        repository: None,
        into: None,
        from: None,
        after: Box::new([]),
        values: WorkValues::EMPTY,
        llm: None,
    }
}

pub mod accept;
pub mod branch;
pub mod change;
mod copies;
mod members;
pub mod models;
pub mod offers;
mod texts;

pub use copies::cap_words;
pub use members::*;
pub use texts::*;
