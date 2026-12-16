//! What the checkout asks of io (domain/worker/README.md, 8): git and file
//! operations on the worker's disk. The protocol layer runs each as one
//! fixed sequence of contained git invocations and file operations, and parses what it says
//! into one terminal ([`Done`]); the domain never parses.
//!
//! A workspace is a directory io names by the workspace's token. Its
//! repositories sit side by side in it, each in a directory named by the
//! repository's name ([`Place`]), so that code that refers to a sibling by
//! path works. Where an operation supplies its `remote`, the protocol layer
//! maps that address to a URL and never interprets it otherwise.
//!
//! io settles every operation before it ends it (5.3): one that runs out of
//! time or is cancelled ends only once its process tree has exited, so that
//! nothing of it touches the workspace afterwards.
//!
//! No credentials reach the disk: an operation that reaches the forge, or
//! commits, names the `identity` it acts as, which the protocol layer maps to
//! credentials, or to an author, for that invocation only, never into a
//! repository's configuration, where an agent could read them.

use alloc::boxed::Box;

use skein_lib::Token;

use crate::bases;

/// A commit, as git names it: its object id, in a fixed-size value the
/// protocol layer makes from git's output, the full id in 32 bytes (a SHA-256
/// id as it is, a SHA-1 id followed by twelve zero bytes). The domain compares
/// commits and never looks inside.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Commit([u8; 32]);

impl Commit {
    /// Made below the domain, from what git said.
    #[must_use]
    pub const fn new(raw: [u8; 32]) -> Commit {
        Commit(raw)
    }

    /// What it was made from, for the layer that made it.
    #[must_use]
    pub const fn raw(self) -> [u8; 32] {
        self.0
    }
}

/// A repository in a workspace: the workspace's directory, as io names it, and
/// the repository's name, the one path component its directory has there.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub workspace: Token,
    pub repository: Box<[u8]>,
    /// The repository's program, carried to io, never read.
    pub git: Option<Box<[u8]>>,
}

/// Object ids of the trees supplied for a merge (protocol/git-operations.md, 1.6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Trees {
    pub head: Commit,
    pub theirs: Commit,
    pub base: Commit,
}

/// The maximum number of messages one commit range can return.
pub const MESSAGE_RANGE_COMMITS: u32 = 256;
/// The maximum total raw message bytes one commit range can return.
pub const MESSAGE_RANGE_BYTES: usize = 1024 * 1024;

/// An operation, asked of io. Each ends in the terminals its documentation
/// names, in [`Done::Succeeded`] if it names none, or in [`Done::Failed`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Op {
    ChatFiles {
        at: crate::files::Place,
        operation: Box<crate::files::Operation>,
    },
    Documents {
        at: crate::documents::Place,
        operation: Box<crate::documents::Operation>,
    },
    Base {
        at: bases::Place,
        operation: Box<bases::Operation>,
    },
    /// Write or consume the mark for a cut run (domain/worker/checkouts.md).
    Keep {
        workspace: Token,
        mark: Option<Kept>,
    },
    /// Move HEAD and the index to a local commit, keeping all working files. Ends Committed.
    Reset {
        at: Place,
        commit: Commit,
    },
    /// Best-effort check files (domain/forge/reds.md, 5.2).
    Reds {
        at: Place,
        action: Reds,
    },
    /// Make the workspace's work and Git directories empty and retire its old store references.
    Make {
        workspace: Token,
        stores: Box<[Token]>,
    },
    /// Make a bare object store whole before moving it into place (protocol/git-operations.md, 1.11).
    Store {
        store: Token,
        aside: Option<Token>,
        remote: Box<[u8]>,
        identity: u32,
        account: Option<u64>,
        git: Option<Box<[u8]>>,
    },
    /// Whether the worker's directory holds remote, taking on a kept work tree from its store if needed.
    /// Local; ends Looked.
    Look {
        at: Place,
        remote: Box<[u8]>,
        store: Token,
    },
    /// Make an empty repository borrowing its store, without reaching the forge.
    Clone {
        at: Place,
        remote: Box<[u8]>,
        store: Token,
    },
    /// Copy a repository from its base without reaching the forge (protocol/git-bases.md, 2.9).
    CopyBase {
        at: Place,
        remote: Box<[u8]>,
        store: Token,
        head: Commit,
        by: bases::Copies,
    },
    /// Fetch `want` into the store and point the repository at it. Ends
    /// in `Fetched`, or fails `Missing` if the forge has no such branch or
    /// commit, or no default branch.
    Fetch {
        at: Place,
        store: Token,
        remote: Box<[u8]>,
        want: Want,
        into: Into,
        identity: u32,
        account: Option<u64>,
    },
    /// Fetch the forge's `refs/temper/counts` with its blob into the store and point the repository's
    /// `refs/temper/counts` at it (protocol/git-operations.md, 1.3). Ends in `Fetched`, or in
    /// `Succeeded` where the forge has none, the repository's reference removed.
    Counts {
        at: Place,
        store: Token,
        remote: Box<[u8]>,
        identity: u32,
        account: Option<u64>,
    },
    /// Point a repository reference at a commit already present. Ends in `Succeeded`.
    Point {
        at: Place,
        into: Into,
        commit: Commit,
    },
    /// Count and repack the store, then the repository (protocol/git-operations.md, 1.14).
    Pack {
        at: Place,
        store: Option<Token>,
    },
    /// Create `branch` on the forge at `commit`, only if it does not exist:
    /// a branch that does is left where it is, and the operation ends in
    /// `Exists`.
    Create {
        at: Place,
        remote: Box<[u8]>,
        branch: Box<[u8]>,
        commit: Commit,
        identity: u32,
        account: Option<u64>,
    },
    /// Make the repository's working tree exactly `commit`'s tree: what is not
    /// in it is removed, including untracked nested repositories. HEAD is
    /// detached at commit, and the merge state is cleared. A copy keeps ignored files.
    /// With `clean: false`,
    /// the caller supplies a newly cloned repository in an empty workspace.
    CheckOut {
        at: Place,
        commit: Commit,
        clean: bool,
        keep_ignored: bool,
        copied_index: bool,
        identity: u32,
        account: Option<u64>,
    },
    /// Replay a detached checkout's commits after `from` onto `onto`. Conflicts
    /// are named and the replay aborted before returning to the caller.
    Replay {
        at: Place,
        from: Commit,
        onto: Commit,
        identity: u32,
        account: Option<u64>,
    },
    /// Read the finish hook's relation from the checked commit, not the live files.
    FinishHook {
        at: Place,
        commit: Commit,
    },
    /// Whether fetched ancestor is contained in commit, including equality. Local and read-only.
    IsAncestor {
        at: Place,
        ancestor: Commit,
        commit: Commit,
    },
    /// Read a fetched commit's stored message. Local and read-only.
    Message {
        at: Place,
        commit: Commit,
    },
    /// Read the raw messages of commits reachable from `commit` but not its merge base with `pin`.
    CommitMessages {
        at: Place,
        pin: Commit,
        commit: Commit,
    },
    /// Whether head and upstream share a commit absent from base (protocol/git-operations.md, 1.9).
    Brings {
        at: Place,
        head: Commit,
        base: Commit,
        upstream: Commit,
    },
    /// Stream paths differing between two commits, including deletions, without
    /// rename detection. Ends Paths with the first name in git's order, or none;
    /// `markdown: false` excludes Markdown names for design delivery and checks
    /// the resulting plan if the diff adds or modifies an entry under `.goal/`.
    /// Each path is bounded; the file count is not.
    DiffPaths {
        at: Place,
        before: Commit,
        after: Commit,
        markdown: bool,
    },
    /// Name tracked work-tree changes and staged paths relative to the offered commit.
    /// The work tree and the run's index are inspected separately. Ends in Paths.
    Tracked {
        at: Place,
        commit: Commit,
    },
    /// Merge fetched `theirs` into the checked-out commit, without committing;
    /// leave conflict markers and merge state on disk. With given trees, merge
    /// those trees and leave the same parents. Ends Merged/Conflicted.
    Merge {
        at: Place,
        theirs: Commit,
        trees: Option<Trees>,
        identity: u32,
        account: Option<u64>,
    },
    /// Fetch the missing contents of their tree and the merge bases' trees,
    /// without changing the checkout (protocol/git-operations.md, 1.15).
    Contents {
        at: Place,
        theirs: Commit,
        identity: u32,
        account: Option<u64>,
    },
    /// Commit the working tree exactly as it is, on `parent`, with the message `title` and `body`,
    /// authored as `identity`. Ends in `Committed`, or in `Unchanged` if the tree is `parent`'s and
    /// `merging` is None and `always` is false. With a second parent it always records both parents; before doing so io
    /// refuses markers remaining in originally conflicted paths, ending `Conflicted` with those
    /// paths. A delivery snapshot reads the checkout's parents, keeps an unchanged local
    /// commit, validates its second parent on the remote and advances HEAD after committing
    /// (temper/docs/design/protocol/git-operations.md, 1.7).
    Commit {
        at: Place,
        parent: Commit,
        merging: Option<Commit>,
        always: bool,
        title: Box<[u8]>,
        body: Box<[u8]>,
        identity: u32,
        snapshot: Option<Snapshot>,
        /// Use the run's staged index, not its working files (prepare settlement).
        staged: bool,
    },
    /// Push `commit` to `branch` on the forge, normally as a fast-forward:
    /// a branch that does not exist is created, and one that is not an
    /// ancestor of `commit` is left where it is, and the operation ends in
    /// `Rejected`. A supplied `expected` is an additional exact old-head
    /// condition, including when ordinary ancestry would permit the push. A replay
    /// may rewind, but only under a supplied lease.
    Push {
        at: Place,
        remote: Box<[u8]>,
        commit: Commit,
        branch: Box<[u8]>,
        expected: Option<Commit>,
        rewind: bool,
        /// The projected head may need blobs from its worker-owned origin.
        lazy_blobs: bool,
        identity: u32,
        account: Option<u64>,
    },
    /// Push exactly this commit, only if the branch still names `expected`.
    /// A lease mismatch ends in Rejected, including an already-moved branch at `commit`.
    PushLeased {
        at: Place,
        remote: Box<[u8]>,
        commit: Commit,
        branch: Box<[u8]>,
        expected: Commit,
        identity: u32,
        account: Option<u64>,
    },
    /// Overlay method files on `tip`, making a one-parent commit only if its tree changes.
    /// No work tree or index is used.
    WriteFiles {
        at: Place,
        tip: Commit,
        request: Box<crate::write::Request>,
        identity: u32,
        account: Option<u64>,
    },
    /// Set the source tree's root `.goal` entry to the base's. Commit on tip and source
    /// (one parent if identical), or end `Unchanged` if a distinct tip already represents source.
    /// Fetch missing contents of the projected tree before delivery. Does not touch the index, work tree or refs.
    ProjectHead {
        at: Place,
        tip: Commit,
        source: Commit,
        base: Commit,
        title: Box<[u8]>,
        identity: u32,
        account: Option<u64>,
    },
}

/// Whether a workspace was saved by a drain or was held when its worker stopped.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeptState {
    Kept,
    Held,
}

/// The mark beside a workspace, private to this worker, versioned by its file.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Kept {
    pub workspace: Token,
    pub key: Box<[u8]>,
    pub state: KeptState,
    pub repositories: Box<[KeptRepository]>,
    pub when: u64,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct KeptRepository {
    pub name: Box<[u8]>,
    pub remote: Box<[u8]>,
    pub commit: Commit,
    pub merging: Option<Commit>,
    pub unchecked: bool,
}

/// Check files resolved by git rev-parse --git-path (domain/forge/reds.md, 5.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Reds {
    Prepare { wait_ms: u32, rerun_processes: u32 },
    Clear,
    Read { check: u64 },
    Write { reds: Box<[Red]>, watch: Box<[Box<[u8]>]> },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Red {
    pub key: Box<[u8]>,
    /// Exact object bytes, preserving SHA-1 or SHA-256 width.
    pub head: Box<[u8]>,
}

/// The local reference a fetch writes (temper/docs/design/protocol/git-operations.md, 1.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Into {
    /// The scratch reference, moved freely by fetches.
    Fetched,
    /// The landing pin, written once during prepare.
    Landing,
}

/// Delivery reads HEAD and `MERGE_HEAD` before committing, preserving a local
/// commit whose tree is unchanged. A second parent must be reachable from
/// this remote's branches or tags, except for a committed merge at `pushed`
/// with no merge in progress (temper/docs/design/protocol/git-operations.md, 1.7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Snapshot {
    pub remote: Box<[u8]>,
    pub account: Option<u64>,
    /// A head the remote already holds; its committed merge need not be checked again.
    pub pushed: Option<Commit>,
}

/// What a fetch asks for.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Want {
    /// The tip of a branch.
    Branch { branch: Box<[u8]> },
    /// A commit, by its hash.
    Commit { commit: Commit },
    /// The tip of the forge's default branch.
    Default,
}

/// io's terminal for an operation.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "diagnostics stay inline with a fixed byte capacity")]
pub enum Done {
    Base(bases::Done),
    ChatFiles(crate::files::Done),
    DocumentFiles {
        files: Box<[crate::documents::File]>,
    },
    InvalidDocuments(crate::documents::Invalid),
    /// A snapshot's second parent is no longer reached by the remote. Nothing staged.
    ParentUnreachable {
        head: Commit,
        merging: Option<Commit>,
        parent: Commit,
    },
    /// A bounded results file, removed after reading; one extra byte marks oversize.
    Results {
        bytes: Option<Box<[u8]>>,
    },
    /// Complete changed-path list, bounded by the path limits, and any goal plan refusal.
    Paths {
        files: Box<[Box<[u8]>]>,
        goal_plan: Option<crate::goal_plan::Why>,
    },
    /// The directory holds the requested remote.
    Looked {
        holds: bool,
    },
    /// The standalone local ancestry query.
    IsAncestor {
        contains: bool,
    },
    /// Raw message bytes, or none if the invocation's stdout exceeded its cap.
    Message {
        message: Option<Box<[u8]>>,
    },
    /// Complete raw messages, or none if the count or total byte bound was exceeded.
    CommitMessages {
        base: Commit,
        messages: Option<Box<[Box<[u8]>]>>,
    },
    /// The local upstream contribution query.
    Brings {
        brings: bool,
    },
    /// Merge has no unresolved paths; the next explicit merge commit still
    /// records both parents. No commit was made by the merge operation.
    Merged,
    /// Merge left conflicts, or a merge commit refused remaining markers.
    /// Paths are bounded by the checkout's conflict/path limits; cut records
    /// a retained prefix rather than the whole listing.
    Conflicted {
        files: Box<[Box<[u8]>]>,
        cut: bool,
        count: u64,
        merge_hook_conflicted: bool,
    },
    /// `Make`, `Store`, `Clone`, `Create`, `CheckOut`, `Push`: done as asked.
    Succeeded,
    /// `Fetch`, `Counts`: what was asked for is at `commit`, now in the repository.
    Fetched {
        commit: Commit,
    },
    /// `Replay`: the new detached head, ready for a leased push.
    Replayed {
        commit: Commit,
    },
    /// `FinishHook`: relation and the deliver entry's object id in the checked tree.
    FinishHook {
        present: bool,
        finish: crate::FinishHook,
        hook: Option<Box<[u8]>>,
    },
    /// `Commit`: the tree is committed as `commit`.
    Committed {
        commit: Commit,
    },
    /// `Commit`: the tree is its parent's, and nothing was committed.
    Unchanged,
    /// `Create`: the branch exists already, and was left where it is.
    Exists,
    /// `Push`: the branch is not an ancestor of the commit, so the push would
    /// not be a fast-forward; nothing was pushed.
    Rejected,
    /// The operation did not do what it was asked.
    Failed {
        fault: Fault,
    },
    /// Failed, with the bounded tail of git output supplied by io.
    FailedWithOutput {
        fault: Fault,
        diagnostic: PushDiagnostic,
    },
}

impl Done {
    /// A complete in-memory listing, or a retained prefix when no full listing is available.
    #[must_use]
    pub fn conflicted(files: Box<[Box<[u8]>]>, cut: bool) -> Self {
        let count = skein_lib::len_u64(files.len());
        let mut merge_hook_conflicted = false;
        let hook = crate::HookKind::Merge.path();
        for path in &files {
            if path.as_ref() == hook {
                merge_hook_conflicted = true;
            }
            if let Some(rest) = hook.strip_prefix(path.as_ref())
                && rest.starts_with(b"/")
            {
                merge_hook_conflicted = true;
            }
        }
        Self::Conflicted { files, cut, count, merge_hook_conflicted }
    }

    #[must_use]
    pub const fn paths(files: Box<[Box<[u8]>]>) -> Self {
        Self::Paths { files, goal_plan: None }
    }
}

/// Why an operation failed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fault {
    /// `Store`, `Fetch`, `Counts`, `Create`, `Push`, `CheckOut`, `Merge`: the forge has no such repository;
    /// Fetch may also name a branch or commit the forge lacks.
    Missing { missing: Missing },
    /// `Store`, `Fetch`, `Counts`, `Create`, `Push`, `CheckOut`, `Merge`: the forge refused: the identity's
    /// credentials or permissions, a protected branch, a hook.
    Refused,
    /// A push touched a workflow but its GitHub App lacks Workflows permission.
    Workflows,
    /// `Store`, `Fetch`, `Counts`, `Create`, `Push`, `CheckOut`, `Merge`: the forge could not be reached or failed.
    Unreachable,
    /// Something failed on the worker's side: the disk, or git itself.
    Broken,
    /// The deadline passed first, and io stopped it.
    TimedOut,
    /// The cancel won the race, and io stopped it.
    Cancelled,
}

impl Fault {
    /// Closed fault words for operator diagnostics (temper/docs/design/domain/worker/jobs.md).
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Missing { missing: Missing::Repository } => b"Missing(Repository)",
            Self::Missing { missing: Missing::Branch } => b"Missing(Branch)",
            Self::Missing { missing: Missing::Commit } => b"Missing(Commit)",
            Self::Refused => b"Refused",
            Self::Workflows => b"Workflows",
            Self::Unreachable => b"Unreachable",
            Self::Broken => b"Broken",
            Self::TimedOut => b"TimedOut",
            Self::Cancelled => b"Cancelled",
        }
    }
}

/// What the forge does not have.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Missing {
    Repository,
    Branch,
    Commit,
}

/// An operation's kind, for the facts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Base,
    Files,
    Keep,
    Reset,
    Reds,
    Store,
    Look,
    Make,
    Clone,
    CopyBase,
    Fetch,
    Counts,
    Point,
    Pack,
    Create,
    CheckOut,
    Replay,
    FinishHook,
    Merge,
    Contents,
    IsAncestor,
    Message,
    Brings,
    DiffPaths,
    Commit,
    Push,
}

impl Op {
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Op::Base { .. } => Kind::Base,
            Op::ChatFiles { .. } => Kind::Files,
            Op::Documents { operation, .. } => match operation.as_ref() {
                crate::documents::Operation::Prepare { .. } | crate::documents::Operation::Tip { .. } => Kind::Fetch,
                crate::documents::Operation::Empty => Kind::Make,
                crate::documents::Operation::Scan | crate::documents::Operation::Commit { .. } => Kind::Commit,
                crate::documents::Operation::Push { .. } => Kind::Push,
            },
            Op::Keep { .. } => Kind::Keep,
            Op::Reset { .. } => Kind::Reset,
            Op::Reds { .. } => Kind::Reds,
            Op::Store { .. } => Kind::Store,
            Op::Make { .. } => Kind::Make,
            Op::Look { .. } => Kind::Look,
            Op::Clone { .. } => Kind::Clone,
            Op::CopyBase { .. } => Kind::CopyBase,
            Op::Fetch { .. } => Kind::Fetch,
            Op::Counts { .. } => Kind::Counts,
            Op::Point { .. } => Kind::Point,
            Op::Pack { .. } => Kind::Pack,
            Op::Create { .. } => Kind::Create,
            Op::CheckOut { .. } => Kind::CheckOut,
            Op::Replay { .. } => Kind::Replay,
            Op::FinishHook { .. } => Kind::FinishHook,
            Op::Merge { .. } => Kind::Merge,
            Op::Contents { .. } => Kind::Contents,
            Op::IsAncestor { .. } => Kind::IsAncestor,
            Op::Message { .. } | Op::CommitMessages { .. } => Kind::Message,
            Op::Brings { .. } => Kind::Brings,
            Op::DiffPaths { .. } | Op::Tracked { .. } => Kind::DiffPaths,
            Op::Commit { .. } | Op::ProjectHead { .. } | Op::WriteFiles { .. } => Kind::Commit,
            Op::Push { .. } | Op::PushLeased { .. } => Kind::Push,
        }
    }

    /// Whether it reaches the forge, which decides its deadline.
    #[must_use]
    pub fn is_remote(&self) -> bool {
        match self {
            Op::Base { operation, .. } => operation.identity_and_account().is_some(),
            Op::Documents { operation, .. } => match operation.as_ref() {
                crate::documents::Operation::Prepare { .. }
                | crate::documents::Operation::Tip { .. }
                | crate::documents::Operation::Push { .. } => true,
                crate::documents::Operation::Empty
                | crate::documents::Operation::Scan
                | crate::documents::Operation::Commit { .. } => false,
            },
            Op::Store { .. }
            | Op::Fetch { .. }
            | Op::Counts { .. }
            | Op::Create { .. }
            | Op::Push { .. }
            | Op::PushLeased { .. }
            | Op::CheckOut { .. }
            | Op::Replay { .. }
            | Op::Merge { .. }
            | Op::Contents { .. }
            | Op::ProjectHead { .. }
            | Op::WriteFiles { .. } => true,
            Op::Commit { snapshot, .. } => snapshot.is_some(),
            Op::Reds { .. }
            | Op::Reset { .. }
            | Op::Pack { .. }
            | Op::Point { .. }
            | Op::Clone { .. }
            | Op::CopyBase { .. }
            | Op::Look { .. }
            | Op::Message { .. }
            | Op::CommitMessages { .. }
            | Op::Brings { .. }
            | Op::IsAncestor { .. }
            | Op::DiffPaths { .. }
            | Op::FinishHook { .. }
            | Op::Tracked { .. }
            | Op::Keep { .. }
            | Op::Make { .. }
            | Op::ChatFiles { .. } => false,
        }
    }
}

/// Bounded diagnostic output from a failed git invocation: stderr's tail,
/// preceded by the remote's rejection reason when given. The fixed protocol
/// cap bounds every terminal, landing and reply without allocation.
/// The command names the invocation it ended in (`temper/docs/design/protocol/git.md`, section 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PushDiagnostic {
    output: [u8; 512],
    length: u16,
    cut: u64,
    command: Option<&'static [u8]>,
}

impl PushDiagnostic {
    /// The maximum diagnostic tail carried across the protocol boundary.
    pub const CAPACITY: usize = 512;

    /// Keep the latest diagnostic bytes, counting bytes already dropped by io.
    #[must_use]
    pub fn new(output: &[u8], cut: u64) -> Self {
        let length = output.len().min(Self::CAPACITY);
        let dropped = output.len().checked_sub(length).expect("the tail is within the output");
        let mut tail = [0; Self::CAPACITY];
        for (target, source) in tail.iter_mut().zip(output.get(dropped..).expect("the tail is within the output")) {
            *target = *source;
        }
        Self {
            output: tail,
            length: u16::try_from(length).expect("the fixed tail fits in a u16"),
            cut: cut.saturating_add(u64::try_from(dropped).expect("a byte length fits in u64")),
            command: None,
        }
    }

    /// An invocation for which io has no diagnostic output.
    #[must_use]
    pub const fn empty() -> Self {
        Self { output: [0; 512], length: 0, cut: 0, command: None }
    }

    /// Name the invocation it ended in (`temper/docs/design/protocol/git.md`, section 6).
    #[must_use]
    pub const fn named(self, command: &'static [u8]) -> PushDiagnostic {
        Self { command: Some(command), ..self }
    }

    /// The invocation it ended in, or none (`temper/docs/design/protocol/git.md`, section 6).
    #[must_use]
    pub const fn command(&self) -> Option<&'static [u8]> {
        self.command
    }

    /// The retained diagnostic tail.
    #[must_use]
    pub fn output(&self) -> &[u8] {
        self.output.get(..usize::from(self.length)).expect("the constructor seals the tail length")
    }

    /// Bytes preceding the tail, dropped by io or by this value's constructor.
    #[must_use]
    pub const fn cut(&self) -> u64 {
        self.cut
    }
}
