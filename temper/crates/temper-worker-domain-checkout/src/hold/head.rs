//! Prepare a head using objects alone (temper/docs/design/domain/worker/jobs.md, 2).
use super::{Holding, Next, PrepareStep, Tips, borrowed, failure, nth, place, tips_mut};
use crate::{
    HeadSpec, Repository, Start,
    git::{Commit, Done, Into, Op, Want},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Step {
    Source,
    Base,
    Project,
    Write,
}

impl Step {
    pub(super) const fn label(self) -> &'static [u8] {
        match self {
            Self::Source => b"fetch head source",
            Self::Base => b"fetch head base",
            Self::Project => b"project head tree",
            Self::Write => b"write method files",
        }
    }
}

fn next(repository: u32, step: Step) -> Next {
    Next::Step(PrepareStep::Head { repository, step })
}

pub(super) fn begin(holding: &mut Holding, repository: u32, tip: Commit) -> Next {
    let spec = nth(holding, repository);
    let expected = spec.expected;
    let (pushed, base) =
        if let Start::PublishWays { base, .. } = spec.start { (None, Some(base)) } else { (Some(tip), None) };
    holding
        .tips
        .push(Tips {
            start: tip,
            head: tip,
            pushed,
            delivered: false,
            redeliver: false,
            unchecked: false,
            merging: None,
            expected,
            landing: None,
            design_merged: None,
            caught_up: None,
        })
        .expect("one head repository");
    if let Some(base) = base {
        return if base == tip {
            next(repository, Step::Write)
        } else {
            Next::Failed(failure(repository, crate::git::Fault::Broken))
        };
    }
    if expected != Some(tip) {
        // The delivery reports the move, without computing or pushing a head.
        return Next::Ready { pack_from: 0 };
    }
    let step = if let Start::Write { .. } = nth(holding, repository).start { Step::Write } else { Step::Source };
    next(repository, step)
}

pub(super) const fn object_start(start: &Start) -> bool {
    match start {
        Start::Head { .. } | Start::Write { .. } | Start::PublishWays { .. } => true,
        Start::Land
        | Start::Base { .. }
        | Start::Branch { .. }
        | Start::Commit { .. }
        | Start::Merge { .. }
        | Start::Merged { .. }
        | Start::Prepare { .. }
        | Start::Replay { .. }
        | Start::Saved { .. } => false,
    }
}

pub(super) fn lazy_blobs(spec: &Repository) -> bool {
    !spec.copy && object_start(&spec.start)
}

fn request(holding: &Holding, repository: u32) -> &HeadSpec {
    let Start::Head { request, .. } = &nth(holding, repository).start else { unreachable!("a head job") };
    request
}

pub(super) fn op(holding: &Holding, repository: u32, step: Step) -> Op {
    let spec = nth(holding, repository);
    let at = place(holding.disk, spec);
    let tip = super::tips(holding, repository).start;
    match step {
        Step::Source | Step::Base => {
            let request = request(holding, repository);
            Op::Fetch {
                at,
                store: borrowed(holding, repository).token,
                remote: spec.remote.clone(),
                want: Want::Commit { commit: if step == Step::Source { request.source } else { request.base } },
                into: Into::Fetched,
                identity: spec.identity,
                account: spec.account,
            }
        }
        Step::Project => {
            let request = request(holding, repository);
            Op::ProjectHead {
                at,
                tip,
                source: request.source,
                base: request.base,
                title: request.title.clone(),
                identity: spec.identity,
                account: spec.account,
            }
        }
        Step::Write => {
            let request = match &spec.start {
                Start::Write { request, .. } | Start::PublishWays { request, .. } => request,
                Start::Land
                | Start::Base { .. }
                | Start::Branch { .. }
                | Start::Commit { .. }
                | Start::Head { .. }
                | Start::Merge { .. }
                | Start::Merged { .. }
                | Start::Prepare { .. }
                | Start::Replay { .. }
                | Start::Saved { .. } => unreachable!("a write job"),
            };
            Op::WriteFiles { at, tip, request: request.clone(), identity: spec.identity, account: spec.account }
        }
    }
}

pub(super) fn after(holding: &mut Holding, repository: u32, step: Step, done: Done) -> Next {
    let writes_tree = match step {
        Step::Source | Step::Base => false,
        Step::Project | Step::Write => true,
    };
    match done {
        Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => Next::Failed(failure(repository, fault)),
        Done::Fetched { .. } if step == Step::Source => next(repository, Step::Base),
        Done::Fetched { .. } if step == Step::Base => next(repository, Step::Project),
        Done::Committed { commit } if writes_tree => {
            tips_mut(holding, repository).head = commit;
            Next::Ready { pack_from: 0 }
        }
        Done::Unchanged if writes_tree => Next::Ready { pack_from: 0 },
        Done::Fetched { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Succeeded
        | Done::Exists
        | Done::Rejected
        | Done::DocumentFiles { .. }
        | Done::ChatFiles(_)
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::ParentUnreachable { .. }
        | Done::Looked { .. }
        | Done::Message { .. }
        | Done::CommitMessages { .. }
        | Done::Brings { .. }
        | Done::IsAncestor { .. }
        | Done::Merged
        | Done::Conflicted { .. } => unreachable!("head steps have fetch and projection terminals"),
    }
}
