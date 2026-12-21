//! Outcomes of preparing a workspace and running work in it.

use crate::{PushFailure, Unhanded};
use alloc::boxed::Box;

/// What became of one repository in a push or a save.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "diagnostics stay inline with a fixed byte capacity")]
pub enum Landing {
    Conflicted {
        files: Box<[Box<[u8]>]>,
    },
    /// A failed invocation, with its typed reason and bounded diagnostics.
    Explained {
        failure: PushFailure,
    },
    /// Its change is on the branch, as `commit`, by its object id (as in
    /// [`Start::Commit`](crate::Start::Commit)).
    Landed {
        commit: [u8; 32],
    },
    /// The branch moved since the run started: nothing was pushed.
    Moved,
    /// The push failed, and did not land: a retry may succeed.
    Failed,
    /// The forge refused the push: the identity's permissions, a protected
    /// branch, a hook. A retry will not do better.
    Refused,
    /// It had no change.
    Unchanged,
}

/// What a run left on the forge: the repositories its pushes landed in, by
/// their deployment tags, ascending, each with the last commit landed
/// there (the head a pull request is to show); and its save, if one was made,
/// each repository's outcome in the assignment's order.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Work {
    pub landed: Box<[Landed]>,
    pub saved: Option<Box<[SavedRepository]>>,
    /// The writable documents directory's terminal save outcome, independent of repository saves.
    pub documents: Option<Box<Landing>>,
    pub replayed: Box<[Replayed]>,
    pub unhanded: Box<[Unhanded]>,
    pub unhanded_more: u32,
}

/// A replay that conflicted and kept the old copy.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Replayed {
    pub tag: u64,
    pub conflicts: Box<[Box<[u8]>]>,
}

/// One repository's save, named by tag with how its checkout started.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SavedRepository {
    pub tag: u64,
    pub from_saved: bool,
    pub landing: Landing,
}

/// A repository a run's pushes landed in: its deployment tag, and
/// the last commit landed there, checked unless it came by an unchecked save.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Landed {
    pub tag: u64,
    pub commit: [u8; 32],
    pub checked: bool,
}

/// Why a workspace could not be prepared, in temper's detail: what jig's
/// answer says as transient or permanent, naming the repository.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preparation {
    /// The forge could not be reached, something failed on the worker's
    /// side, an operation ran out of time, or the workspace is held by
    /// another run of its workstream: a retry may work.
    Transient,
    /// The forge does not have what the assignment names for the repository
    /// named by `tag`: permanent until someone makes it.
    Missing { tag: u64, missing: Missing },
    /// The forge refused the identity of the repository named by `tag`:
    /// permanent until the identity's credentials or permissions change.
    Refused { tag: u64 },
    /// The head that did not merge into this repository's base.
    Conflicted { tag: u64, head: [u8; 32] },
}

/// What the forge does not have.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Missing {
    Repository,
    /// A branch to start from, or the default branch a base branch is to be
    /// made from.
    Branch,
    Commit,
}
