//! Worker workspace carriers (temper/docs/design/domain/worker/hosted-runs.md, 1.1;
//! temper/docs/design/protocol/channel.md, 4).
use alloc::boxed::Box;

/// A checkout's authoritative forge start, prepared afresh by the worker.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ForgeStart {
    /// The frozen base of a prepare round (temper/docs/design/domain/worker/jobs.md).
    Commit(skein_forge::api::Commit),
    /// Standalone publication: fetch only the pinned base, then create this single ref.
    PublishWays {
        base: skein_forge::api::Commit,
        branch: Box<[u8]>,
    },
    Base(Box<[u8]>),
    Branch(Box<[u8]>),
    Saved(Box<[u8]>),
    Merge {
        branch: Box<[u8]>,
        base: skein_forge::api::Commit,
    },
    Replay {
        branch: Box<[u8]>,
        from: skein_forge::api::Commit,
        onto: skein_forge::api::Commit,
    },
    /// The landing branch with each head merged into it in order
    /// (temper/docs/design/domain/worker/hosted-runs.md, 1.1).
    Merged {
        branch: Box<[u8]>,
        heads: Box<[skein_forge::api::Commit]>,
    },
}

/// The extra lease and start facts of a copy's assignment.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyCheckout {
    pub copy_head: skein_forge::api::Commit,
    pub offer: Box<[u8]>,
    pub offer_head: skein_forge::api::Commit,
    pub due: Option<crate::CopyDue>,
}

/// One adopted repository translated for the worker's workspace.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ForgeRepository {
    pub copy: Option<Box<CopyCheckout>>,
    /// Branches a prepare job may create, in stack order.
    pub prefixes: Box<[Box<[u8]>]>,
    /// This repository delivers for a report run: a goal design or a copy offer.
    pub delivers: bool,
    /// This task's saved-work branch, under this repository's prefix.
    pub save: Option<Box<[u8]>>,
    pub tag: u64,
    pub provider: skein_forge::api::Repository,
    pub name: Box<[u8]>,
    pub host: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub start: ForgeStart,
    pub push: Option<Box<[u8]>>,
    /// Lease for a job pushing a pinned commit rather than a branch checkout.
    pub expected: Option<skein_forge::api::Commit>,
    pub landing: Option<Box<[u8]>>,
    /// This task's own checked delivery (temper/docs/design/protocol/channel.md, 4).
    pub delivered: Option<skein_forge::api::Commit>,
    /// Named check base for this hold (temper/docs/design/protocol/channel.md, 4).
    pub pin: Option<skein_forge::api::Commit>,
    pub identity: u32,
}

/// A work's separate documents directory, hosted in the project's home
/// (temper/docs/design/domain/documents/README.md, 2 and 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsItem {
    pub tag: u64,
    pub name: Box<[u8]>,
    pub provider: skein_forge::api::Repository,
    pub owner: Box<[u8]>,
    pub repository: Box<[u8]>,
    pub identity: u32,
    pub reference: Box<[u8]>,
    pub start: Option<skein_forge::api::Commit>,
    pub writable: bool,
    /// A different, not yet created write ref when reading an offer's source.
    pub destination: Option<Box<[u8]>>,
}

/// A chat's file directories and waiting file metadata (temper/docs/design/domain/copies/files.md, 3.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FilesItem {
    pub received: Box<[u8]>,
    pub to_hand: Box<[u8]>,
    pub waiting: Box<[WaitingFile]>,
    pub hand: HandBounds,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaitingFile {
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HandBounds {
    pub file_bytes: u32,
    pub files: u32,
    pub bytes: u32,
}

/// Concrete checkout roots for one assignment; the workstream that owns
/// their cache is the hub's (jig's `domain/hosts/README.md`, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ForgeWorkspace {
    /// The project's rerun bound, if it states one.
    pub rerun: Option<u32>,
    /// The project's hook ceiling, from the settings built at restore.
    pub hook_timeout_max_seconds: u32,
    pub repositories: Box<[ForgeRepository]>,
    pub documents: Option<Box<DocumentsItem>>,
    pub files: Option<Box<FilesItem>>,
}

impl Default for ForgeWorkspace {
    fn default() -> Self {
        Self {
            rerun: None,
            hook_timeout_max_seconds: crate::settings::ProjectLanding::default().hook_timeout_max_seconds,
            repositories: Box::new([]),
            documents: None,
            files: None,
        }
    }
}

/// The edits and bounded unified diff of a documents push
/// (temper/docs/design/domain/documents/README.md, 4, *Admitted*).
#[derive(Clone, Default, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsChange {
    pub files: Box<[EditedDocument]>,
    pub patch: Box<[u8]>,
    pub cut: u64,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EditedDocument {
    pub name: Box<[u8]>,
    pub edit: DocumentEdit,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentEdit {
    Added,
    Changed,
    Removed,
}
