//! A delivery preserves the checkout's ancestry (temper/docs/design/protocol/git-operations.md, 1.7).
use crate::{
    invocation::{self, Command},
    sequence::{self, Next},
};
use skein_lib::bytes;
use temper_worker_domain_checkout as checkout;
use temper_worker_domain_checkout::git;

pub(crate) fn enabled(op: &git::Op) -> bool {
    match op {
        git::Op::Commit { snapshot, .. } => snapshot.is_some(),
        git::Op::Store { .. }
        | git::Op::Keep { .. }
        | git::Op::Make { .. }
        | git::Op::Look { .. }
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
        | git::Op::Replay { .. }
        | git::Op::FinishHook { .. }
        | git::Op::DiffPaths { .. }
        | git::Op::Tracked { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::Brings { .. }
        | git::Op::IsAncestor { .. }
        | git::Op::Contents { .. }
        | git::Op::Merge { .. }
        | git::Op::ProjectHead { .. }
        | git::Op::WriteFiles { .. }
        | git::Op::Push { .. }
        | git::Op::ChatFiles { .. }
        | git::Op::Base { .. }
        | git::Op::Documents { .. }
        | git::Op::PushLeased { .. } => false,
    }
}

fn id(stdout: &[u8]) -> Option<git::Commit> {
    invocation::object(stdout.strip_suffix(b"\n")?)
}

fn refused(message: &[u8]) -> Next {
    sequence::failed(git::Fault::Refused, message, 0)
}

#[expect(clippy::too_many_lines, reason = "the snapshot sequence exhaustively excludes other git commands")]
pub(crate) fn after(op: &git::Op, command: &Command, code: u8, stdout: &[u8]) -> Option<Next> {
    match command {
        Command::SnapshotHead if code == 0 => {
            let line = stdout.strip_suffix(b"\n")?;
            let split = bytes::find(line, b" ")?;
            let head = invocation::object(line.get(..split)?)?;
            let parents = line.get(split.checked_add(1)?..)?;
            let committed = if let Some(split) = bytes::find(parents, b" ") {
                let first = invocation::object(parents.get(..split)?)?;
                let second = parents.get(split.checked_add(1)?..)?;
                if second.contains(&b' ') {
                    return Some(refused(b"delivery supports at most two merge parents"));
                }
                Some(Parents { first, second: invocation::object(second)? })
            } else {
                if !parents.is_empty() {
                    invocation::object(parents)?;
                }
                None
            };
            Some(Next::Run(Command::SnapshotMerge { head, committed }))
        }
        Command::SnapshotMerge { head, committed } if code <= 1 => {
            let (parent, merging, snapshot) = parameters(op);
            let merging = if code == 0 {
                if stdout.strip_suffix(b"\n")?.contains(&b'\n') {
                    return Some(refused(b"delivery supports at most two merge parents"));
                }
                Some(id(stdout)?)
            } else if stdout.is_empty() {
                if head == parent { *merging } else { None }
            } else {
                return None;
            };
            let parents = match merging {
                Some(second) => Some(Parents { first: *head, second }),
                None if snapshot.pushed == Some(*head) => None,
                None => *committed,
            };
            match parents {
                Some(parents) => Some(Next::Run(Command::SnapshotFetch {
                    remote: snapshot.remote.clone(),
                    head: *head,
                    merging,
                    parents,
                })),
                None => Some(Next::Snapshot { parent: *head, merging, check: None }),
            }
        }
        Command::SnapshotFetch { head, merging, parents, .. } if code == 0 => {
            Some(Next::Run(Command::SnapshotReachable { head: *head, merging: *merging, parents: *parents }))
        }
        Command::SnapshotReachable { head, merging, parents } if code == 0 => {
            if stdout.is_empty() {
                Some(Next::End(git::Done::ParentUnreachable { head: *head, merging: *merging, parent: parents.second }))
            } else {
                id(stdout)?;
                Some(Next::Snapshot { parent: *head, merging: *merging, check: Some(*parents) })
            }
        }
        Command::SnapshotCheck(check) => check.after(op, code, stdout),
        Command::SnapshotReset { commit } if code == 0 => Some(Next::End(git::Done::Committed { commit: *commit })),
        Command::Base(_)
        | Command::Reds(_)
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotFetch { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotReset { .. }
        | Command::Documents(_)
        | Command::Version
        | Command::Origin { .. }
        | Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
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
        | Command::Contents(_)
        | Command::TreeMerge(_)
        | Command::Staged(_)
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::Tracked { .. }
        | Command::DiffIndex { .. }
        | Command::WriteTree
        | Command::Project(_)
        | Command::Overlay(_)
        | Command::CommitTree { .. }
        | Command::MergeBases { .. }
        | Command::ReadMessage { .. }
        | Command::History(_)
        | Command::BringsList { .. }
        | Command::IsAncestor { .. }
        | Command::Push { .. } => None,
    }
}

fn parameters(op: &git::Op) -> (&git::Commit, &Option<git::Commit>, &git::Snapshot) {
    match op {
        git::Op::Commit { parent, merging, snapshot: Some(snapshot), .. } => (parent, merging, snapshot),
        git::Op::Commit { snapshot: None, .. }
        | git::Op::Store { .. }
        | git::Op::Keep { .. }
        | git::Op::Make { .. }
        | git::Op::Look { .. }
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
        | git::Op::Replay { .. }
        | git::Op::FinishHook { .. }
        | git::Op::DiffPaths { .. }
        | git::Op::Tracked { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::Brings { .. }
        | git::Op::IsAncestor { .. }
        | git::Op::Contents { .. }
        | git::Op::Merge { .. }
        | git::Op::ProjectHead { .. }
        | git::Op::WriteFiles { .. }
        | git::Op::Push { .. }
        | git::Op::ChatFiles { .. }
        | git::Op::Base { .. }
        | git::Op::Documents { .. }
        | git::Op::PushLeased { .. } => unreachable!("snapshot sequence belongs to a delivery"),
    }
}

/// The ancestry being checked, not necessarily the prospective commit's parents.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parents {
    pub first: git::Commit,
    pub second: git::Commit,
}

/// The proposed tree is staged in the private index, then the index is reused
/// for the trivial three-way merge that identifies changes left at the base.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Check {
    Stage { parents: Parents },
    Tree { parents: Parents },
    Bases { parents: Parents, tree: git::Commit },
    Read { parents: Parents, tree: git::Commit, base: git::Commit },
    Drops { parents: Parents, tree: git::Commit, base: git::Commit },
    Changed { head: git::Commit, tree: git::Commit },
}
impl Check {
    pub(crate) const fn word(self) -> &'static [u8] {
        match self {
            Self::Stage { .. } => b"add",
            Self::Tree { .. } => b"write-tree",
            Self::Bases { .. } => b"merge-base",
            Self::Read { .. } => b"read-tree",
            Self::Drops { .. } => b"diff-index",
            Self::Changed { .. } => b"diff-tree",
        }
    }
    fn after(self, op: &git::Op, code: u8, stdout: &[u8]) -> Option<Next> {
        let next = match self {
            Self::Stage { parents } if code == 0 => Self::Tree { parents },
            Self::Tree { parents } if code == 0 => Self::Bases { parents, tree: id(stdout)? },
            Self::Bases { parents, tree } if code == 0 && !stdout.is_empty() => {
                let end = bytes::find(stdout, b"\n")?;
                let first = end.checked_add(1)?;
                let base = id(stdout.get(..first)?)?;
                let mut rest = stdout.get(first..)?;
                if !rest.is_empty() {
                    while !rest.is_empty() {
                        let end = bytes::find(rest, b"\n")?.checked_add(1)?;
                        id(rest.get(..end)?)?;
                        rest = rest.get(end..)?;
                    }
                    return Some(kept(op, tree));
                }
                Self::Read { parents, tree, base }
            }
            Self::Bases { tree, .. } if code == 1 && stdout.is_empty() => return Some(kept(op, tree)),
            Self::Read { parents, tree, base } if code == 0 => Self::Drops { parents, tree, base },
            Self::Changed { head, .. } if code == 0 => {
                return Some(Next::End(git::Done::Committed { commit: head }));
            }
            Self::Changed { head, tree } if code == 1 => {
                return Some(Next::Run(Command::CommitTree { tree, parent: head, merging: None }));
            }
            Self::Stage { .. }
            | Self::Tree { .. }
            | Self::Bases { .. }
            | Self::Read { .. }
            | Self::Drops { .. }
            | Self::Changed { .. } => return None,
        };
        Some(Next::Run(Command::SnapshotCheck(next)))
    }
}

pub(crate) fn drops(op: &git::Op, check: Check, stdout: &[u8], cut: bool, limits: &checkout::Limits) -> Option<Next> {
    let Check::Drops { parents, tree, base } = check else { unreachable!("a merge's dropped paths") };
    if stdout.is_empty() && !cut {
        return Some(kept(op, tree));
    }
    let paths = crate::output::conflict_paths(stdout, limits)?;
    let path = paths.first()?;
    let more = if cut || path.len().checked_add(1)? != stdout.len() { b", as are others".as_slice() } else { b"" };
    let second = invocation::hex(parents.second);
    let words = invocation::joined(&[
        b"delivery drops what merging ",
        &second,
        b" brings: ",
        path,
        b" is as their merge base ",
        &invocation::hex(base),
        b" has it",
        more,
        b"; take ",
        &second,
        b"'s side of each and deliver again",
    ]);
    Some(refused(&words))
}

fn kept(op: &git::Op, tree: git::Commit) -> Next {
    let git::Op::Commit { parent, merging, always, .. } = op else { unreachable!("snapshot commit") };
    Next::Run(if merging.is_none() && !*always {
        Command::SnapshotCheck(Check::Changed { head: *parent, tree })
    } else {
        Command::CommitTree { tree, parent: *parent, merging: *merging }
    })
}
