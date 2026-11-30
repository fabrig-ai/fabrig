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
}

impl Step {
    pub(super) const fn label(self) -> &'static [u8] {
        match self {
            Self::Source => b"fetch head source",
            Self::Base => b"fetch head base",
            Self::Project => b"project head tree",
        }
    }
}

fn next(repository: u32, step: Step) -> Next {
    Next::Step(PrepareStep::Head { repository, step })
}

pub(super) fn begin(holding: &mut Holding, repository: u32, tip: Commit) -> Next {
    let expected = nth(holding, repository).expected;
    holding
        .tips
        .push(Tips {
            start: tip,
            head: tip,
            pushed: Some(tip),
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
    if expected == Some(tip) {
        next(repository, Step::Source)
    } else {
        // The delivery reports the move, without computing or pushing a head.
        Next::Ready { pack_from: 0 }
    }
}

pub(super) fn lazy_blobs(spec: &Repository) -> bool {
    if let Start::Head { .. } = spec.start { !spec.copy } else { false }
}

fn request(holding: &Holding, repository: u32) -> &HeadSpec {
    let Start::Head { request, .. } = &nth(holding, repository).start else { unreachable!("a head job") };
    request
}

pub(super) fn op(holding: &Holding, repository: u32, step: Step) -> Op {
    let spec = nth(holding, repository);
    let request = request(holding, repository);
    let at = place(holding.disk, spec);
    match step {
        Step::Source | Step::Base => Op::Fetch {
            at,
            store: borrowed(holding, repository).token,
            remote: spec.remote.clone(),
            want: Want::Commit { commit: if step == Step::Source { request.source } else { request.base } },
            into: Into::Fetched,
            identity: spec.identity,
            account: spec.account,
        },
        Step::Project => Op::ProjectHead {
            at,
            tip: super::tips(holding, repository).start,
            source: request.source,
            base: request.base,
            title: request.title.clone(),
            identity: spec.identity,
            account: spec.account,
        },
    }
}

pub(super) fn after(holding: &mut Holding, repository: u32, step: Step, done: Done) -> Next {
    match done {
        Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => Next::Failed(failure(repository, fault)),
        Done::Fetched { .. } if step == Step::Source => next(repository, Step::Base),
        Done::Fetched { .. } if step == Step::Base => next(repository, Step::Project),
        Done::Committed { commit } if step == Step::Project => {
            tips_mut(holding, repository).head = commit;
            Next::Ready { pack_from: 0 }
        }
        Done::Unchanged if step == Step::Project => Next::Ready { pack_from: 0 },
        Done::Fetched { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Succeeded
        | Done::Exists
        | Done::Rejected
        | Done::DocumentFiles { .. }
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::ParentUnreachable { .. }
        | Done::Looked { .. }
        | Done::Message { .. }
        | Done::Brings { .. }
        | Done::IsAncestor { .. }
        | Done::Merged
        | Done::Conflicted { .. } => unreachable!("head steps have fetch and projection terminals"),
    }
}
