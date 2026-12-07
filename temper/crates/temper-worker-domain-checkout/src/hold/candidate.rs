//! A round's ordered stack, committed before delivery (temper/docs/design/domain/worker/jobs.md).
use super::{Holding, Next, PrepareStep, Tips, borrowed, failure, nth, place, pre_merge, tips_mut};
use crate::{
    Candidate, CandidateMember, CandidateSpec, Combination, HookBudget, HookKind, Left, MemberConflict, Repository,
    Start,
    git::{Commit, Done, Into, Op, Place, Trees, Want},
};
use alloc::boxed::Box;
use skein_lib::{Duration, List, len_u64};

#[derive(Debug)]
pub(super) struct Stack {
    outcomes: List<Combination>,
    parent: Commit,
    conflict: Option<MemberConflict>,
    deadline_left: bool,
    squash_with_head_trailers: Option<Box<[u8]>>,
    pending: Option<Combination>,
    existing: Option<Commit>,
}

pub(super) fn new(repositories: &[Repository]) -> Option<Box<Stack>> {
    let [repository] = repositories else { return None };
    match &repository.start {
        Start::Prepare { request } => Some(Box::new(Stack {
            outcomes: List::with_capacity(super::count(request.members.len())),
            parent: request.from,
            conflict: None,
            deadline_left: false,
            squash_with_head_trailers: None,
            pending: None,
            existing: None,
        })),
        Start::Base { .. }
        | Start::Branch { .. }
        | Start::Head { .. }
        | Start::Write { .. }
        | Start::PublishWays { .. }
        | Start::Replay { .. }
        | Start::Commit { .. }
        | Start::Saved { .. }
        | Start::Merge { .. }
        | Start::Merged { .. } => None,
    }
}
pub(super) fn result(stack: &Stack) -> Candidate {
    Candidate { members: stack.outcomes.clone().into_boxed() }
}
fn stack(holding: &Holding) -> &Stack {
    holding.candidate.as_deref().expect("a prepare stack")
}
fn stack_mut(holding: &mut Holding) -> &mut Stack {
    holding.candidate.as_deref_mut().expect("a prepare stack")
}
fn request(holding: &Holding, repository: u32) -> &CandidateSpec {
    let Start::Prepare { request } = &nth(holding, repository).start else { unreachable!("a prepare stack") };
    request
}
pub(super) fn hook_member(holding: &Holding) -> Option<u32> {
    let stack = holding.candidate.as_deref()?;
    Some(super::after(stack.outcomes.len()))
}
fn member(holding: &Holding, repository: u32) -> &CandidateMember {
    request(holding, repository)
        .members
        .get(skein_lib::usize_of(stack(holding).outcomes.len()))
        .expect("current member")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Step {
    Head,
    Upstream,
    Base,
    Checkout,
    Merge,
    Brings,
    Message,
    Commit { squash: bool },
    Existing,
    SameTree,
    Parent,
    Member,
    Advance,
    MainCheckout,
    MainMerge,
    HookCheckout,
    HookMerge { trees: Option<Trees> },
    Restore,
}

pub(super) fn first(repository: u32) -> Next {
    next(repository, Step::Head)
}
fn next(repository: u32, step: Step) -> Next {
    Next::Step(PrepareStep::Candidate { repository, step })
}

pub(super) fn hook_commits(holding: &Holding, repository: u32) -> (Commit, Commit) {
    (member(holding, repository).head, stack(holding).parent)
}

pub(super) fn hook_budget(holding: &Holding, repository: u32) -> Option<(HookBudget, u32)> {
    let request = request(holding, repository);
    let hooks = request.hooks?;
    let remaining = request.members.len().saturating_sub(skein_lib::usize_of(stack(holding).outcomes.len()));
    let margin = Duration::from_secs(60).saturating_mul(len_u64(remaining).saturating_add(1));
    Some((HookBudget { deadline: hooks.deadline, margin }, hooks.ceiling))
}

pub(super) fn hook_merge(repository: u32, trees: Option<Trees>) -> Next {
    next(repository, Step::HookMerge { trees })
}

pub(super) fn op(holding: &Holding, repository: u32, step: Step) -> Op {
    let spec = nth(holding, repository);
    let request = request(holding, repository);
    let stack = stack(holding);
    let at = place(holding.disk, spec);
    match step {
        Step::Existing => existing_op(holding, repository),
        Step::SameTree => {
            let Combination::Combined { commit, .. } = stack.pending.as_ref().expect("pending prefix") else {
                unreachable!("only combined prefixes are compared")
            };
            Op::DiffPaths { at, before: *commit, after: stack.existing.expect("existing prefix"), markdown: true }
        }
        Step::Parent | Step::Member => Op::IsAncestor {
            at,
            ancestor: if step == Step::Parent { stack.parent } else { member(holding, repository).head },
            commit: stack.existing.expect("existing prefix"),
        },
        Step::Head | Step::Upstream | Step::Base => {
            let commit = match step {
                Step::Head => member(holding, repository).head,
                Step::Upstream => request.upstream.expect("upstream step"),
                Step::Base => request.base,
                Step::Existing
                | Step::SameTree
                | Step::Parent
                | Step::Member
                | Step::Checkout
                | Step::Merge
                | Step::Brings
                | Step::Message
                | Step::Commit { .. }
                | Step::Advance
                | Step::MainCheckout
                | Step::MainMerge
                | Step::HookCheckout
                | Step::HookMerge { .. }
                | Step::Restore => unreachable!("fetch step"),
            };
            Op::Fetch {
                at,
                store: borrowed(holding, repository).token,
                remote: spec.remote.clone(),
                want: Want::Commit { commit },
                into: Into::Fetched,
                identity: spec.identity,
                account: spec.account,
            }
        }
        Step::Checkout | Step::Advance | Step::MainCheckout | Step::HookCheckout | Step::Restore => Op::CheckOut {
            at,
            commit: match step {
                Step::MainCheckout => request.base,
                Step::HookCheckout => member(holding, repository).head,
                Step::Checkout | Step::Advance | Step::Restore => stack.parent,
                Step::Head
                | Step::Upstream
                | Step::Base
                | Step::Merge
                | Step::Brings
                | Step::Message
                | Step::Commit { .. }
                | Step::Existing
                | Step::SameTree
                | Step::Parent
                | Step::Member
                | Step::MainMerge
                | Step::HookMerge { .. } => unreachable!("checkout step"),
            },
            clean: true,
            keep_ignored: false,
            identity: spec.identity,
            account: spec.account,
        },
        Step::Merge | Step::MainMerge => Op::Merge {
            at,
            theirs: member(holding, repository).head,
            trees: None,
            identity: spec.identity,
            account: spec.account,
        },
        Step::HookMerge { trees } => {
            Op::Merge { at, theirs: stack.parent, trees, identity: spec.identity, account: spec.account }
        }
        Step::Brings => Op::Brings {
            at,
            head: member(holding, repository).head,
            base: request.base,
            upstream: request.upstream.expect("upstream step"),
        },
        Step::Message => Op::Message { at, commit: member(holding, repository).head },
        Step::Commit { squash } => commit_op(holding, repository, at, squash),
    }
}

fn commit_op(holding: &Holding, repository: u32, at: Place, squash: bool) -> Op {
    let stack = stack(holding);
    let member = member(holding, repository);
    let title = if squash {
        stack.squash_with_head_trailers.as_ref().unwrap_or(&member.squash_message)
    } else {
        &member.message
    };
    Op::Commit {
        at,
        parent: stack.parent,
        merging: if squash { None } else { Some(member.head) },
        always: true,
        title: title.clone(),
        body: Box::new([]),
        identity: nth(holding, repository).identity,
        snapshot: None,
        staged: stack.conflict.is_some(),
    }
}

fn existing_op(holding: &Holding, repository: u32) -> Op {
    let spec = nth(holding, repository);
    Op::Fetch {
        at: place(holding.disk, spec),
        store: borrowed(holding, repository).token,
        remote: spec.remote.clone(),
        want: Want::Branch { branch: branch(holding, repository, stack(holding).outcomes.len()) },
        into: Into::Fetched,
        identity: spec.identity,
        account: spec.account,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one transition table for a member's merge, conflict probe and prefix checkout"
)]
pub(super) fn after(holding: &mut Holding, repository: u32, step: Step, done: Done) -> Next {
    let request = request(holding, repository);
    let (base, from, upstream, count) = (request.base, request.from, request.upstream, request.members.len());
    if step == Step::Existing {
        return match done {
            Done::Fetched { commit } => {
                stack_mut(holding).existing = Some(commit);
                next(repository, Step::SameTree)
            }
            Done::Failed { fault: crate::git::Fault::Missing { .. } }
            | Done::FailedWithOutput { fault: crate::git::Fault::Missing { .. }, .. } => {
                finish_member(holding, repository, false)
            }
            Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => Next::Failed(failure(repository, fault)),
            Done::Succeeded
            | Done::Committed { .. }
            | Done::Unchanged
            | Done::Exists
            | Done::Rejected
            | Done::DocumentFiles { .. }
            | Done::ChatFiles(_)
            | Done::InvalidDocuments(_)
            | Done::Results { .. }
            | Done::Paths { .. }
            | Done::ParentUnreachable { .. }
            | Done::Looked { .. }
            | Done::Message { .. }
            | Done::CommitMessages { .. }
            | Done::Replayed { .. }
            | Done::FinishHook { .. }
            | Done::Brings { .. }
            | Done::IsAncestor { .. }
            | Done::Merged
            | Done::Conflicted { .. } => unreachable!("existing prefix fetch"),
        };
    }
    if step == Step::SameTree
        && let Done::Paths { files, .. } = &done
    {
        return if files.is_empty() {
            next(repository, Step::Parent)
        } else {
            finish_member(holding, repository, false)
        };
    }
    if let Done::IsAncestor { contains } = done {
        if !contains {
            return finish_member(holding, repository, false);
        }
        let Combination::Combined { squash, .. } = stack(holding).pending.as_ref().expect("pending prefix") else {
            unreachable!("only combined prefixes are compared")
        };
        return if step == Step::Parent && !squash {
            next(repository, Step::Member)
        } else {
            finish_member(holding, repository, true)
        };
    }
    match done {
        Done::Replayed { .. } | Done::FinishHook { .. } => unreachable!("not a candidate terminal"),
        Done::Failed { fault: crate::git::Fault::Broken }
        | Done::FailedWithOutput { fault: crate::git::Fault::Broken, .. }
            if let Step::HookMerge { trees: Some(_) } = step =>
        {
            pre_merge::recheck(repository, None)
        }
        Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => Next::Failed(failure(repository, fault)),
        Done::Fetched { .. } => match step {
            Step::Head if stack(holding).outcomes.is_empty() && upstream.is_some() => next(repository, Step::Upstream),
            Step::Head if !stack(holding).outcomes.is_empty() => next(repository, Step::Merge),
            Step::Head | Step::Upstream if from != base => next(repository, Step::Base),
            Step::Head | Step::Upstream | Step::Base => next(repository, Step::Checkout),
            Step::Existing
            | Step::SameTree
            | Step::Parent
            | Step::Member
            | Step::Checkout
            | Step::Merge
            | Step::Brings
            | Step::Message
            | Step::Commit { .. }
            | Step::Advance
            | Step::MainCheckout
            | Step::MainMerge
            | Step::HookCheckout
            | Step::HookMerge { .. }
            | Step::Restore => unreachable!("fetch terminal"),
        },
        Done::Succeeded => match step {
            Step::Checkout => {
                holding
                    .tips
                    .push(Tips {
                        start: from,
                        head: from,
                        pushed: None,
                        delivered: false,
                        redeliver: false,
                        unchecked: false,
                        merging: None,
                        expected: None,
                        landing: None,
                        design_merged: None,
                        caught_up: None,
                    })
                    .expect("one candidate repository");
                next(repository, Step::Merge)
            }
            Step::MainCheckout => next(repository, Step::MainMerge),
            Step::HookCheckout => pre_merge::check_hook(repository, HookKind::PreMerge, false),
            Step::Advance | Step::Restore => {
                if skein_lib::usize_of(stack(holding).outcomes.len()) == count {
                    super::reds_prepare(holding, 0)
                } else {
                    next(repository, Step::Head)
                }
            }
            Step::Existing
            | Step::SameTree
            | Step::Parent
            | Step::Member
            | Step::Head
            | Step::Upstream
            | Step::Base
            | Step::Merge
            | Step::Brings
            | Step::Message
            | Step::Commit { .. }
            | Step::HookMerge { .. }
            | Step::MainMerge => unreachable!("checkout terminal"),
        },
        Done::Merged => match step {
            Step::Merge | Step::HookMerge { .. } => combined_next(holding, repository),
            Step::MainMerge => classified(holding, repository),
            Step::Existing
            | Step::SameTree
            | Step::Parent
            | Step::Member
            | Step::Head
            | Step::Upstream
            | Step::Base
            | Step::Checkout
            | Step::Brings
            | Step::Message
            | Step::Commit { .. }
            | Step::Advance
            | Step::MainCheckout
            | Step::HookCheckout
            | Step::Restore => unreachable!("merge terminal"),
        },
        Done::Brings { brings } => {
            assert_eq!(step, Step::Brings, "contribution terminal");
            commit_member(holding, repository, !brings)
        }
        Done::Message { message } => {
            assert!(step == Step::Message, "message terminal");
            if let Some(message) = message {
                let squash = &member(holding, repository).squash_message;
                let composed = temper_protocol_member_message::with_head_trailers(squash, &message);
                stack_mut(holding).squash_with_head_trailers = Some(composed);
            }
            next(repository, Step::Commit { squash: true })
        }
        Done::Committed { commit } => {
            let Step::Commit { squash } = step else { unreachable!("commit terminal") };
            let member = member(holding, repository).number;
            let stack = stack_mut(holding);
            stack.squash_with_head_trailers = None;
            stack.pending = Some(Combination::Combined { member, commit, squash, settled: stack.conflict.take() });
            next(repository, Step::Existing)
        }
        Done::Conflicted { files, cut, count, merge_hook_conflicted } => match step {
            Step::Merge | Step::MainMerge => {
                let branch = step == Step::MainMerge || stack(holding).parent == base;
                stack_mut(holding).conflict = Some(MemberConflict { branch, count, files, cut });
                if branch { classified(holding, repository) } else { next(repository, Step::MainCheckout) }
            }
            Step::HookMerge { .. } => pre_merge::check_hook(repository, HookKind::Merge, merge_hook_conflicted),
            Step::Commit { .. } if stack(holding).conflict.is_some() => left(holding, repository, Some(Left::Failed)),
            Step::Commit { .. } => Next::Failed(crate::Failure::Transient),
            Step::Existing
            | Step::SameTree
            | Step::Parent
            | Step::Member
            | Step::Head
            | Step::Upstream
            | Step::Base
            | Step::Checkout
            | Step::Brings
            | Step::Message
            | Step::Advance
            | Step::MainCheckout
            | Step::HookCheckout
            | Step::Restore => unreachable!("merge conflicts precede commit"),
        },
        Done::DocumentFiles { .. }
        | Done::ChatFiles(_)
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::ParentUnreachable { .. }
        | Done::Looked { .. }
        | Done::IsAncestor { .. }
        | Done::CommitMessages { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected => unreachable!("candidate terminal"),
    }
}

fn classified(holding: &mut Holding, repository: u32) -> Next {
    if request(holding, repository).hooks.is_none() {
        left(holding, repository, None)
    } else if stack(holding).deadline_left {
        left(holding, repository, Some(Left::Deadline))
    } else {
        next(repository, Step::HookCheckout)
    }
}

pub(super) fn left(holding: &mut Holding, repository: u32, reason: Option<Left>) -> Next {
    let member = member(holding, repository).number;
    let stack = stack_mut(holding);
    let conflict = stack.conflict.take().expect("the conflict was classified before hooks");
    stack.deadline_left |= reason == Some(Left::Deadline);
    stack.squash_with_head_trailers = None;
    stack.outcomes.push(Combination::Conflict { member, conflict, left: reason }).expect("one outcome per member");
    next(repository, Step::Restore)
}

pub(super) fn combined_next(holding: &Holding, repository: u32) -> Next {
    let squash = member(holding, repository).squash;
    if squash && request(holding, repository).upstream.is_some() {
        next(repository, Step::Brings)
    } else {
        commit_member(holding, repository, squash)
    }
}

fn commit_member(holding: &Holding, repository: u32, squash: bool) -> Next {
    if squash && member(holding, repository).head_trailers {
        next(repository, Step::Message)
    } else {
        next(repository, Step::Commit { squash })
    }
}

fn finish_member(holding: &mut Holding, repository: u32, reuse: bool) -> Next {
    let stack = stack_mut(holding);
    let Combination::Combined { member, mut commit, squash, settled } = stack.pending.take().expect("pending prefix")
    else {
        unreachable!("only combined prefixes are pending")
    };
    if reuse {
        commit = stack.existing.expect("verified existing prefix");
    }
    stack.existing = None;
    stack.outcomes.push(Combination::Combined { member, commit, squash, settled }).expect("one outcome per member");
    stack.parent = commit;
    tips_mut(holding, repository).head = commit;
    next(repository, Step::Advance)
}

pub(super) fn fits(repository: &Repository, request: &CandidateSpec, limits: &crate::Limits) -> bool {
    if request.members.is_empty() || request.members.len() > 5 {
        return false;
    }
    if repository.prefixes.is_empty() {
        if request.members.len() != 1 || repository.push.is_none() {
            return false;
        }
    } else if repository.push.is_some() || repository.prefixes.len() != request.members.len() {
        return false;
    }
    for branch in &repository.prefixes {
        if !super::named(branch, limits) {
            return false;
        }
    }
    for member in &request.members {
        for message in [&member.message, &member.squash_message] {
            if message.is_empty() || len_u64(message.len()) > u64::from(limits.message_bytes) {
                return false;
            }
        }
    }
    true
}

pub(super) fn branch(holding: &Holding, repository: u32, member: u32) -> Box<[u8]> {
    let spec = nth(holding, repository);
    if spec.prefixes.is_empty() {
        spec.push.clone().expect("legacy prepare push")
    } else {
        spec.prefixes.get(skein_lib::usize_of(member)).expect("one branch per member").clone()
    }
}
fn combined(holding: &Holding, member: u32) -> Commit {
    match stack(holding).outcomes.get(member).expect("member in flight") {
        Combination::Combined { commit, .. } => *commit,
        Combination::Conflict { .. } => unreachable!("only combined members are pushed"),
    }
}

pub(super) fn push_from(
    holding: &Holding,
    id: skein_lib::Id<super::Hold>,
    push: super::Push,
    repository: u32,
    from: u32,
    env: &skein_lib::Env<crate::Limits>,
    out: &mut skein_lib::Queue<crate::Request>,
) -> super::State {
    let spec = nth(holding, repository);
    for member in from..stack(holding).outcomes.len() {
        match stack(holding).outcomes.get(member).expect("member") {
            Combination::Combined { commit, .. } => {
                if spec.admit {
                    return super::admission::read(
                        holding,
                        id,
                        push,
                        super::admission::Target::Prefix { repository, member },
                        *commit,
                        env,
                        out,
                    );
                }
                let op = Op::Create {
                    at: place(holding.disk, spec),
                    remote: spec.remote.clone(),
                    commit: *commit,
                    branch: branch(holding, repository, member),
                    identity: spec.identity,
                    account: spec.account,
                };
                super::io(id, op, env, out);
                return super::State::Pushing {
                    push,
                    step: super::PushStep::Prefix { repository, member },
                    asked: super::Asked::Nothing,
                };
            }
            Combination::Conflict { .. } => {}
        }
    }
    let mut landing = crate::Landing::Unchanged;
    for member in 0..stack(holding).outcomes.len() {
        match stack(holding).outcomes.get(member).expect("member") {
            Combination::Combined { commit, .. } => {
                landing = if spec.prefixes.is_empty() {
                    crate::Landing::Landed { commit: *commit }
                } else {
                    crate::Landing::Prefixes { commit: *commit, branch: branch(holding, repository, member) }
                };
            }
            Combination::Conflict { .. } => {}
        }
    }
    super::complete_push(holding, id, push, repository, landing, super::Asked::Nothing, env, out)
}

#[expect(clippy::too_many_arguments, reason = "prefix delivery carries the in-flight member and terminal")]
pub(super) fn pushed(
    holding: &Holding,
    id: skein_lib::Id<super::Hold>,
    push: super::Push,
    repository: u32,
    member: u32,
    asked: super::Asked,
    done: Done,
    failure: Option<Done>,
    env: &skein_lib::Env<crate::Limits>,
    out: &mut skein_lib::Queue<crate::Request>,
) -> super::State {
    let landing = if let Some(failure) = failure {
        match done {
            Done::Fetched { commit } if commit == combined(holding, member) => crate::Landing::Landed { commit },
            Done::Fetched { .. } | Done::Failed { .. } | Done::FailedWithOutput { .. } => {
                if let Done::Exists | Done::Rejected = failure {
                    crate::Landing::Moved
                } else {
                    super::failed_landing(failure)
                }
            }
            Done::Succeeded
            | Done::Committed { .. }
            | Done::Unchanged
            | Done::Exists
            | Done::Rejected
            | Done::DocumentFiles { .. }
            | Done::ChatFiles(_)
            | Done::InvalidDocuments(_)
            | Done::Results { .. }
            | Done::Paths { .. }
            | Done::ParentUnreachable { .. }
            | Done::Looked { .. }
            | Done::Message { .. }
            | Done::CommitMessages { .. }
            | Done::Replayed { .. }
            | Done::FinishHook { .. }
            | Done::Brings { .. }
            | Done::IsAncestor { .. }
            | Done::Merged
            | Done::Conflicted { .. } => unreachable!("prefix verification is a fetch"),
        }
    } else {
        match done {
            Done::Succeeded => crate::Landing::Landed { commit: combined(holding, member) },
            failure @ (Done::Exists
            | Done::Rejected
            | Done::Failed {
                fault:
                    crate::git::Fault::TimedOut
                    | crate::git::Fault::Broken
                    | crate::git::Fault::Unreachable
                    | crate::git::Fault::Cancelled,
            }
            | Done::FailedWithOutput {
                fault:
                    crate::git::Fault::TimedOut
                    | crate::git::Fault::Broken
                    | crate::git::Fault::Unreachable
                    | crate::git::Fault::Cancelled,
                ..
            }) => {
                let spec = nth(holding, repository);
                let op = Op::Fetch {
                    at: place(holding.disk, spec),
                    store: borrowed(holding, repository).token,
                    remote: spec.remote.clone(),
                    want: Want::Branch { branch: branch(holding, repository, member) },
                    into: Into::Fetched,
                    identity: spec.identity,
                    account: spec.account,
                };
                super::io(id, op, env, out);
                return super::State::Pushing {
                    push,
                    step: super::PushStep::VerifyPrefix { repository, member, failure: Box::new(failure) },
                    asked,
                };
            }
            failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. }) => super::failed_landing(failure),
            Done::Fetched { .. }
            | Done::Committed { .. }
            | Done::Unchanged
            | Done::DocumentFiles { .. }
            | Done::ChatFiles(_)
            | Done::InvalidDocuments(_)
            | Done::Results { .. }
            | Done::Paths { .. }
            | Done::ParentUnreachable { .. }
            | Done::Looked { .. }
            | Done::Message { .. }
            | Done::CommitMessages { .. }
            | Done::Replayed { .. }
            | Done::FinishHook { .. }
            | Done::Brings { .. }
            | Done::IsAncestor { .. }
            | Done::Merged
            | Done::Conflicted { .. } => unreachable!("prefix push terminal"),
        }
    };
    let landing = if let crate::Landing::Landed { .. } = landing {
        if asked == super::Asked::Nothing {
            return push_from(holding, id, push, repository, super::after(member), env, out);
        }
        crate::Landing::Aborted
    } else {
        landing
    };
    super::complete_push(holding, id, push, repository, landing, asked, env, out)
}
