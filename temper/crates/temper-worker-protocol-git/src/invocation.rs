//! Sized builders for protocol/git.md, section 3, and protocol/git-operations.md, section 1, and protocol/git.md, section 5.
pub use crate::base::Command as BaseCommand;
pub use crate::copies::Command as CopyCommand;
pub use crate::projection::Step as Project;
pub use crate::snapshot::{Check as SnapshotCheck, Parents as MergeParents};
pub use crate::workspace_copy::Command as WorkspaceCopy;
use crate::{Identity, contents, tree_merge};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Token, Writer, base64};
use temper_worker_domain_checkout::git;

// protocol/git-operations.md, 1.7: a hidden log at any depth is never staged.
const HIDDEN_LOG_EXCLUSION: &[u8] = b":(exclude,glob)**/.*.log";

/// Settings precede every command, in this order, each with `-c`.
pub const SETTINGS: [&[u8]; 13] = [
    b"core.hooksPath=/dev/null",
    b"core.fsmonitor=false",
    b"protocol.version=2",
    b"protocol.allow=never",
    b"protocol.https.allow=always",
    b"protocol.http.allow=always",
    b"credential.helper=",
    b"http.sslVerify=true",
    b"gc.auto=0",
    b"maintenance.auto=false",
    b"rerere.enabled=false",
    b"merge.conflictStyle=merge",
    b"submodule.recurse=false",
];

/// One invocation in an operation's fixed sequence.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    Base(BaseCommand),
    Documents(crate::documents::Step),
    Overlay(crate::overlay::Step),
    Project(Project),
    Contents(contents::Step),
    TreeMerge(tree_merge::Step),
    Reds(crate::reds::CheckCommand),
    History(crate::history::Step),
    /// A place in Pack (protocol/git-operations.md, 1.14); None is the repository.
    CountObjects {
        store: Option<Token>,
    },
    Repack {
        store: Option<Token>,
    },
    Format,
    SnapshotHead,
    SnapshotMerge {
        head: git::Commit,
        committed: Option<MergeParents>,
    },
    SnapshotFetch {
        remote: Box<[u8]>,
        head: git::Commit,
        merging: Option<git::Commit>,
        parents: MergeParents,
    },
    SnapshotReachable {
        head: git::Commit,
        merging: Option<git::Commit>,
        parents: MergeParents,
    },
    SnapshotCheck(SnapshotCheck),
    SnapshotReset {
        commit: git::Commit,
    },
    Version,
    Origin {
        directory: Box<[u8]>,
    },
    Clone {
        directory: Box<[u8]>,
        format: Format,
        bare: bool,
    },
    Remote {
        remote: Box<[u8]>,
        format: Format,
    },
    Store {
        directory: Box<[u8]>,
        remote: Box<[u8]>,
    },
    UpdateRef {
        into: git::Into,
        commit: git::Commit,
    },
    Fetch {
        remote: Box<[u8]>,
        source: Source,
        into: git::Into,
        workspace: Token,
    },
    FetchCounts {
        remote: Box<[u8]>,
        workspace: Token,
    },
    UpdateCounts {
        commit: git::Commit,
    },
    DeleteCounts,
    Create {
        remote: Box<[u8]>,
        branch: Box<[u8]>,
        commit: git::Commit,
    },
    CheckOut {
        commit: git::Commit,
    },
    Clean,
    Copy(crate::copies::Command),
    Merge {
        theirs: git::Commit,
    },
    MergeHistory {
        theirs: git::Commit,
    },
    Unmerged,
    Staged(crate::staged::Step),
    UpdateIndex {
        paths: Box<[u8]>,
    },
    Add,
    DiffIndex {
        parent: git::Commit,
    },
    DiffPaths {
        before: git::Commit,
        after: git::Commit,
    },
    GoalTree {
        commit: git::Commit,
    },
    Tracked {
        commit: git::Commit,
        /// None reads the run's staged paths; Some then reads the work tree against the worker's index.
        staged: Option<Box<[Box<[u8]>]>>,
    },
    WriteTree,
    CommitTree {
        tree: git::Commit,
        parent: git::Commit,
        merging: Option<git::Commit>,
    },
    MergeBases {
        head: git::Commit,
        upstream: git::Commit,
    },
    BringsList {
        bases: Box<[git::Commit]>,
        base: git::Commit,
    },
    IsAncestor {
        expected: git::Commit,
        commit: git::Commit,
    },
    ReadMessage {
        commit: git::Commit,
    },
    Push {
        remote: Box<[u8]>,
        commit: git::Commit,
        branch: Box<[u8]>,
        expected: Option<git::Commit>,
    },
}

/// The item's program is carried by every operation except Make.
pub(crate) fn item_program(op: &git::Op) -> Option<&[u8]> {
    match op {
        git::Op::Documents { at, operation } => match operation.as_ref() {
            temper_worker_domain_checkout::documents::Operation::Empty
            | temper_worker_domain_checkout::documents::Operation::Scan => None,
            temper_worker_domain_checkout::documents::Operation::Prepare { .. }
            | temper_worker_domain_checkout::documents::Operation::Tip { .. }
            | temper_worker_domain_checkout::documents::Operation::Commit { .. }
            | temper_worker_domain_checkout::documents::Operation::Push { .. } => at.git.as_deref(),
        },
        git::Op::Base { at, operation } => {
            if crate::base::uses_git(operation) {
                at.git.as_deref()
            } else {
                None
            }
        }
        git::Op::ChatFiles { .. } | git::Op::Keep { .. } | git::Op::Make { .. } => None,
        git::Op::Store { git, .. } => git.as_deref(),
        git::Op::Clone { at, .. }
        | git::Op::CopyBase { at, .. }
        | git::Op::Reds { at, .. }
        | git::Op::Reset { at, .. }
        | git::Op::Pack { at, .. }
        | git::Op::Point { at, .. }
        | git::Op::Fetch { at, .. }
        | git::Op::Counts { at, .. }
        | git::Op::Create { at, .. }
        | git::Op::CheckOut { at, .. }
        | git::Op::Replay { at, .. }
        | git::Op::FinishHook { at, .. }
        | git::Op::Look { at, .. }
        | git::Op::DiffPaths { at, .. }
        | git::Op::Tracked { at, .. }
        | git::Op::Message { at, .. }
        | git::Op::CommitMessages { at, .. }
        | git::Op::Brings { at, .. }
        | git::Op::IsAncestor { at, .. }
        | git::Op::Contents { at, .. }
        | git::Op::Merge { at, .. }
        | git::Op::ProjectHead { at, .. }
        | git::Op::WriteFiles { at, .. }
        | git::Op::Commit { at, .. }
        | git::Op::Push { at, .. }
        | git::Op::PushLeased { at, .. } => at.git.as_deref(),
    }
}

pub(crate) const NO_CP: &[u8] = b"no cp on this machine";

/// The synthetic fatal output uses the URL this invocation would pass git.
pub(crate) fn no_program(op: &git::Op, command: &Command) -> Box<[u8]> {
    if let Command::Base(step) = command
        && step.is_cp()
    {
        return Box::from(NO_CP);
    }
    let remote = if let Command::IsAncestor { .. } = command { ancestry_remote(op) } else { command_remote(command) };
    let prefix = b"fatal: no git on this machine";
    if let Some(remote) = remote {
        let address = remote.strip_prefix(b"https://").or(remote.strip_prefix(b"http://")).unwrap_or(remote);
        let mut end = address.len();
        for (index, byte) in address.iter().enumerate() {
            if *byte == b'/' {
                end = index;
                break;
            }
        }
        let host = address.get(..end).expect("host within URL");
        joined(&[prefix, b" for ", host])
    } else {
        Box::from(prefix.as_slice())
    }
}

fn command_remote(command: &Command) -> Option<&[u8]> {
    match command {
        Command::Documents(step) => step.remote(),
        Command::Base(BaseCommand::Fetch { remote, .. })
        | Command::SnapshotFetch { remote, .. }
        | Command::Remote { remote, .. }
        | Command::Store { remote, .. }
        | Command::Fetch { remote, .. }
        | Command::FetchCounts { remote, .. }
        | Command::Create { remote, .. }
        | Command::Push { remote, .. } => Some(remote.as_ref()),
        Command::Base(
            BaseCommand::Hook { .. }
            | BaseCommand::CheckOut { .. }
            | BaseCommand::Refresh { .. }
            | BaseCommand::Diff { .. }
            | BaseCommand::Copy { .. }
            | BaseCommand::Workspace(_)
            | BaseCommand::Probe,
        )
        | Command::Reds(_)
        | Command::Contents(_)
        | Command::TreeMerge(_)
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Origin { .. }
        | Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
        | Command::Clone { .. }
        | Command::UpdateRef { .. }
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::Version
        | Command::CheckOut { .. }
        | Command::Copy(..)
        | Command::Clean
        | Command::Merge { .. }
        | Command::MergeHistory { .. }
        | Command::Staged(_)
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::Tracked { .. }
        | Command::DiffIndex { .. }
        | Command::WriteTree
        | Command::MergeBases { .. }
        | Command::ReadMessage { .. }
        | Command::History(_)
        | Command::BringsList { .. }
        | Command::Project(_)
        | Command::Overlay(_)
        | Command::IsAncestor { .. }
        | Command::CommitTree { .. } => None,
    }
}

fn ancestry_remote(op: &git::Op) -> Option<&[u8]> {
    match op {
        git::Op::Push { remote, .. } => Some(remote.as_ref()),
        git::Op::Look { .. } | git::Op::DiffPaths { .. } | git::Op::Brings { .. } | git::Op::IsAncestor { .. } => None,
        git::Op::Store { .. }
        | git::Op::Keep { .. }
        | git::Op::Make { .. }
        | git::Op::Clone { .. }
        | git::Op::CopyBase { .. }
        | git::Op::Reds { .. }
        | git::Op::Reset { .. }
        | git::Op::Pack { .. }
        | git::Op::Point { .. }
        | git::Op::Fetch { .. }
        | git::Op::Counts { .. }
        | git::Op::Create { .. }
        | git::Op::CheckOut { .. }
        | git::Op::Contents { .. }
        | git::Op::Replay { .. }
        | git::Op::FinishHook { .. }
        | git::Op::Merge { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::ProjectHead { .. }
        | git::Op::WriteFiles { .. }
        | git::Op::Commit { .. }
        | git::Op::Tracked { .. }
        | git::Op::ChatFiles { .. }
        | git::Op::Base { .. }
        | git::Op::Documents { .. }
        | git::Op::PushLeased { .. } => unreachable!("ancestry is part of a push"),
    }
}

/// The source of a fetch refspec.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Source {
    Branch(Box<[u8]>),
    Commit(git::Commit),
    Default,
}

/// Concatenation measured before allocating, with no growing byte buffer.
pub(crate) fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded input lengths fit usize");
    }
    let mut out = Writer::new(length);
    for part in parts {
        out.put(part).expect("measured parts fit");
    }
    out.finish()
}
pub(crate) fn fetch(out: &mut List<Box<[u8]>>, remote: &[u8], filter: &[u8], source: &[u8], target: &[u8]) {
    let spec = joined(&[b"+", source, b":", target]);
    words(
        out,
        &[
            b"fetch",
            b"--porcelain",
            b"--verbose",
            filter,
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            remote,
            &spec,
        ],
    );
}

fn push(out: &mut List<Box<[u8]>>, bytes: &[u8]) {
    out.push(Box::from(bytes)).expect("fixed vector fits its capacity");
}
pub(crate) fn words(out: &mut List<Box<[u8]>>, bytes: &[&[u8]]) {
    for byte in bytes {
        push(out, byte);
    }
}

/// Git's subcommand as argv names it (temper/docs/design/protocol/git.md, section 6).
pub(crate) const fn word(command: &Command) -> &'static [u8] {
    match command {
        Command::Base(step) => step.word(),
        Command::Documents(step) => step.word(),
        Command::Contents(step) => match step {
            contents::Step::Bases { .. } => b"merge-base",
            contents::Step::Missing { .. } => b"rev-list",
            contents::Step::Fetch { .. } => b"fetch",
        },
        Command::TreeMerge(step) => match step {
            tree_merge::Step::Head => b"rev-parse",
            tree_merge::Step::Types { .. } => b"cat-file",
            tree_merge::Step::Import { .. } => b"pack-objects",
            tree_merge::Step::Connected { .. } => b"rev-list",
            tree_merge::Step::Commit { .. } => b"commit-tree",
            tree_merge::Step::Checkout { .. } => b"checkout",
            tree_merge::Step::Merge { .. } => b"merge",
            tree_merge::Step::Restore { .. } => b"update-ref",
        },
        Command::Reds(check) => match check {
            crate::reds::CheckCommand::Pin | crate::reds::CheckCommand::Merge => b"rev-parse",
            crate::reds::CheckCommand::Base { .. } | crate::reds::CheckCommand::Ancestor { .. } => b"merge-base",
        },
        Command::SnapshotHead | Command::MergeHistory { .. } => b"log",
        Command::SnapshotMerge { .. } | Command::Format => b"rev-parse",
        Command::SnapshotFetch { .. } | Command::Fetch { .. } | Command::FetchCounts { .. } => b"fetch",
        Command::SnapshotReachable { .. } => b"for-each-ref",
        Command::SnapshotCheck(check) => check.word(),
        Command::SnapshotReset { .. } => b"reset",
        Command::CountObjects { .. } => b"count-objects",
        Command::Repack { .. } => b"repack",
        Command::Version => b"version",
        Command::Origin { .. } => b"config",
        Command::Clone { .. } => b"init",
        Command::Remote { .. } => b"remote",
        Command::Store { .. } => b"clone",
        Command::UpdateRef { .. } | Command::UpdateCounts { .. } | Command::DeleteCounts => b"update-ref",
        Command::Create { .. } | Command::Push { .. } => b"push",
        Command::CheckOut { .. } => b"checkout",
        Command::Copy(command) => command.subject(),
        Command::Clean => b"clean",
        Command::Merge { .. } => b"merge",
        Command::DiffPaths { .. } => b"diff-tree",
        Command::GoalTree { .. } => b"ls-tree",
        Command::Tracked { .. } => b"diff",
        Command::Unmerged => b"diff-files",
        Command::Staged(step) => step.word(),
        Command::UpdateIndex { .. } => b"update-index",
        Command::Add => b"add",
        Command::DiffIndex { .. } => b"diff-index",
        Command::WriteTree => b"write-tree",
        Command::CommitTree { .. } => b"commit-tree",
        Command::Project(step) => step.word(),
        Command::Overlay(step) => step.word(),
        Command::MergeBases { .. }
        | Command::IsAncestor { .. }
        | Command::History(crate::history::Step::Base { .. }) => b"merge-base",
        Command::BringsList { .. } | Command::History(crate::history::Step::Range { .. }) => b"rev-list",
        Command::ReadMessage { .. } | Command::History(crate::history::Step::Batch { .. }) => b"cat-file",
    }
}

/// The vector after argv[0], which io supplies from the program's path.
#[must_use]
pub fn arguments(command: &Command) -> Box<[Box<[u8]>]> {
    arguments_at(command, None, None)
}

/// The complete vector for a command in its operation (protocol/git.md, 3).
#[must_use]
pub fn arguments_for(op: &git::Op, command: &Command) -> Box<[Box<[u8]>]> {
    if let Command::Store { .. } | Command::Version | Command::Clone { .. } | Command::Origin { .. } = command {
        return arguments(command);
    }
    if let Command::CountObjects { store: Some(store) } | Command::Repack { store: Some(store) } = command {
        let store = store_dir(*store);
        return arguments_at(command, Some(&store), None);
    }
    let at = match op {
        git::Op::Documents { at, .. } => {
            let store = store_dir(at.store);
            return arguments_at(command, Some(&store), None);
        }
        git::Op::Clone { at, store, .. } | git::Op::CopyBase { at, store, .. } | git::Op::Look { at, store, .. } => {
            if let Command::Format = command {
                let store = store_dir(*store);
                return arguments_at(command, Some(&store), None);
            }
            at
        }
        git::Op::Fetch { at, store, .. } | git::Op::Counts { at, store, .. } => {
            if let Command::Fetch { .. } | Command::FetchCounts { .. } = command {
                let store = store_dir(*store);
                return arguments_at(command, Some(&store), None);
            }
            at
        }
        git::Op::ChatFiles { .. } => unreachable!("chat files do not run git"),
        git::Op::Base { at, .. } => return base_arguments(at.base, command),
        git::Op::Store { .. } | git::Op::Keep { .. } | git::Op::Make { .. } => return arguments(command),
        git::Op::Reds { at, .. }
        | git::Op::Reset { at, .. }
        | git::Op::Pack { at, .. }
        | git::Op::Point { at, .. }
        | git::Op::Create { at, .. }
        | git::Op::CheckOut { at, .. }
        | git::Op::Replay { at, .. }
        | git::Op::FinishHook { at, .. }
        | git::Op::DiffPaths { at, .. }
        | git::Op::Tracked { at, .. }
        | git::Op::Message { at, .. }
        | git::Op::CommitMessages { at, .. }
        | git::Op::Brings { at, .. }
        | git::Op::IsAncestor { at, .. }
        | git::Op::Contents { at, .. }
        | git::Op::Merge { at, .. }
        | git::Op::ProjectHead { at, .. }
        | git::Op::WriteFiles { at, .. }
        | git::Op::Commit { at, .. }
        | git::Op::Push { at, .. }
        | git::Op::PushLeased { at, .. } => at,
    };
    let lazy_blobs =
        if let (git::Op::Push { lazy_blobs, .. }, Command::Push { .. }) = (op, command) { *lazy_blobs } else { false };
    let copied_index = if let git::Op::CheckOut { copied_index, .. } = op { *copied_index } else { false };
    arguments_with_settings(command, Some(&git_dir(at)), Some(&place(at)), lazy_blobs, copied_index)
}

fn base_arguments(base: Token, command: &Command) -> Box<[Box<[u8]>]> {
    use crate::files::bases;
    if let Command::Format | Command::Base(BaseCommand::Fetch { .. } | BaseCommand::Hook { .. }) = command {
        return arguments_at(command, Some(&store_dir(base)), None);
    }
    let git_dir = bases::git_dir(base);
    if let Command::CountObjects { .. } | Command::Repack { .. } | Command::Remote { .. } = command {
        return arguments_at(command, Some(&git_dir), None);
    }
    arguments_at(command, Some(&git_dir), Some(&bases::tree(base)))
}

/// The invocation names its metadata and work tree after all settings (protocol/git.md, 3).
#[must_use]
pub fn arguments_at(command: &Command, git_dir: Option<&[u8]>, work_tree: Option<&[u8]>) -> Box<[Box<[u8]>]> {
    arguments_with_settings(command, git_dir, work_tree, false, false)
}

#[expect(clippy::too_many_lines, reason = "the command table bounds its argv before building it")]
fn arguments_with_settings(
    command: &Command,
    git_dir: Option<&[u8]>,
    work_tree: Option<&[u8]>,
    lazy_blobs: bool,
    copied_index: bool,
) -> Box<[Box<[u8]>]> {
    if let Command::Base(step) = command
        && let Some(args) = step.cp_arguments()
    {
        return args;
    }
    let extra = match command {
        Command::Staged(crate::staged::Step::Scan { files, .. }) => {
            u32::try_from(files.len()).expect("bounded conflict page")
        }
        Command::Copy(crate::copies::Command::Replay { .. }) => 14,
        Command::Contents(contents::Step::Missing { roots, .. }) => {
            u32::try_from(roots.commits().len()).expect("bounded tree roots")
        }
        Command::BringsList { bases, .. } => u32::try_from(bases.len()).expect("bounded merge-base stdout"),
        Command::Base(_)
        | Command::Reds(_)
        | Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotFetch { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Version
        | Command::Origin { .. }
        | Command::Clone { .. }
        | Command::Remote { .. }
        | Command::Store { .. }
        | Command::UpdateRef { .. }
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::Fetch { .. }
        | Command::FetchCounts { .. }
        | Command::Create { .. }
        | Command::CheckOut { .. }
        | Command::Copy(..)
        | Command::Clean
        | Command::Merge { .. }
        | Command::MergeHistory { .. }
        | Command::Staged(
            crate::staged::Step::Unmerged
            | crate::staged::Step::Remove { .. }
            | crate::staged::Step::WriteTree
            | crate::staged::Step::Import { .. },
        )
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::DiffIndex { .. }
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::Tracked { .. }
        | Command::WriteTree
        | Command::Documents(_)
        | Command::Project(_)
        | Command::Overlay(_)
        | Command::CommitTree { .. }
        | Command::MergeBases { .. }
        | Command::ReadMessage { .. }
        | Command::History(_)
        | Command::IsAncestor { .. }
        | Command::Push { .. }
        | Command::TreeMerge(_)
        | Command::Contents(contents::Step::Bases { .. } | contents::Step::Fetch { .. }) => 0,
    };
    let mut out = List::with_capacity(40_u32.checked_add(extra).expect("bounded argv"));
    for setting in SETTINGS {
        words(&mut out, &[b"-c", setting]);
    }
    let reduced = if let Command::Base(BaseCommand::CheckOut { .. }) = command {
        true
    } else if let Command::CheckOut { .. } = command {
        copied_index
    } else {
        false
    };
    if reduced {
        words(&mut out, &[b"-c", b"core.checkStat=minimal", b"-c", b"core.trustctime=false"]);
    }
    let promisor = if let Command::CheckOut { .. }
    | Command::Base(BaseCommand::CheckOut { .. })
    | Command::Copy(crate::copies::Command::Replay { .. } | crate::copies::Command::Abort { .. })
    | Command::Merge { .. }
    | Command::MergeHistory { .. }
    | Command::Repack { .. }
    | Command::Contents(contents::Step::Fetch { .. })
    | Command::TreeMerge(tree_merge::Step::Checkout { .. } | tree_merge::Step::Merge { .. }) = command
    {
        true
    } else {
        lazy_blobs
    };
    if promisor {
        words(&mut out, &[b"-c", b"remote.origin.promisor=true"]);
    }
    if let Some(directory) = git_dir {
        push(&mut out, &joined(&[b"--git-dir=", directory]));
    }
    if let Some(directory) = work_tree {
        push(&mut out, &joined(&[b"--work-tree=", directory]));
    }
    match command {
        Command::Base(step) => step.git_arguments(&mut out),
        Command::Documents(step) => crate::documents::arguments(step, &mut out),
        Command::Contents(step) => contents_arguments(&mut out, step),
        Command::TreeMerge(step) => tree_arguments(&mut out, step, git_dir),
        Command::Staged(step) => crate::staged::arguments(step, git_dir, &mut out),
        Command::Reds(check) => {
            for argument in crate::reds::arguments(check) {
                out.push(argument).expect("check argv");
            }
        }
        Command::SnapshotHead => words(&mut out, &[b"log", b"-1", b"--format=%H %P", b"HEAD", b"--"]),
        Command::SnapshotMerge { .. } => words(&mut out, &[b"rev-parse", b"--verify", b"--quiet", b"MERGE_HEAD"]),
        Command::SnapshotFetch { remote, .. } => words(
            &mut out,
            &[
                b"fetch",
                b"--quiet",
                b"--prune",
                b"--no-tags",
                b"--no-write-fetch-head",
                b"--no-recurse-submodules",
                b"--",
                remote,
                b"+refs/heads/*:refs/temper/delivery/heads/*",
                b"+refs/tags/*:refs/temper/delivery/tags/*",
            ],
        ),
        Command::SnapshotReachable { parents, .. } => words(
            &mut out,
            &[
                b"for-each-ref",
                b"--count=1",
                b"--format=%(objectname)",
                b"--contains",
                &hex(parents.second),
                b"refs/temper/delivery/",
            ],
        ),
        Command::SnapshotReset { commit } => words(&mut out, &[b"reset", b"--mixed", b"-q", &hex(*commit)]),
        Command::Version => push(&mut out, b"version"),
        Command::Origin { directory } => {
            let git_dir = joined(&[b"--git-dir=", directory]);
            words(&mut out, &[&git_dir, b"config", b"--local", b"--get", b"remote.origin.url"]);
        }
        Command::CountObjects { .. } => words(&mut out, &[b"count-objects", b"-v"]),
        Command::Repack { .. } => words(&mut out, &[b"repack", b"-A", b"-d", b"-l", b"-q", b"--no-write-bitmap-index"]),
        Command::Format => words(&mut out, &[b"rev-parse", b"--show-object-format"]),
        Command::Clone { directory, format, bare } => {
            words(&mut out, &[b"init", b"--quiet"]);
            if *bare {
                push(&mut out, b"--bare");
            }
            words(&mut out, &[&joined(&[b"--object-format=", format.name()]), b"--", directory]);
        }
        Command::Remote { remote, .. } => words(&mut out, &[b"remote", b"add", b"origin", b"--", remote]),
        Command::Store { remote, directory } => words(
            &mut out,
            &[
                b"clone",
                b"--bare",
                b"--filter=blob:none",
                b"--single-branch",
                b"--no-tags",
                b"--quiet",
                b"--",
                remote,
                directory,
            ],
        ),
        Command::UpdateRef { into, commit } => words(&mut out, &[b"update-ref", reference(*into), &hex(*commit)]),
        Command::Fetch { remote, source, into, workspace } => {
            let from = match source {
                Source::Branch(branch) => joined(&[b"refs/heads/", branch]),
                Source::Commit(commit) => hex(*commit),
                Source::Default => Box::from(&b"HEAD"[..]),
            };
            fetch(&mut out, remote, b"--filter=blob:none", &from, &store_reference(*workspace, *into));
        }
        Command::FetchCounts { remote, workspace } => {
            fetch(&mut out, remote, b"--no-filter", COUNTS_REF, &counts_store_reference(*workspace));
        }
        Command::UpdateCounts { commit } => words(&mut out, &[b"update-ref", COUNTS_REF, &hex(*commit)]),
        Command::DeleteCounts => words(&mut out, &[b"update-ref", b"-d", COUNTS_REF]),
        Command::Create { remote, branch, commit } => {
            let lease = joined(&[b"--force-with-lease=refs/heads/", branch, b":"]);
            let spec = joined(&[&hex(*commit), b":refs/heads/", branch]);
            words(&mut out, &[b"push", b"--porcelain", &lease, b"--", remote, &spec]);
        }
        Command::CheckOut { commit } => words(&mut out, &[b"checkout", b"--force", b"--detach", &hex(*commit)]),
        Command::Clean => words(&mut out, &[b"clean", b"-ffdxq"]),
        Command::Copy(command) => command.arguments(&mut out),
        Command::Merge { theirs } => words(&mut out, &[b"merge", b"--no-commit", b"--no-ff", b"--", &hex(*theirs)]),
        Command::MergeHistory { theirs } => words(
            &mut out,
            &[
                b"log",
                b"--no-merges",
                b"-M",
                b"--diff-filter=R",
                b"--format=%H",
                &joined(&[b"HEAD...", &hex(*theirs)]),
                b"--",
            ],
        ),
        Command::DiffPaths { before, after } => words(
            &mut out,
            &[
                b"diff-tree",
                b"--no-commit-id",
                b"--name-status",
                b"--no-renames",
                b"-r",
                b"-z",
                &hex(*before),
                &hex(*after),
                b"--",
            ],
        ),
        Command::GoalTree { commit } => {
            words(&mut out, &[b"ls-tree", b"-r", b"-t", b"-l", b"-z", &hex(*commit), b"--", b".goal/"]);
        }
        Command::Tracked { commit, staged } => {
            words(
                &mut out,
                &[
                    b"diff",
                    b"--name-only",
                    b"--no-renames",
                    b"--no-ext-diff",
                    b"--no-textconv",
                    b"--ignore-submodules=none",
                    b"-z",
                ],
            );
            if staged.is_none() {
                push(&mut out, b"--cached");
            }
            words(&mut out, &[&hex(*commit), b"--"]);
        }
        Command::Unmerged => words(&mut out, &[b"diff-files", b"--name-only", b"-z", b"--diff-filter=U"]),
        Command::UpdateIndex { .. } => words(&mut out, &[b"update-index", b"--add", b"--remove", b"-z", b"--stdin"]),
        Command::Add | Command::SnapshotCheck(SnapshotCheck::Stage { .. }) => {
            words(&mut out, &[b"add", b"--all", b"--", b".", HIDDEN_LOG_EXCLUSION]);
        }
        Command::DiffIndex { parent } => {
            words(&mut out, &[b"diff-index", b"--cached", b"--quiet", &hex(*parent), b"--"]);
        }
        Command::WriteTree | Command::SnapshotCheck(SnapshotCheck::Tree { .. }) => push(&mut out, b"write-tree"),
        Command::SnapshotCheck(SnapshotCheck::Read { parents, tree, base }) => {
            words(
                &mut out,
                &[b"read-tree", b"-m", b"-i", b"--aggressive", &hex(*base), &hex(*tree), &hex(parents.second)],
            );
        }
        Command::SnapshotCheck(SnapshotCheck::Drops { tree, .. }) => words(
            &mut out,
            &[
                b"diff-index",
                b"--cached",
                b"-r",
                b"--name-only",
                b"-z",
                b"--no-renames",
                b"--ignore-submodules=none",
                b"--diff-filter=ADMT",
                &hex(*tree),
                b"--",
            ],
        ),
        Command::SnapshotCheck(SnapshotCheck::Changed { head, tree }) => words(
            &mut out,
            &[
                b"diff-tree",
                b"--quiet",
                b"-r",
                b"--no-renames",
                b"--no-ext-diff",
                b"--ignore-submodules=none",
                &hex(*head),
                &hex(*tree),
                b"--",
            ],
        ),
        Command::Project(step) => step.arguments(&mut out),
        Command::Overlay(step) => step.arguments(&mut out),
        Command::CommitTree { tree, parent, merging } => {
            words(&mut out, &[b"commit-tree", &hex(*tree), b"-p", &hex(*parent)]);
            if let Some(merging) = merging {
                words(&mut out, &[b"-p", &hex(*merging)]);
            }
            words(&mut out, &[b"-F", b"-"]);
        }
        Command::MergeBases { head, upstream }
        | Command::SnapshotCheck(SnapshotCheck::Bases {
            parents: MergeParents { first: head, second: upstream },
            ..
        }) => {
            words(&mut out, &[b"merge-base", b"--all", &hex(*head), &hex(*upstream)]);
        }
        Command::BringsList { bases, base } => {
            words(&mut out, &[b"rev-list", b"--max-count=1"]);
            for commit in bases {
                push(&mut out, &hex(*commit));
            }
            words(&mut out, &[&joined(&[b"^", &hex(*base)]), b"--"]);
        }
        Command::IsAncestor { expected, commit } => {
            words(&mut out, &[b"merge-base", b"--is-ancestor", &hex(*expected), &hex(*commit)]);
        }
        Command::ReadMessage { commit } => words(&mut out, &[b"cat-file", b"commit", &hex(*commit)]),
        Command::History(crate::history::Step::Base { pin, commit }) => {
            words(&mut out, &[b"merge-base", &hex(*pin), &hex(*commit)]);
        }
        Command::History(crate::history::Step::Range { base, commit }) => {
            let count = Decimal::of(u64::from(git::MESSAGE_RANGE_COMMITS).saturating_add(1));
            words(
                &mut out,
                &[
                    b"rev-list",
                    &joined(&[b"--max-count=", count.as_bytes()]),
                    &hex(*commit),
                    &joined(&[b"^", &hex(*base)]),
                    b"--",
                ],
            );
        }
        Command::History(crate::history::Step::Batch { .. }) => words(&mut out, &[b"cat-file", crate::history::BATCH]),
        Command::Push { remote, commit, branch, expected } => {
            words(&mut out, &[b"push", b"--porcelain"]);
            if let Some(expected) = expected {
                let lease = joined(&[b"--force-with-lease=refs/heads/", branch, b":", &hex(*expected)]);
                push(&mut out, &lease);
            }
            let spec = joined(&[&hex(*commit), b":refs/heads/", branch]);
            words(&mut out, &[b"--", remote, &spec]);
        }
    }
    out.into_boxed()
}

fn contents_arguments(out: &mut List<Box<[u8]>>, step: &contents::Step) {
    match step {
        contents::Step::Bases { theirs } => words(out, &[b"merge-base", b"--all", b"HEAD", &hex(*theirs)]),
        contents::Step::Missing { roots, .. } => {
            words(out, &[b"rev-list", b"--objects", b"--no-object-names", b"--missing=print"]);
            for root in roots.commits() {
                push(out, &joined(&[&hex(*root), b"^{tree}"]));
            }
            push(out, b"--");
        }
        // Like Git's lazy fetch, ask for objects without advertising commits
        // whose trees can reference the blobs the checkout lacks.
        contents::Step::Fetch { .. } => words(
            out,
            &[
                b"-c",
                b"fetch.negotiationAlgorithm=noop",
                b"fetch",
                b"origin",
                b"--filter=blob:none",
                b"--stdin",
                b"--no-tags",
                b"--no-write-fetch-head",
                b"--no-recurse-submodules",
            ],
        ),
    }
}

fn tree_arguments(out: &mut List<Box<[u8]>>, step: &tree_merge::Step, git_dir: Option<&[u8]>) {
    use tree_merge::{Side, Step};
    match *step {
        Step::Head => words(out, &[b"rev-parse", b"--verify", b"HEAD"]),
        Step::Types { .. } => words(out, &[b"cat-file", b"--batch-check=%(objecttype)"]),
        Step::Import { .. } => pack_local(out, git_dir),
        Step::Connected { trees, .. } => words(
            out,
            &[
                b"rev-list",
                b"--objects",
                b"--quiet",
                b"--missing=error",
                &hex(trees.base),
                &hex(trees.head),
                &hex(trees.theirs),
                b"--",
            ],
        ),
        Step::Commit { tree, side, .. } => {
            words(out, &[b"commit-tree", &hex(tree)]);
            match side {
                Side::Base => words(out, &[b"-m", b"temper merge base tree"]),
                Side::Head { base } => words(out, &[b"-p", &hex(base), b"-m", b"temper merge head tree"]),
                Side::Theirs { base, .. } => words(out, &[b"-p", &hex(base), b"-m", b"temper merge theirs tree"]),
            }
        }
        Step::Checkout { head, .. } => words(out, &[b"checkout", b"--force", b"--detach", &hex(head)]),
        Step::Merge { theirs, .. } => words(out, &[b"merge", b"--no-commit", b"--no-ff", b"--", &hex(theirs)]),
        Step::Restore { .. } => words(out, &[b"update-ref", b"--stdin"]),
    }
}

pub(crate) fn pack_local(out: &mut List<Box<[u8]>>, git_dir: Option<&[u8]>) {
    words(
        out,
        &[
            b"pack-objects",
            b"--quiet",
            b"--revs",
            b"--local",
            b"--no-reuse-object",
            b"--",
            &joined(&[git_dir.expect("tree import names the worker's git directory"), b"/objects/pack/pack"]),
        ],
    );
}

/// These invocations borrow objects, not the run's config or references. A
/// pack goes directly into the worker's objects, so no pack bytes enter io.
fn tree_objects(out: &mut List<Box<[u8]>>, at: &git::Place) {
    let worker = joined(&[&git_dir(at), b"/objects"]);
    let prefix = b"GIT_ALTERNATE_OBJECT_DIRECTORIES=\"";
    let mut size = prefix.len().checked_add(1).expect("environment key and closing quote");
    for byte in &worker {
        size = size.checked_add(if *byte == b'"' || *byte == b'\\' { 2 } else { 1 }).expect("bounded path");
    }
    let mut alternate = Writer::new(size);
    alternate.put(prefix).expect("measured environment");
    for byte in &worker {
        if *byte == b'"' || *byte == b'\\' {
            alternate.put(b"\\").expect("measured escape");
        }
        alternate.put(&[*byte]).expect("measured path");
    }
    alternate.put(b"\"").expect("measured closing quote");
    out.push(alternate.finish()).expect("environment slot");
    push(out, &joined(&[b"GIT_OBJECT_DIRECTORY=", &place(at), b"/.git/objects"]));
}

/// Whole environment; no PATH or inherited variable reaches git.
#[must_use]
pub fn environment(home: &[u8], kind: Option<git::Kind>, identity: Option<&Identity>) -> Box<[Box<[u8]>]> {
    environment_for(home, kind, identity, true, None, None)
}
#[expect(clippy::too_many_lines, reason = "separate local and remote operations share one git environment table")]
pub(crate) fn environment_for(
    home: &[u8],
    kind: Option<git::Kind>,
    identity: Option<&Identity>,
    credentials: bool,
    index: Option<&[u8]>,
    run_objects: Option<&git::Place>,
) -> Box<[Box<[u8]>]> {
    let identity = match kind {
        Some(
            git::Kind::Store
            | git::Kind::Fetch
            | git::Kind::Counts
            | git::Kind::Create
            | git::Kind::Commit
            | git::Kind::Push
            | git::Kind::CheckOut
            | git::Kind::Contents
            | git::Kind::Replay
            | git::Kind::Merge,
        ) => identity,
        None
        | Some(
            git::Kind::Reds
            | git::Kind::Reset
            | git::Kind::Pack
            | git::Kind::Point
            | git::Kind::Clone
            | git::Kind::CopyBase
            | git::Kind::Look
            | git::Kind::FinishHook
            | git::Kind::DiffPaths
            | git::Kind::Message
            | git::Kind::Brings
            | git::Kind::IsAncestor
            | git::Kind::Base
            | git::Kind::Files
            | git::Kind::Keep
            | git::Kind::Make,
        ) => None,
    };
    let mut out = List::with_capacity(17);
    if let Some(at) = run_objects {
        tree_objects(&mut out, at);
    }
    if let Some(index) = index {
        let root = home.strip_suffix(b"/home").expect("worker home beneath its root");
        push(&mut out, &joined(&[b"GIT_INDEX_FILE=", root, b"/", index, b"/temper-scan"]));
    }
    let home = joined(&[b"HOME=", home]);
    words(
        &mut out,
        &[
            &home,
            b"LC_ALL=C",
            b"TZ=UTC",
            b"GIT_CONFIG_NOSYSTEM=1",
            b"GIT_CONFIG_GLOBAL=/dev/null",
            b"GIT_TERMINAL_PROMPT=0",
            b"GIT_ASKPASS=",
        ],
    );
    let (name, email): (&[u8], &[u8]) = match identity {
        Some(value) => (&value.name, &value.email),
        None => (b"temper", b"temper@temper.invalid"),
    };
    let name_variable = joined(&[b"GIT_COMMITTER_NAME=", name]);
    let email_variable = joined(&[b"GIT_COMMITTER_EMAIL=", email]);
    words(&mut out, &[&name_variable, &email_variable]);
    match kind {
        Some(git::Kind::Commit) => {
            let author = joined(&[b"GIT_AUTHOR_NAME=", name]);
            let email = joined(&[b"GIT_AUTHOR_EMAIL=", email]);
            words(&mut out, &[&author, &email]);
        }
        Some(
            git::Kind::Store
            | git::Kind::Fetch
            | git::Kind::Counts
            | git::Kind::Create
            | git::Kind::Push
            | git::Kind::CheckOut
            | git::Kind::Contents
            | git::Kind::Replay
            | git::Kind::Merge,
        ) => {
            if let Some(identity) = identity
                && credentials
            {
                extra_header(&mut out, identity);
            }
        }
        None
        | Some(
            git::Kind::Reds
            | git::Kind::Reset
            | git::Kind::Pack
            | git::Kind::Point
            | git::Kind::Clone
            | git::Kind::CopyBase
            | git::Kind::Look
            | git::Kind::FinishHook
            | git::Kind::DiffPaths
            | git::Kind::Message
            | git::Kind::Brings
            | git::Kind::IsAncestor
            | git::Kind::Base
            | git::Kind::Files
            | git::Kind::Keep
            | git::Kind::Make,
        ) => {}
    }
    out.into_boxed()
}

fn extra_header(out: &mut List<Box<[u8]>>, identity: &Identity) {
    let raw = joined(&[&identity.login, b":", identity.token.expose()]);
    let size = u32::try_from(raw.len()).expect("channel identity length fits u32");
    let size = base64::encoded_len(base64::Alphabet::Standard, size).expect("bounded identity encoding fits u32");
    let mut encoded = Writer::new(skein_lib::usize_of(size));
    base64::encode(base64::Alphabet::Standard, &raw, &mut encoded).expect("measured encoding fits");
    let header = joined(&[b"GIT_CONFIG_VALUE_0=Authorization: Basic ", &encoded.finish()]);
    words(out, &[b"GIT_CONFIG_COUNT=1", b"GIT_CONFIG_KEY_0=http.extraHeader", &header]);
}

/// Title, optional blank line and body, and the final newline.
#[must_use]
pub fn message(title: &[u8], body: &[u8]) -> Box<[u8]> {
    if body.is_empty() { joined(&[title, b"\n"]) } else { joined(&[title, b"\n\n", body, b"\n"]) }
}

/// SHA-1's forty digits, or SHA-256's sixty-four digits.
#[must_use]
pub fn hex(commit: git::Commit) -> Box<[u8]> {
    let raw = commit.raw();
    if raw.get(20..).expect("fixed id") == [0; 12] {
        hex_at(commit, Format::Sha1)
    } else {
        hex_at(commit, Format::Sha256)
    }
}

pub(crate) fn hex_at(commit: git::Commit, width: Format) -> Box<[u8]> {
    let raw = commit.raw();
    let size = width.digits().checked_div(2).expect("two digits per byte");
    let mut out = Writer::new(width.digits());
    for byte in raw.get(..size).expect("fixed id") {
        for digit in [byte >> 4_u32, byte & 15] {
            let byte = if digit < 10 {
                b'0'.checked_add(digit)
            } else {
                b'a'.checked_add(digit.checked_sub(10).expect("hex letter"))
            }
            .expect("hex digit");
            out.put(&[byte]).expect("measured hex fits");
        }
    }
    out.finish()
}

/// Only complete lowercase ids are accepted.
#[must_use]
pub fn object(digits: &[u8]) -> Option<git::Commit> {
    let (id, _) = object_with_format(digits)?;
    Some(id)
}

pub(crate) fn object_with_format(digits: &[u8]) -> Option<(git::Commit, Format)> {
    let width = match digits.len() {
        40 => Format::Sha1,
        64 => Format::Sha256,
        _ => return None,
    };
    let mut raw = [0; 32];
    for (&[high, low], byte) in digits.as_chunks::<2>().0.iter().zip(raw.iter_mut()) {
        *byte = nibble(high)?.checked_mul(16)?.checked_add(nibble(low)?)?;
    }
    Some((git::Commit::new(raw), width))
}
fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => byte.checked_sub(b'0'),
        b'a'..=b'f' => byte.checked_sub(b'a')?.checked_add(10),
        _ => None,
    }
}

/// The spawn's directory, beneath the service's root.
#[must_use]
pub fn place(at: &git::Place) -> Box<[u8]> {
    let workspace = Decimal::of(at.workspace.raw());
    joined(&[b"workspaces/", workspace.as_bytes(), b"/", &at.repository])
}

/// The worker's private metadata directory (protocol/git.md, 2).
#[must_use]
pub fn git_dir(at: &git::Place) -> Box<[u8]> {
    joined(&[b"gitdirs/", Decimal::of(at.workspace.raw()).as_bytes(), b"/", &at.repository])
}

/// A held store's directory beneath the worker root (protocol/git.md, 2).
#[must_use]
pub fn store_dir(store: Token) -> Box<[u8]> {
    joined(&[b"stores/", Decimal::of(store.raw()).as_bytes()])
}

/// The local destination of a fetch (temper/docs/design/protocol/git-operations.md, 1.3).
pub(crate) const fn reference(into: git::Into) -> &'static [u8] {
    match into {
        git::Into::Fetched => b"refs/temper/fetched",
        git::Into::Landing => b"refs/temper/landing",
    }
}

pub(crate) const COUNTS_REF: &[u8] = b"refs/temper/counts";

pub(crate) fn counts_store_reference(workspace: Token) -> Box<[u8]> {
    workspace_reference(workspace, COUNTS_REF)
}

/// Workspace references in a shared store (protocol/git-operations.md, 1.3).
#[must_use]
pub fn store_reference(workspace: Token, into: git::Into) -> Box<[u8]> {
    workspace_reference(workspace, reference(into))
}

pub(crate) fn workspace_reference(workspace: Token, reference: &[u8]) -> Box<[u8]> {
    let name = reference.strip_prefix(b"refs/temper/").expect("fixed reference prefix");
    joined(&[b"refs/temper/", Decimal::of(workspace.raw()).as_bytes(), b"/", name])
}

/// The store and its borrowing repository have one object format (protocol/git-operations.md, 1.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Sha1,
    Sha256,
}
impl Format {
    pub(crate) const fn digits(self) -> usize {
        match self {
            Self::Sha1 => 40,
            Self::Sha256 => 64,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Sha1 => b"sha1",
            Self::Sha256 => b"sha256",
        }
    }
}
