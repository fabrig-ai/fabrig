//! Party batches and proposed actions (jig/docs/design/domain/people/acts.md, 1).

use super::{Amendment, Authority, Grant, LlmChoice, Parameter, TaskExecutor, WakePolicy};
use crate::ops::Cadence;
use crate::procedures::Budget;
use crate::recipes::{CharterRef, Name, Recipes, Symbol};
use alloc::boxed::Box;

/// A party's explicitly proposed action.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    Batch(Box<[Member]>),
    /// A held deployment settings set, identified by its request digest.
    Settings {
        against: u32,
        digest: [u8; 32],
    },
    /// Amend a task at the displayed specification revision.
    Amend {
        task: u64,
        revision: u64,
        amendment: Box<Amendment>,
    },
}

/// One member of a party's batch, mirroring the tasks child's New.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Member {
    pub charter: Option<CharterRef>,
    pub recipe: Option<Name>,
    pub recipes: Option<Box<Recipes>>,
    pub executor: TaskExecutor,
    pub words: Box<[u8]>,
    pub parameters: Box<[Parameter]>,
    pub inputs: Box<[u64]>,
    pub contract: Contract,
    pub authority: Authority,
    pub budget: Budget,
    pub deadline: Deadline,
    pub wake: Option<WakePolicy>,
    pub dependencies: Box<[Dependency]>,
    pub named: Box<[Grant]>,
    /// Connectors' symbols this member holds, each resolved by its connector once the task has its number
    /// (jig/docs/design/domain/tasks/holds.md, 2).
    pub symbols: Box<[Symbol]>,
    pub tracked: Option<u32>,
    pub label: u32,
    pub flags: Flags,
    /// The agent task's LLM choice; `None` takes its charter's default (jig/docs/design/domain/tasks/README.md, 3).
    pub llm: Option<LlmChoice>,
    pub cadence: Option<Cadence>,
}
/// The member's result contract, mirroring tasks' contracts.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Contract {
    Report { words: u32 },
    Change { connector: u16, kind: u16, words: u32 },
    Verdict { choices: Box<[Verdict]> },
}

/// The request deadline retained until the task-making decision.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Deadline {
    Named,
    Span(skein_lib::Duration),
}
/// A dependency within the batch or the party's reach.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Dependency {
    Batch(u32),
    Existing(u64),
}
/// One allowed verdict.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Verdict {
    pub code: u32,
    pub words: u32,
    pub followups: u32,
    pub fields: Box<[FieldRule]>,
}
/// A required machine field.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FieldRule {
    pub name: Box<[u8]>,
    pub max: u32,
}
/// Task flags, mirroring the tasks child's flags.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Flags {
    pub conversation: bool,
    pub listed: bool,
    pub retention: Retention,
    pub ended_by: EndedBy,
}
impl Flags {
    pub const PLAIN: Flags =
        Flags { ended_by: EndedBy::Result, conversation: false, listed: false, retention: Retention::Kept };
}
/// A task's retention class.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Retention {
    Kept,
    ForgottenOnceRead,
}

/// The immutable authority that may end a task (jig/docs/design/domain/tasks/lifecycle-endings.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EndedBy {
    Result,
    Requester,
    /// A named procedure closes an agent task (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
    Closer(Closer),
    /// A standing agent task ends only by cancel (jig/docs/design/domain/tasks/standing.md, 2).
    Standing,
}

/// The procedure named to close a task (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Closer {
    pub connector: u16,
    pub code: u32,
}
