//! Fixed git sequences and the run's disposable view (protocol/git-operations.md, section 1).
use crate::{
    contents,
    invocation::{self, Command, Source},
    output::{self, ReferenceStatus, Status},
    tree_merge,
};
use alloc::boxed::Box;
use skein_lib::bytes;
use temper_worker_domain_checkout::{self as checkout, bases, git};

/// Pack bound (temper/docs/design/protocol/git-operations.md, 1.14).
const PACKS: u32 = 50;

/// The next step after an invocation has settled and closed.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "bounded diagnostics stay inline as in git::Done")]
pub enum Next {
    Run(Command),
    CopyBase,
    CopyViewAside,
    BaseMake,
    BaseCopy {
        by: bases::Copies,
    },
    BaseAlternates {
        format: invocation::Format,
    },
    BasePlace,
    BaseDiscard,
    BaseRetire,
    /// A settled startup copy probe; `Bytes` says why cloning did not work.
    Probed {
        copies: bases::Copies,
        why: Option<Box<[u8]>>,
    },
    ChatFiles,
    ReadDocuments,
    WriteDocuments {
        files: Box<[checkout::documents::File]>,
    },
    Reds {
        directory: Box<[u8]>,
        content: Option<Box<[u8]>>,
        watch: Option<Box<[u8]>>,
        marker: bool,
        rerun: Option<u32>,
    },
    Results {
        directory: Box<[u8]>,
    },
    Snapshot {
        parent: git::Commit,
        merging: Option<git::Commit>,
        check: Option<invocation::MergeParents>,
    },
    Keep,
    Make,
    Look {
        directory: Box<[u8]>,
    },
    Store,
    InstallStore {
        directory: Box<[u8]>,
        done: Box<git::Done>,
    },
    Alternates {
        format: invocation::Format,
    },
    View {
        done: Box<git::Done>,
        retry: bool,
    },
    InitView {
        done: Box<git::Done>,
        format: Option<invocation::Format>,
    },
    RemakeView {
        done: Box<git::Done>,
        format: Option<invocation::Format>,
    },
    Scan {
        files: Box<[Box<[u8]>]>,
        cut: bool,
    },
    WriteMergeHead {
        merging: git::Commit,
        format: invocation::Format,
        conflict: bool,
    },
    End(git::Done),
}
/// The first step depends only on the operation.
#[must_use]
pub fn first(op: &git::Op) -> Next {
    Next::Run(match op {
        git::Op::Base { at, operation } => return crate::base::first(at, operation),
        git::Op::ChatFiles { .. } => return Next::ChatFiles,
        git::Op::Documents { at, operation } => return crate::documents::first(at, operation),
        git::Op::Reds { .. } => return crate::reds::first(op),
        git::Op::Keep { .. } => return Next::Keep,
        git::Op::Make { .. } => return Next::Make,
        git::Op::Store { .. } => return Next::Store,
        git::Op::Look { at, .. } => Command::Origin { directory: invocation::git_dir(at) },
        git::Op::Clone { .. } => Command::Format,
        git::Op::CopyBase { .. } => return Next::CopyBase,
        git::Op::Fetch { at, remote, want, into, .. } => Command::Fetch {
            workspace: at.workspace,
            into: *into,
            remote: remote.clone(),
            source: match want {
                git::Want::Branch { branch } => Source::Branch(branch.clone()),
                git::Want::Commit { commit } => Source::Commit(*commit),
                git::Want::Default => Source::Default,
            },
        },
        git::Op::Counts { at, remote, .. } => Command::FetchCounts { remote: remote.clone(), workspace: at.workspace },
        git::Op::Create { remote, branch, commit, .. } => {
            Command::Create { remote: remote.clone(), branch: branch.clone(), commit: *commit }
        }
        git::Op::Reset { commit, .. } => Command::SnapshotReset { commit: *commit },
        git::Op::Pack { store, .. } => Command::CountObjects { store: *store },
        git::Op::Point { into, commit, .. } => Command::UpdateRef { into: *into, commit: *commit },
        git::Op::CheckOut { commit, .. } => Command::CheckOut { commit: *commit },
        git::Op::Replay { .. } => Command::Copy(crate::copies::Command::Quit),
        git::Op::FinishHook { commit, .. } => Command::Copy(crate::copies::Command::HookDirectory { commit: *commit }),
        git::Op::Brings { head, upstream, .. } => Command::MergeBases { head: *head, upstream: *upstream },
        git::Op::IsAncestor { ancestor, commit, .. } => Command::IsAncestor { expected: *ancestor, commit: *commit },
        git::Op::Message { commit, .. } => Command::ReadMessage { commit: *commit },
        git::Op::CommitMessages { pin, commit, .. } => {
            Command::History(crate::history::Step::Base { pin: *pin, commit: *commit })
        }
        git::Op::DiffPaths { before, after, .. } => Command::DiffPaths { before: *before, after: *after },
        git::Op::Tracked { commit, .. } => Command::Tracked { commit: *commit, staged: None },
        git::Op::PushLeased { remote, commit, branch, expected, .. } => {
            Command::Push { remote: remote.clone(), commit: *commit, branch: branch.clone(), expected: Some(*expected) }
        }
        git::Op::Merge { theirs, trees: None, .. } => Command::Merge { theirs: *theirs },
        git::Op::Merge { trees: Some(_), .. } => Command::TreeMerge(tree_merge::Step::Head),
        git::Op::Contents { theirs, .. } => Command::Contents(contents::Step::Bases { theirs: *theirs }),
        git::Op::ProjectHead { base, .. } => Command::Project(crate::projection::Step::Base { commit: *base }),
        git::Op::WriteFiles { request, .. } => crate::overlay::first(request),
        git::Op::Commit { snapshot: Some(_), .. } => Command::SnapshotHead,
        git::Op::Commit { staged: true, .. } => Command::Staged(crate::staged::Step::Unmerged),
        git::Op::Commit { merging, snapshot: None, .. } => {
            if merging.is_some() {
                Command::Unmerged
            } else {
                Command::Add
            }
        }
        git::Op::Push { remote, commit, branch, expected, rewind, .. } => match (rewind, expected) {
            (true, None) => return Next::End(git::Done::Rejected),
            (false, Some(expected)) => Command::IsAncestor { expected: *expected, commit: *commit },
            (true, Some(_)) | (false, None) => {
                Command::Push { remote: remote.clone(), commit: *commit, branch: branch.clone(), expected: *expected }
            }
        },
    })
}
/// Fault and diagnostic from the invocation that failed.
#[must_use]
pub fn failed(fault: git::Fault, tail: &[u8], cut: u64) -> Next {
    Next::End(git::Done::FailedWithOutput { fault, diagnostic: git::PushDiagnostic::new(tail, cut) })
}
/// Decide by exit status and stdout first, otherwise by the failure tail.
#[must_use]
#[expect(clippy::too_many_lines, reason = "the invocation terminal table handles every operation together")]
pub fn after(
    op: &git::Op,
    ran: &Command,
    code: u8,
    stdout: &[u8],
    tail: &[u8],
    cut: u64,
    checkout: &checkout::Limits,
) -> Next {
    if let Command::Reds(check) = ran {
        return crate::reds::after(op, check, code, stdout);
    }
    if let Command::SnapshotCheck(check @ invocation::SnapshotCheck::Drops { .. }) = ran
        && code == 0
    {
        return match crate::snapshot::drops(op, *check, stdout, false, checkout) {
            Some(next) => next,
            None => failed(git::Fault::Broken, tail, cut),
        };
    }
    if let Some(next) = crate::snapshot::after(op, ran, code, stdout) {
        return next;
    }
    if let Some(next) = crate::copies::after(op, ran, code, stdout) {
        return next;
    }
    match ran {
        Command::Base(invocation::BaseCommand::Workspace(step)) => {
            return crate::workspace_copy::after(step, code, tail, cut);
        }
        Command::Base(command) => return crate::base::after(command, code, stdout, tail, cut, checkout),
        Command::Documents(step) => return crate::documents::after(op, step, code, stdout, tail, cut),
        Command::History(step) => return crate::history::after(step, code, stdout, tail, cut),
        Command::Project(step) => return crate::projection::after(op, step, code, stdout, tail, cut),
        Command::Overlay(step) => return crate::overlay::after(op, step, code, stdout, tail, cut),
        Command::Contents(step) => return contents::after(step, code, stdout, tail, cut),
        Command::TreeMerge(step) => return tree_merge::after(op, *step, code, stdout, tail, cut),
        Command::CountObjects { store } => {
            if code == 0
                && let Some(packs) = output::packs(stdout)
            {
                return if packs > PACKS { Next::Run(Command::Repack { store: *store }) } else { packed(*store) };
            }
        }
        Command::Repack { store } => {
            if code == 0 {
                return packed(*store);
            }
        }
        Command::Reds(_) => unreachable!("reds handled above"),
        Command::ReadMessage { .. } => {
            if code == 0
                && let Some(message) = output::commit_message(stdout)
            {
                return Next::End(git::Done::Message { message: Some(Box::from(message)) });
            }
            return failed(git::Fault::Broken, tail, cut);
        }
        Command::MergeBases { .. } => return merge_bases(op, code, stdout, tail, cut),
        Command::BringsList { .. } => {
            if code == 0 && (stdout.is_empty() || id(stdout).is_some()) {
                return Next::End(git::Done::Brings { brings: !stdout.is_empty() });
            }
            return failed(git::Fault::Broken, tail, cut);
        }
        Command::Origin { .. } => match op {
            git::Op::Look { at, remote, .. } => match code {
                0 => {
                    return Next::End(git::Done::Looked { holds: stdout.strip_suffix(b"\n") == Some(remote.as_ref()) });
                }
                1 => return Next::End(git::Done::Looked { holds: false }),
                128 => return Next::Look { directory: invocation::place(at) },
                _ => {}
            },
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
            | git::Op::Commit { .. }
            | git::Op::ProjectHead { .. }
            | git::Op::WriteFiles { .. }
            | git::Op::Push { .. }
            | git::Op::ChatFiles { .. }
            | git::Op::Base { .. }
            | git::Op::Documents { .. }
            | git::Op::PushLeased { .. } => unreachable!("origin is a look's invocation"),
        },
        Command::Format if code == 0 => {
            let format = format(stdout);
            if let Some(format) = format {
                if let git::Op::Base { at, .. } = op {
                    return Next::Run(Command::Clone {
                        directory: crate::files::bases::git_dir(at.base),
                        format,
                        bare: true,
                    });
                }
                let (git::Op::Clone { at, .. } | git::Op::CopyBase { at, .. } | git::Op::Look { at, .. }) = op else {
                    unreachable!("format belongs to a worker's directory being made")
                };
                return Next::Run(Command::Clone { directory: invocation::git_dir(at), format, bare: true });
            }
        }
        Command::Store { directory, .. } => {
            let done = if code == 0 {
                git::Done::Succeeded
            } else {
                git::Done::FailedWithOutput {
                    fault: output::classify(tail, git::Kind::Store),
                    diagnostic: git::PushDiagnostic::new(tail, cut),
                }
            };
            return Next::InstallStore { directory: directory.clone(), done: Box::new(done) };
        }
        Command::Clone { format, .. } if code == 0 => {
            return if let git::Op::Base { .. } = op {
                Next::BaseAlternates { format: *format }
            } else if let git::Op::CopyBase { at, store, by, .. } = op {
                crate::workspace_copy::run(invocation::WorkspaceCopy::Objects {
                    store: *store,
                    by: *by,
                    directory: invocation::git_dir(at),
                    format: *format,
                })
            } else {
                Next::Alternates { format: *format }
            };
        }
        Command::Remote { format, .. } if code == 0 => {
            if let git::Op::Look { .. } = op {
                return Next::End(git::Done::Looked { holds: true });
            }
            if let git::Op::CopyBase { head, .. } = op {
                return crate::workspace_copy::run(invocation::WorkspaceCopy::Head { head: *head, format: *format });
            }
            return Next::RemakeView { done: Box::new(git::Done::Succeeded), format: Some(*format) };
        }
        Command::Clean | Command::DeleteCounts if code == 0 => return Next::End(git::Done::Succeeded),
        Command::Fetch { into, workspace, .. } if code == 0 => {
            if let Some(commit) = output::fetched(stdout, &invocation::store_reference(*workspace, *into)) {
                return Next::Run(Command::UpdateRef { into: *into, commit });
            }
        }
        Command::FetchCounts { workspace, .. } => {
            return if code == 0 {
                match output::fetched(stdout, &invocation::counts_store_reference(*workspace)) {
                    Some(commit) => Next::Run(Command::UpdateCounts { commit }),
                    None => failed(git::Fault::Broken, tail, cut),
                }
            } else {
                match output::counts_failure(tail, cut) {
                    Ok(()) => Next::Run(Command::DeleteCounts),
                    Err(fault) => failed(fault, tail, cut),
                }
            };
        }
        Command::UpdateCounts { commit } if code == 0 => return Next::End(git::Done::Fetched { commit: *commit }),
        Command::UpdateRef { commit, .. } if code == 0 => {
            if let git::Op::Base { .. } = op {
                return Next::Run(Command::Base(invocation::BaseCommand::CheckOut { head: *commit }));
            }
            return Next::End(if op.kind() == git::Kind::Point {
                git::Done::Succeeded
            } else {
                git::Done::Fetched { commit: *commit }
            });
        }
        Command::Create { branch, .. } => {
            if let Some(next) = pushed(stdout, branch, true, false, tail, cut) {
                return next;
            }
        }
        Command::Push { branch, .. } => {
            if let git::Op::PushLeased { expected, commit, .. } = op {
                return leased(stdout, branch, expected == commit, code, tail, cut);
            }
            if let Some(next) = pushed(stdout, branch, false, is_rewind(op), tail, cut) {
                return next;
            }
        }
        Command::CheckOut { .. } if code == 0 => return checked_out(op),
        Command::Merge { theirs } => match code {
            0 => return Next::End(git::Done::Merged),
            1 => return Next::Run(Command::MergeHistory { theirs: *theirs }),
            _ => {}
        },
        Command::Tracked { commit, staged } if code == 0 => {
            let Some(paths) = output::conflict_paths(stdout, checkout) else {
                return failed(git::Fault::Broken, b"tracked paths exceed the path bound", 0);
            };
            if !stdout.is_empty() && paths.is_empty() {
                return failed(git::Fault::Broken, b"no room to name changed tracked paths", 0);
            }
            return match staged {
                None => Next::Run(Command::Tracked { commit: *commit, staged: Some(paths) }),
                Some(staged) => Next::End(git::Done::paths(tracked_paths(staged, paths, checkout.conflicts))),
            };
        }
        Command::DiffPaths { .. } | Command::GoalTree { .. } if code == 0 => {
            let mut stream = crate::tree_paths::Stream::for_command(ran, op, checkout.path_bytes)
                .expect("a tree comparison invocation");
            stream.feed(stdout);
            if let Some(next) = stream.finish() {
                return next;
            }
        }
        Command::MergeHistory { .. } | Command::UpdateIndex { .. } if code == 0 => return Next::Run(Command::Unmerged),
        Command::Staged(step) => {
            if let Some(next) = crate::staged::after(op, step, code, stdout) {
                return next;
            }
        }
        Command::Unmerged if code == 0 => {
            if let Some(next) = unmerged(op, stdout, checkout) {
                return next;
            }
        }
        Command::Add if code == 0 => match op {
            git::Op::Commit { parent, merging, always, .. } => {
                return Next::Run(if merging.is_some() || *always {
                    Command::WriteTree
                } else {
                    Command::DiffIndex { parent: *parent }
                });
            }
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
            | git::Op::Replay { .. }
            | git::Op::FinishHook { .. }
            | git::Op::Look { .. }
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
            | git::Op::PushLeased { .. } => {}
        },
        Command::DiffIndex { parent } => match code {
            0 => {
                return Next::End(if crate::snapshot::enabled(op) {
                    git::Done::Committed { commit: *parent }
                } else {
                    git::Done::Unchanged
                });
            }
            1 => return Next::Run(Command::WriteTree),
            _ => {}
        },
        Command::WriteTree if code == 0 => {
            if let Some(command) = commit_tree(op, stdout) {
                return Next::Run(command);
            }
        }
        Command::CommitTree { .. } if code == 0 => {
            if let Some(commit) = id(stdout) {
                return if crate::snapshot::enabled(op) {
                    Next::Run(Command::SnapshotReset { commit })
                } else if let git::Op::ProjectHead { .. } = op {
                    // Projection does not check out the tree, so its blobs can still be missing.
                    Next::Run(Command::Contents(contents::Step::Missing {
                        roots: contents::Roots::Projected(commit),
                        previous: None,
                    }))
                } else {
                    Next::End(git::Done::Committed { commit })
                };
            }
        }
        Command::IsAncestor { .. } => match op {
            git::Op::IsAncestor { .. } => {
                if code <= 1 {
                    return Next::End(git::Done::IsAncestor { contains: code == 0 });
                }
                return failed(git::Fault::Broken, tail, cut);
            }
            git::Op::Push { remote, commit, branch, expected, .. } => match code {
                1 => return Next::End(git::Done::Rejected),
                0 => {
                    return Next::Run(Command::Push {
                        remote: remote.clone(),
                        commit: *commit,
                        branch: branch.clone(),
                        expected: *expected,
                    });
                }
                _ => {}
            },
            git::Op::Brings { .. }
            | git::Op::Message { .. }
            | git::Op::CommitMessages { .. }
            | git::Op::DiffPaths { .. }
            | git::Op::Tracked { .. }
            | git::Op::Look { .. }
            | git::Op::Store { .. }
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
            | git::Op::Commit { .. }
            | git::Op::ProjectHead { .. }
            | git::Op::WriteFiles { .. }
            | git::Op::ChatFiles { .. }
            | git::Op::Base { .. }
            | git::Op::Documents { .. }
            | git::Op::PushLeased { .. } => {}
        },
        Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotFetch { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Version
        | Command::Format
        | Command::Clone { .. }
        | Command::Remote { .. }
        | Command::UpdateRef { .. }
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::Fetch { .. }
        | Command::CheckOut { .. }
        | Command::Copy(..)
        | Command::Clean
        | Command::MergeHistory { .. }
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::Tracked { .. }
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::WriteTree
        | Command::CommitTree { .. } => {}
    }
    let fault = if code == 0 || !remote(ran) { git::Fault::Broken } else { output::classify(tail, op.kind()) };
    failed(fault, tail, cut)
}
fn packed(store: Option<skein_lib::Token>) -> Next {
    match store {
        Some(_) => Next::Run(Command::CountObjects { store: None }),
        None => Next::End(git::Done::Succeeded),
    }
}
pub(crate) fn id(stdout: &[u8]) -> Option<git::Commit> {
    invocation::object(stdout.strip_suffix(b"\n")?)
}
fn is_rewind(op: &git::Op) -> bool {
    if let git::Op::Push { rewind, expected, .. } = op { *rewind && expected.is_some() } else { false }
}
fn pushed(stdout: &[u8], branch: &[u8], create: bool, rewind: bool, tail: &[u8], cut: u64) -> Option<Next> {
    let status = output::branch_status(stdout, branch)?;
    if let Some(next) = remote_rejected(status, stdout, tail, cut) {
        return Some(next);
    }
    let done = match status.kind {
        Status::NewBranch => git::Done::Succeeded,
        Status::UpToDate => {
            if create {
                git::Done::Exists
            } else {
                git::Done::Succeeded
            }
        }
        Status::StaleInfo => {
            if create {
                git::Done::Exists
            } else {
                git::Done::Rejected
            }
        }
        Status::FastForward if !create => git::Done::Succeeded,
        Status::ForcedUpdate if rewind => git::Done::Succeeded,
        Status::NonFastForward | Status::FetchFirst if !create => git::Done::Rejected,
        Status::FastForward
        | Status::NonFastForward
        | Status::FetchFirst
        | Status::ForcedUpdate
        | Status::Declined
        | Status::Workflows
        | Status::Other => return None,
    };
    Some(Next::End(done))
}
fn leased(stdout: &[u8], branch: &[u8], same: bool, code: u8, tail: &[u8], cut: u64) -> Next {
    let kind = match output::branch_status(stdout, branch) {
        Some(status) => {
            if let Some(next) = remote_rejected(status, stdout, tail, cut) {
                return next;
            }
            Some(status.kind)
        }
        None => None,
    };
    match kind {
        Some(Status::FastForward | Status::ForcedUpdate) if code == 0 => Next::End(git::Done::Succeeded),
        Some(Status::UpToDate) if code == 0 && same => Next::End(git::Done::Succeeded),
        // Git skips checking the lease when the advertised head already equals the pushed commit.
        Some(Status::UpToDate | Status::StaleInfo) => Next::End(git::Done::Rejected),
        Some(
            Status::FastForward
            | Status::ForcedUpdate
            | Status::NewBranch
            | Status::NonFastForward
            | Status::FetchFirst
            | Status::Declined
            | Status::Workflows
            | Status::Other,
        )
        | None => {
            let fault = if code == 0 { git::Fault::Broken } else { output::classify(tail, git::Kind::Push) };
            failed(fault, tail, cut)
        }
    }
}

fn tracked_paths(staged: &[Box<[u8]>], work: Box<[Box<[u8]>]>, most: u32) -> Box<[Box<[u8]>]> {
    let mut files = skein_lib::List::with_capacity(most);
    for path in staged {
        files.push(path.clone()).expect("bounded staged list");
    }
    for path in work {
        if files.len() >= most {
            break;
        }
        if !files.as_slice().contains(&path) {
            files.push(path).expect("room for another tracked path");
        }
    }
    files.into_boxed()
}

// Remote reasons lead the diagnostic; retain the end of stderr in the remaining room.
pub(crate) fn remote_rejected(status: ReferenceStatus, stdout: &[u8], tail: &[u8], cut: u64) -> Option<Next> {
    let span = status.rejection?;
    let reason = stdout.get(span.start..span.end)?;
    let fault = match status.kind {
        Status::Workflows => git::Fault::Workflows,
        Status::Declined => git::Fault::Refused,
        Status::Other => output::classify(tail, git::Kind::Push),
        Status::FastForward
        | Status::ForcedUpdate
        | Status::NewBranch
        | Status::UpToDate
        | Status::NonFastForward
        | Status::FetchFirst
        | Status::StaleInfo => unreachable!("only remote rejections carry a reason span"),
    };
    let kept = reason.len().min(git::PushDiagnostic::CAPACITY);
    let room = git::PushDiagnostic::CAPACITY.checked_sub(kept).expect("bounded reason");
    let separator = if room == 0 { b"".as_slice() } else { b"\n" };
    let dropped = tail.len().saturating_sub(room.saturating_sub(separator.len()));
    let output = bytes::concat(&[reason.get(..kept)?, separator, tail.get(dropped..)?]);
    let cut = cut.saturating_add(u64::try_from(dropped).expect("a byte length fits in u64"));
    Some(failed(fault, &output, cut))
}

fn unmerged(op: &git::Op, stdout: &[u8], checkout: &checkout::Limits) -> Option<Next> {
    if let git::Op::Replay { .. } = op {
        return Some(Next::Run(Command::Copy(crate::copies::conflict_prefix(stdout, checkout))));
    }
    let files = output::conflict_paths(stdout, checkout)?;
    let mut kept = 0_usize;
    for file in &files {
        kept = kept.checked_add(file.len())?.checked_add(1)?;
    }
    let cut = kept != stdout.len();
    match op {
        git::Op::Merge { .. } => {
            if files.is_empty() {
                return None;
            }
            let mut listing = output::ConflictListing::new();
            listing.feed(stdout);
            Some(Next::End(git::Done::Conflicted {
                cut,
                files,
                count: listing.count,
                merge_hook_conflicted: listing.hook_conflicted,
            }))
        }
        git::Op::Commit { staged, .. } => {
            if files.is_empty() {
                return if cut {
                    None
                } else if *staged {
                    Some(Next::Run(Command::Staged(crate::staged::Step::WriteTree)))
                } else {
                    Some(Next::Run(Command::Add))
                };
            }
            Some(Next::Scan { files, cut })
        }
        git::Op::Contents { .. }
        | git::Op::Store { .. }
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
        | git::Op::Replay { .. }
        | git::Op::FinishHook { .. }
        | git::Op::Look { .. }
        | git::Op::DiffPaths { .. }
        | git::Op::Tracked { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::Brings { .. }
        | git::Op::IsAncestor { .. }
        | git::Op::ProjectHead { .. }
        | git::Op::WriteFiles { .. }
        | git::Op::Push { .. }
        | git::Op::ChatFiles { .. }
        | git::Op::Base { .. }
        | git::Op::Documents { .. }
        | git::Op::PushLeased { .. } => None,
    }
}
fn commit_tree(op: &git::Op, stdout: &[u8]) -> Option<Command> {
    let tree = id(stdout)?;
    match op {
        git::Op::Commit { parent, merging, .. } => {
            Some(Command::CommitTree { tree, parent: *parent, merging: *merging })
        }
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
        | git::Op::Replay { .. }
        | git::Op::FinishHook { .. }
        | git::Op::Look { .. }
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
        | git::Op::PushLeased { .. } => None,
    }
}

fn checked_out(op: &git::Op) -> Next {
    let git::Op::CheckOut { clean, keep_ignored, copied_index, .. } = op else { unreachable!("checkout invocation") };
    assert!(!*copied_index || (*clean && *keep_ignored), "the copied checkout cleans and keeps ignored files");
    if !*clean {
        Next::End(git::Done::Succeeded)
    } else if *keep_ignored {
        Next::Run(Command::Copy(crate::copies::Command::Clean))
    } else {
        Next::Run(Command::Clean)
    }
}

fn remote(command: &Command) -> bool {
    match command {
        Command::Documents(step) => step.remote().is_some(),
        Command::Store { .. }
        | Command::Fetch { .. }
        | Command::FetchCounts { .. }
        | Command::Create { .. }
        | Command::Push { .. }
        | Command::CheckOut { .. }
        | Command::Merge { .. }
        | Command::MergeHistory { .. } => true,
        Command::Copy(command) => command.may_fetch(),
        Command::Base(_)
        | Command::Reds(_)
        | Command::Contents(_)
        | Command::TreeMerge(_)
        | Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
        | Command::Version
        | Command::Origin { .. }
        | Command::Clone { .. }
        | Command::Remote { .. }
        | Command::UpdateRef { .. }
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotFetch { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Clean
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
        | Command::IsAncestor { .. } => false,
    }
}

fn merge_bases(op: &git::Op, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    let git::Op::Brings { base, .. } = op else { unreachable!("merge bases belong to Brings") };
    if code == 1 && stdout.is_empty() {
        return Next::End(git::Done::Brings { brings: false });
    }
    if code == 0 && !stdout.is_empty() {
        let mut bases = skein_lib::List::uncapped();
        for line in stdout.split_inclusive(|byte| *byte == b'\n') {
            let Some(commit) = id(line) else { return failed(git::Fault::Broken, tail, cut) };
            bases.push(commit).expect("bounded stdout");
        }
        return Next::Run(Command::BringsList { bases: bases.into_boxed(), base: *base });
    }
    failed(git::Fault::Broken, tail, cut)
}

fn format(stdout: &[u8]) -> Option<invocation::Format> {
    match stdout {
        b"sha1\n" => Some(invocation::Format::Sha1),
        b"sha256\n" => Some(invocation::Format::Sha256),
        other => {
            let _length = other.len();
            None
        }
    }
}
/// The operations that move the worker's metadata (protocol/git-operations.md, 1.13).
pub(crate) fn view_place(op: &git::Op) -> Option<&git::Place> {
    match op {
        git::Op::Clone { at, .. }
        | git::Op::CopyBase { at, .. }
        | git::Op::Fetch { at, .. }
        | git::Op::Counts { at, .. }
        | git::Op::Point { at, .. }
        | git::Op::CheckOut { at, .. }
        | git::Op::Replay { at, .. }
        | git::Op::FinishHook { at, .. }
        | git::Op::Merge { at, .. }
        | git::Op::Commit { at, .. }
        | git::Op::Reset { at, .. } => Some(at),
        git::Op::Contents { .. }
        | git::Op::Pack { .. }
        | git::Op::Keep { .. }
        | git::Op::Make { .. }
        | git::Op::Store { .. }
        | git::Op::Look { .. }
        | git::Op::Create { .. }
        | git::Op::Push { .. }
        | git::Op::ChatFiles { .. }
        | git::Op::Base { .. }
        | git::Op::Documents { .. }
        | git::Op::PushLeased { .. }
        | git::Op::IsAncestor { .. }
        | git::Op::ProjectHead { .. }
        | git::Op::WriteFiles { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::Brings { .. }
        | git::Op::DiffPaths { .. }
        | git::Op::Tracked { .. }
        | git::Op::Reds { .. } => None,
    }
}
/// Whether the terminal still has a view to write (protocol/git-operations.md, 1.13).
pub(crate) fn views(op: &git::Op, done: &git::Done) -> bool {
    match done {
        git::Done::Failed { .. } | git::Done::FailedWithOutput { .. } => false,
        git::Done::DocumentFiles { .. }
        | git::Done::ChatFiles(_)
        | git::Done::Base(_)
        | git::Done::InvalidDocuments(_)
        | git::Done::Results { .. }
        | git::Done::Paths { .. }
        | git::Done::ParentUnreachable { .. }
        | git::Done::Looked { .. }
        | git::Done::IsAncestor { .. }
        | git::Done::Message { .. }
        | git::Done::CommitMessages { .. }
        | git::Done::Brings { .. }
        | git::Done::Replayed { .. }
        | git::Done::FinishHook { .. }
        | git::Done::Merged
        | git::Done::Conflicted { .. }
        | git::Done::Succeeded
        | git::Done::Fetched { .. }
        | git::Done::Committed { .. }
        | git::Done::Unchanged
        | git::Done::Exists
        | git::Done::Rejected => {
            if let git::Op::Base { operation, .. } = op {
                crate::base::writes_view(operation)
            } else {
                view_place(op).is_some()
            }
        }
    }
}
/// Append the view once, only to a nonfailed terminal (protocol/git-operations.md, 1.13).
#[must_use]
pub(crate) fn ending(op: &git::Op, done: git::Done) -> Next {
    if views(op, &done) { Next::View { done: Box::new(done), retry: false } } else { Next::End(done) }
}

/// The tree named by the view's non-bare init invocation (protocol/git-bases.md, 1).
pub(crate) fn view_tree(op: &git::Op) -> Box<[u8]> {
    if let git::Op::Base { at, .. } = op {
        crate::files::bases::tree(at.base)
    } else {
        invocation::place(view_place(op).expect("view place"))
    }
}

/// Reuse git's format and init commands while retaining the operation's terminal.
pub(crate) fn after_view(
    op: &git::Op,
    command: &Command,
    done: &git::Done,
    code: u8,
    stdout: &[u8],
    tail: &[u8],
    cut: u64,
) -> Next {
    match command {
        Command::Format if code == 0 => {
            if let Some(format) = format(stdout) {
                return Next::Run(Command::Clone { directory: view_tree(op), format, bare: false });
            }
        }
        Command::Clone { .. } if code == 0 => return Next::View { done: Box::new(done.clone()), retry: true },
        Command::Base(_)
        | Command::Reds(_)
        | Command::Contents(_)
        | Command::TreeMerge(_)
        | Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotFetch { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Documents(_)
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
        | Command::Push { .. } => {}
    }
    failed(git::Fault::Broken, tail, cut)
}
