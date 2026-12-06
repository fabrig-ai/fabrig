//! Party amendments and authority values (jig/docs/design/domain/people/acts.md, 1).

use super::{LlmChoice, Models, PersonAddress};
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

/// A person's whole optional task edit and bounded explanation.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Amendment {
    /// Track at a priority, or untrack, by a maintainer.
    pub tracked: Option<Tracking>,
    /// Re-address a person task, naming its displayed person-task revision.
    pub addressed: Option<AddressChange>,
    /// Replace the agent task's instructions; an empty value clears them.
    pub instructions: Option<Box<[u8]>>,
    pub spec: Option<Spec>,
    pub wake: Option<WakePolicy>,
    pub dependencies: Option<Box<[u64]>>,
    pub authority: Option<Authority>,
    /// Replace the agent task's LLM choice from its next run (jig/docs/design/domain/tasks/README.md, 3).
    pub llm: Option<LlmChoice>,
    pub reason: Box<[u8]>,
    pub cadence: Option<crate::ops::Cadence>,
    /// Replace the requester-given name; `None` keeps it.
    pub name: Option<Box<[u8]>>,
}

/// Whether a task is tracked at a priority.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tracking {
    /// A goal at this priority.
    Tracked { priority: u32 },
    /// No goal from this decision.
    Untracked,
}

/// A person task's whole address replacement and independent decision revision.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddressChange {
    pub revision: u64,
    pub address: PersonAddress,
}

/// Human supplied words, parameters and retained inputs.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Spec {
    pub words: Box<[u8]>,
    pub parameters: Box<[Parameter]>,
    pub inputs: Box<[u64]>,
    pub asks: bool,
}

/// One human supplied specification parameter.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Parameter {
    Number { name: u32, value: u64 },
    Bytes { name: u32, value: Box<[u8]> },
    Resource { name: u32, connector: u16, resource: u64 },
}

/// Wake rules supplied by a person for the task's later messages.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WakePolicy {
    pub words: WakeRule,
    pub notices: WakeRule,
    pub news: WakeRule,
    pub results: ResultsWake,
    pub questions: bool,
    pub answers: bool,
    pub timers: bool,
}

/// One way a class of messages wakes a task.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WakeRule {
    Never,
    Immediate,
    Batch {
        count: u32,
        age: Duration,
    },
    /// At most once in `span` from the task's last run's start (jig/docs/design/domain/tasks/messages.md, 3).
    Paced {
        span: Duration,
    },
}

/// How delegate results wake their requester.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResultsWake {
    Never,
    Each,
    LastOrFailure,
}

/// Human requested authority value checked against role and deployment ceilings by root.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Authority {
    pub tools: u64,
    /// One bit per configured model, in the configuration's order; the people domain keeps no
    /// model names.
    /// Omission retains the contextual default; named masks reference the enclosing ask's names.
    pub models: Option<Models>,
    pub grants: Box<[Grant]>,
    pub delegation: Delegation,
    pub spend: u64,
    pub deadline: Option<Wall>,
    pub notes: u8,
    pub note_resources: Box<[ResourceScope]>,
}

/// One connector resource pattern in a person's requested note authority.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ResourceScope {
    pub connector: u16,
    pub pattern: Pattern,
}

/// One connector resource grant in a person's requested authority.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Grant {
    pub connector: u16,
    pub kind: u16,
    pub pattern: Pattern,
}

/// Literal segments and terminal coverage of one resource grant.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pattern {
    pub segments: Box<[Box<[u8]>]>,
    pub last: Last,
}

/// Terminal resource coverage requested by a person.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Last {
    Exact(Box<[u8]>),
    Open(Box<[u8]>),
}

/// Allowed child executor identities and structural limits.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Delegation {
    pub kinds: Box<[Executor]>,
    pub tasks: u32,
    pub depth: u32,
}

/// One requested child executor kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Executor {
    Job(u32),
    Charter(u32),
    Procedure(u32),
    Role(u32),
}
