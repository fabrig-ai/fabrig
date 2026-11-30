//! A merge job's pre-merge checkpoint (protocol/tooling.md, 4.3).
use super::{
    Asked, Domain, Done, Env, Failure, Fault, Holding, Limits, Next, Op, PrepareStep, Queue, Request, State, Token,
    addressed, admissions, conclude, failure, nth, place, prepare_next, tips,
};
use crate::git::Trees;
use crate::{PreMerge, PreMergeAnswer, PreMergeNote};
use alloc::boxed::Box;

#[derive(Debug)]
pub(super) enum Mode {
    Disabled,
    Enabled,
    Supplied(PreMergeNote),
}

impl Mode {
    pub(super) const fn enabled(&self) -> bool {
        match self {
            Self::Disabled => false,
            Self::Enabled | Self::Supplied(_) => true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Phase {
    Check,
    Contents { seconds: Option<u32> },
    Run { seconds: Option<u32> },
    Recheck { trees: Option<Trees> },
}

impl Phase {
    pub(super) const fn external(self) -> bool {
        match self {
            Self::Check | Self::Run { .. } => true,
            Self::Contents { .. } | Self::Recheck { .. } => false,
        }
    }

    pub(super) const fn operation(self) -> &'static [u8] {
        match self {
            Self::Check | Self::Run { .. } => b"pre-merge",
            Self::Contents { .. } => b"fetch merge contents",
            Self::Recheck { .. } => b"check out merge",
        }
    }
}

pub(super) fn check(repository: u32) -> Next {
    Next::Step(PrepareStep::PreMerge { repository, phase: Phase::Check })
}

pub(super) fn recheck(repository: u32, trees: Option<Trees>) -> Next {
    Next::Step(PrepareStep::PreMerge { repository, phase: Phase::Recheck { trees } })
}

fn merge(holding: &Holding, repository: u32, trees: Option<Trees>) -> Next {
    let theirs = tips(holding, repository).merging.expect("pre-merge has a base");
    Next::Step(PrepareStep::Merge { repository, theirs, head: None, trees })
}

pub(super) fn ask(holding: &Holding, hold: Token, repository: u32, phase: Phase, out: &mut Queue<Request>) {
    let at = place(holding.disk, nth(holding, repository));
    let op = match phase {
        Phase::Check => PreMerge::Check { at },
        Phase::Run { seconds } => {
            let tips = tips(holding, repository);
            PreMerge::Run { at, head: tips.head, base: tips.merging.expect("pre-merge has a base"), seconds }
        }
        Phase::Contents { .. } | Phase::Recheck { .. } => unreachable!("git steps use git's lane"),
    };
    out.push(Request::PreMerge { client: holding.client, hold, op });
}

pub(super) fn git_op(holding: &Holding, repository: u32, phase: Phase) -> Op {
    let tips = tips(holding, repository);
    let spec = nth(holding, repository);
    let at = place(holding.disk, spec);
    let identity = spec.identity;
    let account = spec.account;
    match phase {
        Phase::Contents { .. } => {
            Op::Contents { at, theirs: tips.merging.expect("pre-merge has a base"), identity, account }
        }
        Phase::Recheck { .. } => {
            Op::CheckOut { at, commit: tips.head, clean: true, keep_ignored: false, identity, account }
        }
        Phase::Check | Phase::Run { .. } => unreachable!("the hook runs outside git's lane"),
    }
}

pub(super) fn git_done(holding: &Holding, repository: u32, phase: Phase, done: Done) -> Next {
    match done {
        Done::Succeeded => match phase {
            Phase::Contents { seconds } => {
                Next::Step(PrepareStep::PreMerge { repository, phase: Phase::Run { seconds } })
            }
            Phase::Recheck { trees } => merge(holding, repository, trees),
            Phase::Check | Phase::Run { .. } => unreachable!("the hook has a separate terminal"),
        },
        Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => match phase {
            Phase::Contents { .. } => Next::Failed(failure(repository, fault)),
            Phase::Recheck { .. } => Next::Failed(Failure::Transient),
            Phase::Check | Phase::Run { .. } => unreachable!("the hook has a separate terminal"),
        },
        Done::Fetched { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected
        | Done::DocumentFiles { .. }
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::ParentUnreachable { .. }
        | Done::Looked { .. }
        | Done::Message { .. }
        | Done::Brings { .. }
        | Done::IsAncestor { .. }
        | Done::Merged
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Conflicted { .. } => unreachable!("checkout and contents have their own terminals"),
    }
}

pub(crate) fn answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    answer: PreMergeAnswer,
    out: &mut Queue<Request>,
) {
    let Some(id) = addressed(&domain.holds, owner) else { return };
    let hold = domain.holds.get_mut(id).expect("addressed hold");
    let State::Preparing { step: PrepareStep::PreMerge { repository, phase }, asked, .. } = hold.state else { return };
    if !phase.external() {
        return;
    }
    let mark = out.len();
    let holding = &mut hold.holding;
    let next = if asked == Asked::Nothing {
        match (phase, answer) {
            (Phase::Check, PreMergeAnswer::Absent) => merge(holding, repository, None),
            (Phase::Check, PreMergeAnswer::Refused { note }) => {
                out.push(Request::PreMergeNote { client: holding.client, note });
                merge(holding, repository, None)
            }
            (Phase::Check, PreMergeAnswer::Found { seconds }) => {
                Next::Step(PrepareStep::PreMerge { repository, phase: Phase::Contents { seconds } })
            }
            (Phase::Run { .. }, PreMergeAnswer::Ran { trees, note }) => {
                if trees.is_some() {
                    holding.pre_merge = Mode::Supplied(note);
                } else {
                    out.push(Request::PreMergeNote { client: holding.client, note });
                }
                recheck(repository, trees)
            }
            (Phase::Check, PreMergeAnswer::Ran { .. })
            | (
                Phase::Run { .. },
                PreMergeAnswer::Absent | PreMergeAnswer::Refused { .. } | PreMergeAnswer::Found { .. },
            )
            | (
                Phase::Contents { .. } | Phase::Recheck { .. },
                PreMergeAnswer::Absent
                | PreMergeAnswer::Found { .. }
                | PreMergeAnswer::Refused { .. }
                | PreMergeAnswer::Ran { .. },
            ) => return,
        }
    } else {
        Next::Failed(Failure::Transient) // The pending abort or release owns the answer.
    };
    hold.state = prepare_next(holding, &mut domain.cache, id, next, Box::new([]), asked, env, out);
    conclude(domain, env, id, true, out, mark);
    admissions(domain, env, out);
}

pub(super) fn retrying(state: &State, done: &Done) -> bool {
    if let State::Preparing { step: PrepareStep::Merge { trees: Some(_), .. }, asked: Asked::Nothing, .. } = state
        && let Done::Failed { fault: Fault::Broken } | Done::FailedWithOutput { fault: Fault::Broken, .. } = done
    {
        return true;
    }
    false
}

pub(super) fn merged(holding: &mut Holding, step: PrepareStep, done: &Done, asked: Asked, out: &mut Queue<Request>) {
    if let PrepareStep::Merge { trees: Some(_), .. } = step
        && asked == Asked::Nothing
    {
        let Mode::Supplied(PreMergeNote::Said { text, stderr }) =
            core::mem::replace(&mut holding.pre_merge, Mode::Enabled)
        else {
            unreachable!("the hook gave trees and a text")
        };
        let note =
            if let Done::Failed { fault: Fault::Broken } | Done::FailedWithOutput { fault: Fault::Broken, .. } = done {
                PreMergeNote::TreesDidNotMerge { stderr }
            } else {
                PreMergeNote::Said { text, stderr: Box::new([]) }
            };
        out.push(Request::PreMergeNote { client: holding.client, note });
    }
}
