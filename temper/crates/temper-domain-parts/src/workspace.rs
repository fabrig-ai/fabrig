//! The items assigned to a run or job.

use crate::FilesItem;
use alloc::boxed::Box;

/// A checkout's locator before or after the engine's protocol layer binds it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CheckoutAddress {
    /// A forge's number and the repository's name there, not its local directory.
    Forge {
        forge: u16,
        owner: Box<[u8]>,
        repository: Box<[u8]>,
    },
    Resolved(GitAddress),
}

/// The Git operands carried on the worker channel, without credentials.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GitAddress {
    /// The remote bytes, opaque to the checkout domain.
    pub remote: Box<[u8]>,
    /// The forge's Git program, or none to use the worker's own.
    pub git: Option<Box<[u8]>>,
}

impl CheckoutAddress {
    #[must_use]
    pub fn as_resolved(&self) -> Option<&GitAddress> {
        match self {
            Self::Forge { .. } => None,
            Self::Resolved(address) => Some(address),
        }
    }
}

/// A work's separate documents directory and the ref that holds its files.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsItem {
    pub tag: u64,
    pub name: Box<[u8]>,
    pub address: CheckoutAddress,
    pub identity: u32,
    pub account: Option<u64>,
    pub reference: Box<[u8]>,
    pub start: Option<[u8; 32]>,
    pub writable: bool,
    pub destination: Option<Box<[u8]>>,
}

/// The items a run works with. The checkout
/// that holds them is keyed by jig's workstream, the holding task's number.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Workspace {
    /// A run’s assigned mode; jobs ignore it.
    pub confined: bool,
    pub rerun: Option<u32>,
    pub hook_timeout_max_seconds: u32,
    pub repositories: Box<[Repository]>,
    pub documents: Option<DocumentsItem>,
    pub files: Option<FilesItem>,
}

/// The branch bytes naming where this task can save work in a repository.
pub type SaveDestination = Box<[u8]>;

/// A repository of a workspace. Names are compared byte for byte.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Repository {
    /// This task's saved-work branch, under this repository's prefix.
    pub save: Option<SaveDestination>,
    pub admit: bool,
    pub copy: bool,
    /// Deployment repository name, echoed in landed work.
    pub tag: u64,
    /// The directory it sits in, side by side with the workspace's others,
    /// and what the agent calls it: one path
    /// component, unique within the workspace.
    pub name: Box<[u8]>,
    /// The forge's owner/name for guide reports, when the locator identifies it.
    pub qualified: Option<Box<str>>,
    pub address: CheckoutAddress,
    pub start: Start,
    pub access: Access,
    /// Who the worker is to the forge for this repository, to read it and to
    /// push to it, and who commits to it: one of temper's application
    /// credentials, granted with the assignment, which the protocol layer
    /// maps to credentials and an author.
    pub identity: u32,
    /// The forge account whose entry of the identity's value authenticates git
    /// on this repository; copied, never read.
    pub account: Option<u64>,
}

/// Where a repository's checkout starts.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Start {
    /// A base branch with each head merged into it in order and committed.
    Merged {
        branch: Box<[u8]>,
        heads: Box<[[u8; 32]]>,
    },
    Merge {
        branch: Box<[u8]>,
        base: [u8; 32],
    },
    /// Replay a copy's changes since `from` onto the exact commit `onto`.
    Replay {
        branch: Box<[u8]>,
        from: [u8; 32],
        onto: [u8; 32],
    },
    /// A base branch, made from the default branch if it does not exist yet.
    Base {
        branch: Box<[u8]>,
    },
    Branch {
        branch: Box<[u8]>,
    },
    /// A commit, by its object id: the full id in 32 bytes, as the protocol
    /// layer makes it of git's (a SHA-256 id as it is, a SHA-1 id followed by
    /// twelve zero bytes), compared and never looked inside.
    Commit {
        commit: [u8; 32],
    },
    /// Saved work, on the saved-work branch `branch`.
    Saved {
        branch: Box<[u8]>,
    },
}

/// Whether a repository may be written.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Access {
    /// Writable branch, fenced to the expected previous head.
    Writable {
        push: Box<[u8]>,
        expected: Option<[u8; 32]>,
        landing: Option<Box<[u8]>>,
        delivered: Option<[u8; 32]>,
        pin: Option<[u8; 32]>,
        offer: Option<Target>,
    },
    ReadOnly,
    CreateOnly {
        branch: Box<[u8]>,
    },
    /// Ordered branches that a prepare may create, and no others.
    Prefixes {
        branches: Box<[Box<[u8]>]>,
    },
}

/// A destination and its required previous head.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Target {
    pub branch: Box<[u8]>,
    pub expected: Option<[u8; 32]>,
}
