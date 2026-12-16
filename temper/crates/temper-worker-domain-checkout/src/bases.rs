//! A repository's base and its update (temper/docs/design/domain/worker/bases.md, 2–3).

use alloc::boxed::Box;
use skein_lib::{Duration, Token};

use crate::{Failure, Refusal, git::Commit};

/// Where a base's operation runs: the base by its store's token, and the repository's program.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub base: Token,
    pub git: Option<Box<[u8]>>,
}

/// How copies go, as the start's probe found (temper/docs/design/protocol/git-bases.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Copies {
    Clone,
    Bytes,
}

/// One operation on a base (temper/docs/design/protocol/git-bases.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    Look {
        remote: Box<[u8]>,
        head: Commit,
        identity: u32,
        account: Option<u64>,
    },
    Copy {
        by: Copies,
    },
    Make {
        remote: Box<[u8]>,
    },
    CheckOut {
        head: Commit,
        identity: u32,
        account: Option<u64>,
    },
    Contents {
        head: Commit,
        identity: u32,
        account: Option<u64>,
    },
    Check {
        head: Commit,
    },
    /// Pack the base's git directory, and its store too if `store` is true.
    Pack {
        store: bool,
    },
    Place {
        remote: Box<[u8]>,
        head: Commit,
        when: u64,
    },
    Discard,
    Retire,
}

impl Operation {
    /// The identity and installation account for an operation that reaches the forge.
    #[must_use]
    pub const fn identity_and_account(&self) -> Option<(u32, Option<u64>)> {
        match self {
            Self::Look { identity, account, .. }
            | Self::CheckOut { identity, account, .. }
            | Self::Contents { identity, account, .. } => Some((*identity, *account)),
            Self::Copy { .. }
            | Self::Make { .. }
            | Self::Check { .. }
            | Self::Pack { .. }
            | Self::Place { .. }
            | Self::Discard
            | Self::Retire => None,
        }
    }
}

/// A base's own terminals; other operations end in [`crate::git::Done::Succeeded`] or fail.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Done {
    Looked { hook: bool },
    Checked { files: Box<[Box<[u8]>]>, cut: bool },
}

/// A base the start kept, or the cache holds (temper/docs/design/protocol/git-bases.md, 3 and 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Kept {
    pub remote: Box<[u8]>,
    pub head: Commit,
    /// Wall time in nanoseconds since the Unix epoch.
    pub when: u64,
}

#[derive(PartialEq, Eq, Debug)]
pub struct WarmSpec {
    pub remote: Box<[u8]>,
    pub git: Option<Box<[u8]>>,
    pub identity: u32,
    pub account: Option<u64>,
    pub head: Commit,
}

/// How the job's hook ended: passed, or anything else (including a refusal, fault, cancel or deadline).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WarmHook {
    Passed,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    Store,
    Look,
    Copy,
    Make,
    CheckOut,
    Contents,
    Check,
    Pack,
    Place,
    Discard,
    Retire,
}

/// Time from the step's operation ask to its end.
#[derive(PartialEq, Eq, Debug)]
pub struct Took {
    pub step: Step,
    pub time: Duration,
}

/// The update's answer before the hook. `took` lists steps since admission, in order.
#[derive(PartialEq, Eq, Debug)]
pub enum Warmed {
    /// The hook may run in `warming/<base>/tree`. `from` is the previous head if copied.
    Ready { base: Token, from: Option<Commit>, took: Box<[Took]> },
    /// The head holds no hook: the base, if any, retired.
    NoHook { from: Option<Commit>, took: Box<[Took]> },
    /// Refused at the entrance: nothing held, nothing touched.
    Refused { refusal: Refusal },
    /// A step failed: `warming` set aside, the base as it was. `Failure` uses repository 0.
    Failed { failure: Failure, step: Step, detail: Box<[u8]>, took: Box<[Took]> },
    /// Aborted: `warming` set aside, the base as it was.
    Aborted { took: Box<[Took]> },
}

/// The update's answer after the hook. `took` lists steps since `Ready`, in order.
#[derive(PartialEq, Eq, Debug)]
pub enum Placed {
    /// In place at `head`.
    Warmed {
        head: Commit,
        took: Box<[Took]>,
    },
    /// The hook failed: `warming` set aside, the base as it was.
    Discarded {
        took: Box<[Took]>,
    },
    /// Tracked files differ from the head: set aside, the base as it was.
    Differs {
        files: Box<[Box<[u8]>]>,
        cut: bool,
        took: Box<[Took]>,
    },
    /// A step after the hook failed. A failed `Place` leaves no known base. `Failure` uses repository 0.
    Failed {
        failure: Failure,
        step: Step,
        detail: Box<[u8]>,
        took: Box<[Took]>,
    },
    Aborted {
        took: Box<[Took]>,
    },
}
