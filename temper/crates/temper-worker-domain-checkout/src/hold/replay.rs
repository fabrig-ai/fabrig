//! A copy's replay is the only prepare that may rewind a branch
//! (temper/docs/design/domain/copies/offers.md, 6).
use super::{Fetched, Holding, Next, PrepareStep, borrowed, failure, fetched_push, nth, place};
use crate::git::{Commit, Done, Fault, Into, Op, Want};
use crate::{Conflicts, Failure, Start};
use alloc::boxed::Box;
use skein_lib::bytes::copy_of;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Step {
    Fetch { old: Commit },
    Ancestry { old: Commit },
    Checkout { old: Commit },
    Apply { old: Commit },
    Admit { old: Commit, commit: Commit },
    Push { old: Commit, commit: Commit },
    Verify { commit: Commit },
}

pub(super) fn first(holding: &Holding, repository: u32, old: Commit) -> Next {
    let spec = nth(holding, repository);
    if spec.expected.is_some() && spec.expected != Some(old) {
        Next::Failed(Failure::Transient)
    } else {
        next(repository, Step::Fetch { old })
    }
}

pub(super) fn op(holding: &Holding, repository: u32, step: Step) -> Op {
    let spec = nth(holding, repository);
    let Start::Replay { branch, from, onto } = &spec.start else { unreachable!("replay start") };
    let at = place(holding.disk, spec);
    let identity = spec.identity;
    let account = spec.account;
    match step {
        Step::Admit { .. } => unreachable!("a rewind waits for an engine answer"),
        Step::Fetch { .. } | Step::Verify { .. } => Op::Fetch {
            at,
            store: borrowed(holding, repository).token,
            remote: spec.remote.clone(),
            want: match step {
                Step::Fetch { .. } => Want::Commit { commit: *onto },
                Step::Verify { .. } => Want::Branch { branch: branch.clone() },
                Step::Ancestry { .. }
                | Step::Checkout { .. }
                | Step::Apply { .. }
                | Step::Admit { .. }
                | Step::Push { .. } => unreachable!("fetch steps"),
            },
            into: Into::Fetched,
            identity,
            account,
        },
        Step::Ancestry { old } => Op::IsAncestor { at, ancestor: *from, commit: old },
        Step::Checkout { old } => Op::CheckOut {
            at,
            commit: old,
            clean: true,
            keep_ignored: true,
            copied_index: super::is_copied(holding, repository),
            identity,
            account,
        },
        Step::Apply { .. } => Op::Replay { at, from: *from, onto: *onto, identity, account },
        Step::Push { old, commit } => Op::Push {
            at,
            remote: spec.remote.clone(),
            commit,
            branch: branch.clone(),
            expected: Some(old),
            rewind: true,
            lazy_blobs: false,
            identity,
            account,
        },
    }
}

pub(super) fn after(holding: &mut Holding, repository: u32, step: Step, done: Done) -> Next {
    let spec = nth(holding, repository);
    let Start::Replay { onto, .. } = spec.start else { unreachable!("replay start") };
    match (step, done) {
        (Step::Fetch { old }, Done::Fetched { commit }) => {
            assert_eq!(commit, onto, "an exact fetch returns that commit");
            holding
                .fetched
                .push(Fetched { repository, want: Want::Commit { commit }, commit })
                .expect("prepare observations grow");
            next(repository, Step::Ancestry { old })
        }
        (Step::Ancestry { old }, Done::IsAncestor { contains: true }) => next(repository, Step::Checkout { old }),
        (Step::Checkout { old }, Done::Succeeded) => next(repository, Step::Apply { old }),
        (Step::Apply { old }, Done::Replayed { commit }) => next(repository, Step::Admit { old, commit }),
        (Step::Apply { old }, Done::Conflicted { files, cut, .. }) => {
            holding.replayed.push(Conflicts { repository, files, cut }).expect("one replay per repository");
            finish(holding, repository, old, None)
        }
        (Step::Push { commit, .. }, Done::Succeeded) => finish(holding, repository, commit, Some(onto)),
        (Step::Verify { commit }, Done::Fetched { commit: found }) if found == commit => {
            finish(holding, repository, commit, Some(onto))
        }
        (
            Step::Push { commit, .. },
            Done::Failed { fault: Fault::Broken | Fault::Unreachable | Fault::TimedOut }
            | Done::FailedWithOutput { fault: Fault::Broken | Fault::Unreachable | Fault::TimedOut, .. },
        ) => next(repository, Step::Verify { commit }),
        (_, Done::Failed { fault } | Done::FailedWithOutput { fault, .. }) => Next::Failed(failure(repository, fault)),
        (_, Done::IsAncestor { .. } | Done::Rejected | Done::Fetched { .. }) => Next::Failed(Failure::Transient),
        (
            _,
            Done::Succeeded
            | Done::Replayed { .. }
            | Done::Conflicted { .. }
            | Done::Committed { .. }
            | Done::Unchanged
            | Done::Exists
            | Done::DocumentFiles { .. }
            | Done::ChatFiles(_)
            | Done::Base(_)
            | Done::InvalidDocuments(_)
            | Done::Results { .. }
            | Done::Paths { .. }
            | Done::Message { .. }
            | Done::CommitMessages { .. }
            | Done::Brings { .. }
            | Done::ParentUnreachable { .. }
            | Done::Merged
            | Done::FinishHook { .. },
        ) => {
            unreachable!("a replay step ends with its own terminals")
        }
    }
}

fn finish(holding: &mut Holding, repository: u32, commit: Commit, base: Option<Commit>) -> Next {
    let spec = holding.repositories.get_mut(skein_lib::usize_of(repository)).expect("the replay's repository");
    spec.expected = Some(commit);
    if let Some(base) = base {
        spec.pin = Some(base);
    }
    fetched_push(holding, repository, commit, Some(commit))
}

pub(super) const fn next(repository: u32, step: Step) -> Next {
    Next::Step(PrepareStep::Replay { repository, step })
}

pub(super) fn branch(holding: &Holding, repository: u32) -> Box<[u8]> {
    let Start::Replay { branch, .. } = &nth(holding, repository).start else { unreachable!("a replay start") };
    copy_of(branch)
}
