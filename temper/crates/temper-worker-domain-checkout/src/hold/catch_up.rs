//! A landed dependency's catch-up (temper/docs/design/domain/worker/checkouts-push.md, 4):
//! keep the work, move the pin, then merge the landing tip, work first. If the work
//! already contains the tip, cover the unreachable second parent with a one-parent
//! commit if needed. A delivery checks again; an unchecked save may push immediately.
use super::{Asked, Hold, Holding, Message, Push, PushStep, State, To};
use crate::boundary::{Landing, Request, Start};
use crate::git::{Commit, Done, Fault, Into, Op, Place, PushDiagnostic, Want};
use crate::limits::Limits;
use alloc::boxed::Box;
use skein_lib::{Env, Id, Queue};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Step {
    Work { head: Commit, merging: Option<Commit> },
    KeepWork { needs_cover: bool },
    Fetch { needs_cover: bool },
    Compare { needs_cover: bool },
    Merge,
    CommitMerge,
    KeepMerge,
    Cover,
    KeepCovered,
}

pub(super) fn eligible(holding: &Holding, to: &To, repository: u32, parent: Commit) -> bool {
    match to {
        To::Saved => false,
        To::Branches { .. } | To::Unchecked { .. } => match &super::nth(holding, repository).start {
            Start::Merged { heads, .. } => heads.contains(&parent),
            Start::Base { .. }
            | Start::Branch { .. }
            | Start::Replay { .. }
            | Start::Commit { .. }
            | Start::Saved { .. }
            | Start::Merge { .. }
            | Start::Head { .. }
            | Start::Write { .. }
            | Start::PublishWays { .. }
            | Start::Land
            | Start::Prepare { .. } => false,
        },
    }
}

pub(super) fn refused() -> Landing {
    Landing::Explained {
        fault: Fault::Refused,
        diagnostic: PushDiagnostic::new(b"delivery second parent is not reachable from the branch's remote", 0),
    }
}

#[expect(clippy::too_many_arguments, reason = "the snapshot's parents and the push state start catch-up")]
pub(super) fn begin(
    holding: &Holding,
    id: Id<Hold>,
    mut push: Push,
    repository: u32,
    head: Commit,
    merging: Option<Commit>,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    push.last_catch_up = Some(repository);
    run(holding, id, push, repository, Step::Work { head, merging }, env, out)
}

#[expect(clippy::too_many_arguments, reason = "a cell handler takes the push state and terminal")]
#[expect(clippy::too_many_lines, reason = "the catch-up table lists each operation and terminal together")]
pub(super) fn pushed(
    holding: &mut Holding,
    id: Id<Hold>,
    push: Push,
    repository: u32,
    step: Step,
    asked: Asked,
    done: Done,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    match done {
        failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. }) => {
            let landing = super::failed_landing(failure);
            return super::complete_push(holding, id, push, repository, landing, asked, env, out);
        }
        Done::Conflicted { files, .. } => {
            let landing = match step {
                Step::Work { .. } => Landing::Conflicted { files },
                Step::Merge => {
                    let tips = super::tips_mut(holding, repository);
                    tips.merging = tips.landing;
                    Landing::CaughtUpConflict { files }
                }
                Step::KeepWork { .. }
                | Step::Fetch { .. }
                | Step::Compare { .. }
                | Step::CommitMerge
                | Step::KeepMerge
                | Step::Cover
                | Step::KeepCovered => Landing::CaughtUpConflict { files },
            };
            return super::complete_push(holding, id, push, repository, landing, asked, env, out);
        }
        Done::ParentUnreachable { .. } => unreachable!("catch-up commits have no snapshot"),
        Done::DocumentFiles { .. }
        | Done::ChatFiles(_)
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Looked { .. }
        | Done::IsAncestor { .. }
        | Done::Message { .. }
        | Done::CommitMessages { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Brings { .. }
        | Done::Merged
        | Done::Succeeded
        | Done::Fetched { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected => {}
    }
    let next = match step {
        Step::Work { head, merging } => {
            let commit = match done {
                Done::Committed { commit } => commit,
                Done::Unchanged => head,
                Done::DocumentFiles { .. }
                | Done::ChatFiles(_)
                | Done::Base(_)
                | Done::InvalidDocuments(_)
                | Done::Results { .. }
                | Done::Paths { .. }
                | Done::Looked { .. }
                | Done::IsAncestor { .. }
                | Done::Message { .. }
                | Done::CommitMessages { .. }
                | Done::Replayed { .. }
                | Done::FinishHook { .. }
                | Done::Brings { .. }
                | Done::Merged
                | Done::Succeeded
                | Done::Fetched { .. }
                | Done::Exists
                | Done::Rejected
                | Done::Conflicted { .. }
                | Done::Failed { .. }
                | Done::FailedWithOutput { .. }
                | Done::ParentUnreachable { .. } => unreachable!("local commit terminals"),
            };
            let tips = super::tips_mut(holding, repository);
            tips.head = commit;
            tips.merging = None;
            tips.unchecked = false;
            // An unchanged HEAD or a recorded in-progress merge still has the
            // second parent that triggered this catch-up.
            Step::KeepWork { needs_cover: commit == head || merging.is_some() }
        }
        keep @ (Step::KeepWork { .. } | Step::KeepMerge | Step::KeepCovered) => {
            match done {
                Done::Committed { .. } => {}
                Done::DocumentFiles { .. }
                | Done::ChatFiles(_)
                | Done::Base(_)
                | Done::InvalidDocuments(_)
                | Done::Results { .. }
                | Done::Paths { .. }
                | Done::Looked { .. }
                | Done::IsAncestor { .. }
                | Done::Message { .. }
                | Done::CommitMessages { .. }
                | Done::Replayed { .. }
                | Done::FinishHook { .. }
                | Done::Brings { .. }
                | Done::Merged
                | Done::Succeeded
                | Done::Fetched { .. }
                | Done::Unchanged
                | Done::Exists
                | Done::Rejected
                | Done::Conflicted { .. }
                | Done::Failed { .. }
                | Done::FailedWithOutput { .. }
                | Done::ParentUnreachable { .. } => unreachable!("reset terminals"),
            }
            match keep {
                Step::KeepWork { needs_cover } => Step::Fetch { needs_cover },
                Step::KeepMerge => return finished(holding, id, push, repository, true, asked, env, out),
                Step::KeepCovered => return finished(holding, id, push, repository, false, asked, env, out),
                Step::Work { .. }
                | Step::Fetch { .. }
                | Step::Compare { .. }
                | Step::Merge
                | Step::CommitMerge
                | Step::Cover => unreachable!("keep steps reset to their commit"),
            }
        }
        Step::Fetch { needs_cover } => {
            match done {
                Done::Fetched { commit } => {
                    holding.pins.insert(repository, commit).expect("one pin per repository");
                    super::tips_mut(holding, repository).landing = Some(commit);
                }
                Done::DocumentFiles { .. }
                | Done::ChatFiles(_)
                | Done::Base(_)
                | Done::InvalidDocuments(_)
                | Done::Results { .. }
                | Done::Paths { .. }
                | Done::Looked { .. }
                | Done::IsAncestor { .. }
                | Done::Message { .. }
                | Done::CommitMessages { .. }
                | Done::Replayed { .. }
                | Done::FinishHook { .. }
                | Done::Brings { .. }
                | Done::Merged
                | Done::Succeeded
                | Done::Committed { .. }
                | Done::Unchanged
                | Done::Exists
                | Done::Rejected
                | Done::Conflicted { .. }
                | Done::Failed { .. }
                | Done::FailedWithOutput { .. }
                | Done::ParentUnreachable { .. } => unreachable!("fetch terminals"),
            }
            Step::Compare { needs_cover }
        }
        Step::Compare { needs_cover } => match done {
            Done::IsAncestor { contains: true } if needs_cover => Step::Cover,
            Done::IsAncestor { contains: true } => {
                return finished(holding, id, push, repository, false, asked, env, out);
            }
            Done::IsAncestor { contains: false } => Step::Merge,
            Done::DocumentFiles { .. }
            | Done::ChatFiles(_)
            | Done::Base(_)
            | Done::InvalidDocuments(_)
            | Done::Results { .. }
            | Done::Paths { .. }
            | Done::Looked { .. }
            | Done::Message { .. }
            | Done::CommitMessages { .. }
            | Done::Replayed { .. }
            | Done::FinishHook { .. }
            | Done::Brings { .. }
            | Done::Merged
            | Done::Succeeded
            | Done::Fetched { .. }
            | Done::Committed { .. }
            | Done::Unchanged
            | Done::Exists
            | Done::Rejected
            | Done::Conflicted { .. }
            | Done::Failed { .. }
            | Done::FailedWithOutput { .. }
            | Done::ParentUnreachable { .. } => unreachable!("ancestry terminals"),
        },
        Step::Merge => {
            match done {
                Done::Merged => {
                    let tips = super::tips_mut(holding, repository);
                    tips.merging = tips.landing;
                }
                Done::DocumentFiles { .. }
                | Done::ChatFiles(_)
                | Done::Base(_)
                | Done::InvalidDocuments(_)
                | Done::Results { .. }
                | Done::Paths { .. }
                | Done::Looked { .. }
                | Done::IsAncestor { .. }
                | Done::Message { .. }
                | Done::CommitMessages { .. }
                | Done::Replayed { .. }
                | Done::FinishHook { .. }
                | Done::Brings { .. }
                | Done::Succeeded
                | Done::Fetched { .. }
                | Done::Committed { .. }
                | Done::Unchanged
                | Done::Exists
                | Done::Rejected
                | Done::Conflicted { .. }
                | Done::Failed { .. }
                | Done::FailedWithOutput { .. }
                | Done::ParentUnreachable { .. } => unreachable!("merge terminals"),
            }
            Step::CommitMerge
        }
        Step::CommitMerge | Step::Cover => {
            match done {
                Done::Committed { commit } => {
                    let tips = super::tips_mut(holding, repository);
                    tips.head = commit;
                    tips.merging = None;
                }
                Done::DocumentFiles { .. }
                | Done::ChatFiles(_)
                | Done::Base(_)
                | Done::InvalidDocuments(_)
                | Done::Results { .. }
                | Done::Paths { .. }
                | Done::Looked { .. }
                | Done::IsAncestor { .. }
                | Done::Message { .. }
                | Done::CommitMessages { .. }
                | Done::Replayed { .. }
                | Done::FinishHook { .. }
                | Done::Brings { .. }
                | Done::Merged
                | Done::Succeeded
                | Done::Fetched { .. }
                | Done::Unchanged
                | Done::Exists
                | Done::Rejected
                | Done::Conflicted { .. }
                | Done::Failed { .. }
                | Done::FailedWithOutput { .. }
                | Done::ParentUnreachable { .. } => unreachable!("catch-up commit terminals"),
            }
            if step == Step::Cover { Step::KeepCovered } else { Step::KeepMerge }
        }
    };
    if asked != Asked::Nothing {
        return super::end_push(holding, push, asked, out);
    }
    run(holding, id, push, repository, next, env, out)
}

#[expect(clippy::too_many_arguments, reason = "the push completion also tells whether the tip was merged")]
fn finished(
    holding: &mut Holding,
    id: Id<Hold>,
    push: Push,
    repository: u32,
    merged: bool,
    asked: Asked,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    if asked != Asked::Nothing {
        return super::end_push(holding, push, asked, out);
    }
    let tip = super::tips(holding, repository).landing.expect("catch-up fetched the landing pin");
    match push.to {
        To::Branches { .. } => {
            super::complete_push(holding, id, push, repository, Landing::CaughtUp { tip }, asked, env, out)
        }
        To::Unchecked { .. } => {
            super::tips_mut(holding, repository).caught_up = if merged { Some(tip) } else { None };
            super::push_from(holding, id, push, repository, env, out)
        }
        To::Saved => unreachable!("saved work has no snapshot"),
    }
}

fn branch(holding: &Holding, repository: u32) -> Box<[u8]> {
    match &super::nth(holding, repository).start {
        Start::Merged { branch, .. } => branch.clone(),
        Start::Base { .. }
        | Start::Branch { .. }
        | Start::Replay { .. }
        | Start::Commit { .. }
        | Start::Saved { .. }
        | Start::Merge { .. }
        | Start::Head { .. }
        | Start::Write { .. }
        | Start::PublishWays { .. }
        | Start::Land
        | Start::Prepare { .. } => unreachable!("only a merged start catches up"),
    }
}

fn run(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    repository: u32,
    step: Step,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let spec = super::nth(holding, repository);
    let at = super::place(holding.disk, spec);
    let tips = super::tips(holding, repository);
    let op = match step {
        Step::Work { head, merging } => commit_work(at, head, merging, false, &push.message, spec.identity),
        Step::Cover => commit_work(at, tips.head, None, true, &push.message, spec.identity),
        Step::KeepWork { .. } | Step::KeepMerge | Step::KeepCovered => Op::Reset { at, commit: tips.head },
        Step::Fetch { .. } => Op::Fetch {
            at,
            store: super::borrowed(holding, repository).token,
            remote: spec.remote.clone(),
            want: Want::Branch { branch: branch(holding, repository) },
            into: Into::Landing,
            identity: spec.identity,
            account: spec.account,
        },
        Step::Compare { .. } => Op::IsAncestor { at, ancestor: tips.landing.expect("fetched tip"), commit: tips.head },
        Step::Merge => Op::Merge {
            at,
            theirs: tips.landing.expect("fetched tip"),
            trees: None,
            identity: spec.identity,
            account: spec.account,
        },
        Step::CommitMerge => {
            let branch = branch(holding, repository);
            super::commit_merge(
                holding,
                holding.disk,
                repository,
                tips.landing.expect("fetched tip"),
                super::branch_merge_title(&branch),
            )
        }
    };
    super::io(id, op, env, out);
    State::Pushing { push, step: PushStep::CatchUp { repository, step }, asked: Asked::Nothing }
}

fn commit_work(
    at: Place,
    parent: Commit,
    merging: Option<Commit>,
    always: bool,
    message: &Message,
    identity: u32,
) -> Op {
    Op::Commit {
        at,
        parent,
        merging,
        always,
        snapshot: None,
        staged: false,
        title: message.title.clone(),
        body: message.body.clone(),
        identity,
    }
}
