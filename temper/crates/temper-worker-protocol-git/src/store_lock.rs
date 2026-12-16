//! A store fetch shares its lock; Pack's store part holds it alone
//! (temper/docs/design/protocol/git-operations.md, 1.14, A store's lock).
use crate::invocation::{BaseCommand, Command};
use skein_lib::Token;
use temper_worker_domain_checkout::git;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Access {
    pub store: Token,
    pub shared: bool,
}
impl Access {
    pub fn conflicts(self, other: Access) -> bool {
        self.store == other.store && !(self.shared && other.shared)
    }
    /// Only store invocations retain an access; a repository invocation releases it.
    pub fn for_command(op: &git::Op, command: &Command) -> Option<Access> {
        match command {
            Command::Base(BaseCommand::Fetch { .. } | BaseCommand::Hook { .. }) => {
                let git::Op::Base { at, .. } = op else { unreachable!("base look's store") };
                Some(Access { store: at.base, shared: true })
            }
            Command::Documents(_) => {
                let git::Op::Documents { at, .. } = op else { unreachable!("documents store") };
                Some(Access { store: at.store, shared: true })
            }
            Command::CountObjects { store: Some(store) } | Command::Repack { store: Some(store) } => {
                Some(Access { store: *store, shared: false })
            }
            Command::Fetch { .. } | Command::FetchCounts { .. } => match op {
                git::Op::Fetch { store, .. } | git::Op::Counts { store, .. } => {
                    Some(Access { store: *store, shared: true })
                }
                git::Op::Pack { .. }
                | git::Op::Reset { .. }
                | git::Op::Reds { .. }
                | git::Op::Keep { .. }
                | git::Op::Make { .. }
                | git::Op::Store { .. }
                | git::Op::Look { .. }
                | git::Op::Clone { .. }
                | git::Op::CopyBase { .. }
                | git::Op::Point { .. }
                | git::Op::Create { .. }
                | git::Op::CheckOut { .. }
                | git::Op::Replay { .. }
                | git::Op::FinishHook { .. }
                | git::Op::IsAncestor { .. }
                | git::Op::Message { .. }
                | git::Op::CommitMessages { .. }
                | git::Op::Brings { .. }
                | git::Op::DiffPaths { .. }
                | git::Op::Contents { .. }
                | git::Op::Tracked { .. }
                | git::Op::Merge { .. }
                | git::Op::ProjectHead { .. }
                | git::Op::WriteFiles { .. }
                | git::Op::Commit { .. }
                | git::Op::Push { .. }
                | git::Op::ChatFiles { .. }
                | git::Op::Base { .. }
                | git::Op::Documents { .. }
                | git::Op::PushLeased { .. } => unreachable!("store fetch belongs to Fetch or Counts"),
            },
            Command::Base(
                BaseCommand::CheckOut { .. }
                | BaseCommand::Refresh { .. }
                | BaseCommand::Diff { .. }
                | BaseCommand::Copy { .. }
                | BaseCommand::Workspace(_)
                | BaseCommand::Probe,
            )
            | Command::CountObjects { store: None }
            | Command::Repack { store: None }
            | Command::Reds(_)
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
            | Command::DiffIndex { .. }
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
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
}
