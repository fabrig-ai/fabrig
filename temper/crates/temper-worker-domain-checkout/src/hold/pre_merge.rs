//! A merge job's pre-merge checkpoint (protocol/tooling.md, 4.3).
use super::{
    Asked, Domain, Done, Env, Failure, Fault, Holding, Limits, Next, Op, PrepareStep, Queue, Request, State, Token,
    addressed, admissions, candidate, conclude, failure, nth, place, prepare_next, tips,
};
use crate::git::{Commit, Trees};
use crate::{DEFAULT_HOOK_SECONDS, HookKind, Left, PreMerge, PreMergeAnswer, PreMergeNote};
use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, Time, bytes};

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
    Check { kind: HookKind, conflicted: bool },
    Contents { seconds: Option<u32> },
    Run { kind: HookKind, seconds: Option<u32> },
    Recheck { trees: Option<Trees> },
}

impl Phase {
    pub(super) const fn external(self) -> bool {
        match self {
            Self::Check { .. } | Self::Run { .. } => true,
            Self::Contents { .. } | Self::Recheck { .. } => false,
        }
    }

    pub(super) const fn operation(self) -> &'static [u8] {
        match self {
            Self::Check { kind, .. } | Self::Run { kind, .. } => kind.verb(),
            Self::Contents { .. } => b"fetch merge contents",
            Self::Recheck { .. } => b"check out merge",
        }
    }
}

pub(super) fn check(repository: u32) -> Next {
    check_hook(repository, HookKind::PreMerge, false)
}

pub(super) fn check_hook(repository: u32, kind: HookKind, conflicted: bool) -> Next {
    Next::Step(PrepareStep::PreMerge { repository, phase: Phase::Check { kind, conflicted } })
}

pub(super) fn recheck(repository: u32, trees: Option<Trees>) -> Next {
    Next::Step(PrepareStep::PreMerge { repository, phase: Phase::Recheck { trees } })
}

fn merge(holding: &Holding, repository: u32, trees: Option<Trees>) -> Next {
    if holding.candidate.is_some() {
        return candidate::hook_merge(repository, trees);
    }
    let (_, theirs) = commits(holding, repository);
    Next::Step(PrepareStep::Merge { repository, theirs, head: None, trees })
}

fn commits(holding: &Holding, repository: u32) -> (Commit, Commit) {
    if holding.candidate.is_some() {
        candidate::hook_commits(holding, repository)
    } else {
        let tips = tips(holding, repository);
        (tips.head, tips.merging.expect("pre-merge has a base"))
    }
}

fn budget(holding: &Holding, repository: u32) -> Option<(crate::HookBudget, u32)> {
    if holding.candidate.is_some() { candidate::hook_budget(holding, repository) } else { None }
}

pub(super) fn ask(holding: &Holding, hold: Token, repository: u32, phase: Phase, out: &mut Queue<Request>) {
    let at = place(holding.disk, nth(holding, repository));
    let op = match phase {
        Phase::Check { kind, conflicted } => PreMerge::Check { at, kind, conflicted },
        Phase::Run { kind, seconds } => {
            let (head, base) = commits(holding, repository);
            let budget = if let Some((budget, _)) = budget(holding, repository) { Some(budget) } else { None };
            PreMerge::Run { at, kind, head, base, seconds, budget, member: candidate::hook_member(holding) }
        }
        Phase::Contents { .. } | Phase::Recheck { .. } => unreachable!("git steps use git's lane"),
    };
    out.push(Request::PreMerge { client: holding.client, hold, op });
}

/// Check again after Contents; it can spend part of this same attempt's time.
pub(super) fn without_room(
    holding: &mut Holding,
    repository: u32,
    kind: HookKind,
    seconds: Option<u32>,
    now: Time,
    out: &mut Queue<Request>,
) -> Option<Next> {
    let (budget, ceiling) = budget(holding, repository)?;
    let asked = seconds.unwrap_or(DEFAULT_HOOK_SECONDS);
    let time = asked.min(ceiling);
    if budget.allows(now, Duration::from_secs(u64::from(time))) {
        return None;
    }
    let seconds = Decimal::of(u64::from(time));
    let cut = if asked > ceiling { b" (cut at the ceiling)".as_slice() } else { b"" };
    let text = bytes::concat(&[
        b"hook `",
        kind.path(),
        b"`: not run: deadline had no room for its ",
        seconds.as_bytes(),
        b" s",
        cut,
    ]);
    note(holding, PreMergeNote::Said { text, stderr: Box::new([]) }, out);
    Some(candidate::left(holding, repository, Some(Left::Deadline)))
}

pub(super) fn git_op(holding: &Holding, repository: u32, phase: Phase) -> Op {
    let (head, theirs) = commits(holding, repository);
    let spec = nth(holding, repository);
    let at = place(holding.disk, spec);
    let identity = spec.identity;
    let account = spec.account;
    match phase {
        Phase::Contents { .. } => Op::Contents { at, theirs, identity, account },
        Phase::Recheck { .. } => {
            Op::CheckOut { at, commit: head, clean: true, keep_ignored: false, copied_index: false, identity, account }
        }
        Phase::Check { .. } | Phase::Run { .. } => unreachable!("the hook runs outside git's lane"),
    }
}

pub(super) fn git_done(holding: &Holding, repository: u32, phase: Phase, done: Done) -> Next {
    match done {
        Done::Succeeded => match phase {
            Phase::Contents { seconds } => Next::Step(PrepareStep::PreMerge {
                repository,
                phase: Phase::Run { kind: HookKind::PreMerge, seconds },
            }),
            Phase::Recheck { trees } => merge(holding, repository, trees),
            Phase::Check { .. } | Phase::Run { .. } => unreachable!("the hook has a separate terminal"),
        },
        Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => match phase {
            Phase::Contents { .. } => Next::Failed(failure(repository, fault)),
            Phase::Recheck { .. } => Next::Failed(Failure::Transient),
            Phase::Check { .. } | Phase::Run { .. } => unreachable!("the hook has a separate terminal"),
        },
        Done::Fetched { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected
        | Done::DocumentFiles { .. }
        | Done::ChatFiles(_)
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::ParentUnreachable { .. }
        | Done::Looked { .. }
        | Done::Message { .. }
        | Done::CommitMessages { .. }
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
    let hold = domain.holds.get_mut(id).expect("addressed hold").checkout_mut();
    let State::Preparing { step: PrepareStep::PreMerge { repository, phase }, asked, .. } = hold.state else { return };
    if !phase.external() {
        return;
    }
    let mark = out.len();
    let holding = &mut hold.holding;
    let next = if asked == Asked::Nothing {
        let Some(next) = answered(holding, repository, phase, answer, env.now, out) else { return };
        next
    } else {
        Next::Failed(Failure::Transient) // The pending abort or release owns the answer.
    };
    hold.state = prepare_next(holding, &mut domain.cache, id, next, Box::new([]), asked, env, out);
    conclude(domain, env, id, true, out, mark);
    admissions(domain, env, out);
}

fn answered(
    holding: &mut Holding,
    repository: u32,
    phase: Phase,
    answer: PreMergeAnswer,
    now: Time,
    out: &mut Queue<Request>,
) -> Option<Next> {
    let next = match answer {
        PreMergeAnswer::Absent => {
            let Phase::Check { kind, .. } = phase else { return None };
            if holding.candidate.is_some() {
                note(holding, PreMergeNote::Said { text: absent_text(kind), stderr: Box::new([]) }, out);
            }
            no_hook(holding, repository, kind, Left::None)
        }
        PreMergeAnswer::Refused { note: why } => {
            let Phase::Check { kind, .. } = phase else { return None };
            note(holding, why, out);
            no_hook(holding, repository, kind, Left::Failed)
        }
        PreMergeAnswer::Found { seconds } => {
            let Phase::Check { kind, .. } = phase else { return None };
            if let Some(next) = without_room(holding, repository, kind, seconds, now, out) {
                return Some(next);
            }
            let phase = match kind {
                HookKind::PreMerge => Phase::Contents { seconds },
                HookKind::Merge => Phase::Run { kind, seconds },
            };
            Next::Step(PrepareStep::PreMerge { repository, phase })
        }
        PreMergeAnswer::Ran { trees, note: why } => {
            if let Phase::Run { kind: HookKind::PreMerge, .. } = phase {
                if trees.is_some() {
                    holding.pre_merge = Mode::Supplied(why);
                } else {
                    note(holding, why, out);
                }
                recheck(repository, trees)
            } else {
                return None;
            }
        }
        PreMergeAnswer::MergeRan { left, note: why } => {
            if let Phase::Run { kind: HookKind::Merge, .. } = phase {
                note(holding, why, out);
                if let Some(reason) = left {
                    candidate::left(holding, repository, Some(reason))
                } else {
                    candidate::combined_next(holding, repository)
                }
            } else {
                return None;
            }
        }
        PreMergeAnswer::Deadline if holding.candidate.is_some() => {
            candidate::left(holding, repository, Some(Left::Deadline))
        }
        PreMergeAnswer::Deadline => return None,
    };
    Some(next)
}

fn note(holding: &Holding, note: PreMergeNote, out: &mut Queue<Request>) {
    out.push(Request::PreMergeNote { client: holding.client, note });
}

fn absent_text(kind: HookKind) -> Box<[u8]> {
    match kind {
        HookKind::PreMerge => b"hook `.temper/hooks/pre-merge`: not found".as_slice().into(),
        HookKind::Merge => b"hook `.temper/hooks/merge`: not found".as_slice().into(),
    }
}

fn no_hook(holding: &mut Holding, repository: u32, kind: HookKind, why: Left) -> Next {
    match kind {
        HookKind::PreMerge => merge(holding, repository, None),
        HookKind::Merge => candidate::left(holding, repository, Some(why)),
    }
}

fn supplied_merge(step: PrepareStep) -> bool {
    if let PrepareStep::Merge { trees: Some(_), .. }
    | PrepareStep::Candidate { step: candidate::Step::HookMerge { trees: Some(_) }, .. } = step
    {
        return true;
    }
    false
}

pub(super) fn retrying(state: &State, done: &Done) -> bool {
    if let State::Preparing { step, asked: Asked::Nothing, .. } = state
        && supplied_merge(*step)
        && let Done::Failed { fault: Fault::Broken } | Done::FailedWithOutput { fault: Fault::Broken, .. } = done
    {
        return true;
    }
    false
}

pub(super) fn merged(holding: &mut Holding, step: PrepareStep, done: &Done, asked: Asked, out: &mut Queue<Request>) {
    if supplied_merge(step) && asked == Asked::Nothing {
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
