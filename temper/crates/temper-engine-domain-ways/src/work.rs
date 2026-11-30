//! Work routing vocabulary (temper/docs/design/domain/ways/README.md, 3 and 6).
use super::{Unresolved, WorkValues};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people;
use temper_engine_domain_forge_vocabulary::DraftRepository;
use temper_protocol_temper_dir::{self as method, Command};
pub use temper_protocol_temper_dir::{Approval as WorkApproval, Command as WorkCommand, Freshness as WorkFreshness};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requester {
    Person(u64),
    // The standing role's tool hands the prepared delegate to jig under its call key.
    Task(u64),
}

#[derive(Debug)]
pub enum Refusal {
    Unread,
    NotOffered(Box<[u8]>),
    NotFitting(Box<[u8]>),
    Unresolved(Unresolved),
    Damaged { revision: u64, fault: method::Fault },
    Approval(Box<[u8]>),
    Words(Box<[u8]>),
    Core(people::Refusal),
}

/// A start's own values (temper/docs/design/domain/ways/README.md, 2 and 3).
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct StartWork {
    pub project: u32,
    pub command: WorkCommand,
    pub way: Option<Box<[u8]>>,
    pub words: Box<[u8]>,
    pub repository: Option<DraftRepository>,
    pub milestone: Option<u64>,
    pub after: Box<[u64]>,
    pub values: WorkValues,
    pub llm: Option<WorkLlm>,
}

/// Names as given by the starter, including values that are not offered.
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct WorkLlm {
    pub model: Option<Box<[u8]>>,
    pub effort: Option<Box<[u8]>>,
    pub speed: Option<Box<[u8]>>,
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
    pub command: Option<WorkCommand>,
    pub headline: Box<[u8]>,
    pub line: Option<Box<[u8]>>,
    pub default: bool,
    pub ignored: Box<[Box<[u8]>]>,
}

#[must_use]
pub fn creation(project: u32, command: Command, words: Box<[u8]>) -> StartWork {
    StartWork {
        project,
        command,
        way: None,
        words,
        repository: None,
        milestone: None,
        after: Box::new([]),
        values: WorkValues::EMPTY,
        llm: None,
    }
}

pub mod change;
mod members;
pub mod models;
pub mod offers;
mod texts;

pub use members::*;
pub use texts::*;
