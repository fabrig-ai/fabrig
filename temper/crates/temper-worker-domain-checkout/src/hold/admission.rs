//! The destination read and lease for a push the engine must admit
//! (temper/docs/design/domain/worker/checkouts-push.md, 1).
use super::{
    Asked, Hold, Holding, Push, PushStep, State, To, borrowed, branch_of, candidate, claims, design, nth, place, tips,
};
use crate::git::{Commit, Done, Fault, Into, Missing, Op, Want};
use crate::{Admission, FinishHook, Landing, Limits, Message, Request, goals};
use alloc::boxed::Box;
use skein_lib::{Env, Id, Queue, Writer};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Target {
    Branch { repository: u32 },
    Offer { repository: u32, finish: FinishHook, hook: Option<Box<[u8]>>, goals: goals::Delivery, copy_moved: bool },
    Prefix { repository: u32, member: u32 },
    Design { delivery: design::Delivery },
}

impl Target {
    pub(super) const fn repository(&self) -> u32 {
        match self {
            Self::Branch { repository } | Self::Offer { repository, .. } | Self::Prefix { repository, .. } => {
                *repository
            }
            Self::Design { delivery } => delivery.repository,
        }
    }

    pub(super) fn branch(&self, holding: &Holding, to: &To) -> Box<[u8]> {
        match self {
            Self::Branch { repository } | Self::Design { delivery: design::Delivery { repository, .. } } => {
                branch_of(nth(holding, *repository), to)
            }
            Self::Offer { repository, .. } => {
                nth(holding, *repository).offer.as_ref().expect("offer destination").branch.clone()
            }
            Self::Prefix { repository, member } => candidate::branch(holding, *repository, *member),
        }
    }

    pub(super) fn step(&self) -> PushStep {
        match self {
            Self::Branch { repository } => PushStep::Push { repository: *repository },
            Self::Offer { .. } => unreachable!("an offer push carries the admitted offer"),
            Self::Prefix { repository, member } => PushStep::Prefix { repository: *repository, member: *member },
            Self::Design { delivery } => PushStep::Design { delivery: *delivery, step: design::Step::Push },
        }
    }
}

pub(super) fn read(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    target: Target,
    commit: Commit,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    super::io(id, fetch(holding, target.repository(), target.branch(holding, &push.to)), env, out);
    State::Pushing { push, step: PushStep::ReadPush { target, commit }, asked: Asked::Nothing }
}

pub(super) fn fetch(holding: &Holding, repository: u32, branch: Box<[u8]>) -> Op {
    let spec = nth(holding, repository);
    Op::Fetch {
        at: place(holding.disk, spec),
        store: borrowed(holding, repository).token,
        remote: spec.remote.clone(),
        want: Want::Branch { branch },
        into: Into::Fetched,
        identity: spec.identity,
        account: spec.account,
    }
}

#[expect(clippy::too_many_arguments, reason = "the destination read carries the pending push and terminal")]
pub(super) fn read_done(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    target: Target,
    commit: Commit,
    asked: Asked,
    done: Done,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    if asked != Asked::Nothing {
        return super::end_push(holding, push, asked, out);
    }
    let repository = target.repository();
    let expected = match done {
        Done::Fetched { commit } => Some(commit),
        Done::Failed { fault: Fault::Missing { missing: Missing::Branch } }
        | Done::FailedWithOutput { fault: Fault::Missing { missing: Missing::Branch }, .. } => None,
        failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. }) => {
            return super::complete_push(
                holding,
                id,
                push,
                repository,
                super::failed_landing(failure),
                asked,
                env,
                out,
            );
        }
        Done::Succeeded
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
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Brings { .. }
        | Done::IsAncestor { .. }
        | Done::Merged
        | Done::Conflicted { .. } => {
            unreachable!("a destination read ends as a fetch")
        }
    };
    match target {
        Target::Prefix { member, .. } if expected == Some(commit) => {
            // This prefix is already on its branch. No write is needed.
            candidate::push_from(holding, id, push, repository, super::after(member), env, out)
        }
        Target::Prefix { .. } if expected.is_some() => {
            super::complete_push(holding, id, push, repository, Landing::Moved, asked, env, out)
        }
        Target::Branch { .. } if guarded(&push.to, holding, repository, expected) => {
            super::complete_push(holding, id, push, repository, Landing::Moved, asked, env, out)
        }
        Target::Offer { .. }
            if nth(holding, repository).offer.as_ref().expect("offer destination").expected != expected =>
        {
            super::complete_push(holding, id, push, repository, Landing::Moved, asked, env, out)
        }
        Target::Branch { .. }
            if let To::Branches { claim: true, .. } = push.to
                && !nth(holding, repository).copy
                && let Some(&pin) = holding.pins.get(&repository) =>
        {
            claims::read(holding, id, push, (repository, commit, expected), pin, env, out)
        }
        Target::Branch { .. } | Target::Offer { .. } | Target::Prefix { .. } => {
            request(holding, id, push, target, commit, expected, out)
        }
        Target::Design { .. } => unreachable!("a design delivery takes the tip it already fetched"),
    }
}

fn guarded(to: &To, holding: &Holding, repository: u32, found: Option<Commit>) -> bool {
    let expected = match to {
        To::Saved if !nth(holding, repository).copy => return false,
        To::Saved => tips(holding, repository).expected.or(nth(holding, repository).expected),
        To::Branches { .. } | To::Unchecked { .. } => tips(holding, repository).expected,
    };
    expected.is_some() && found != expected
}

pub(super) fn request(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    mut target: Target,
    commit: Commit,
    expected: Option<Commit>,
    out: &mut Queue<Request>,
) -> State {
    let admission = match &mut target {
        Target::Offer { finish, hook, goals, .. } => Admission::Offer {
            goals: core::mem::replace(goals, goals::Delivery::NotRead),
            message: Message { title: push.message.title.clone(), body: push.message.body.clone() },
            finish: *finish,
            hook: hook.take(),
            way: match &push.to {
                To::Branches { way, .. } => way.clone(),
                To::Saved | To::Unchecked { .. } => unreachable!("only checked delivery can offer"),
            },
        },
        Target::Branch { .. } | Target::Prefix { .. } | Target::Design { .. } => Admission::Ordinary,
    };
    ask_for(holding, id, push, target, (commit, expected), admission, out)
}

pub(super) fn ask_for(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    target: Target,
    (commit, expected): (Commit, Option<Commit>),
    admission: Admission,
    out: &mut Queue<Request>,
) -> State {
    ask_with(holding, id, target.repository(), target.branch(holding, &push.to), expected, commit, admission, out);
    State::Pushing { push, step: PushStep::AdmitPush { target, commit, expected }, asked: Asked::Nothing }
}

pub(super) fn ask(
    holding: &Holding,
    id: Id<Hold>,
    repository: u32,
    branch: Box<[u8]>,
    expected: Option<Commit>,
    commit: Commit,
    out: &mut Queue<Request>,
) {
    ask_with(holding, id, repository, branch, expected, commit, Admission::Ordinary, out);
}

#[expect(clippy::too_many_arguments, reason = "the proposed write names its client, ref, heads and admission facts")]
pub(super) fn ask_with(
    holding: &Holding,
    id: Id<Hold>,
    repository: u32,
    branch: Box<[u8]>,
    expected: Option<Commit>,
    commit: Commit,
    admission: Admission,
    out: &mut Queue<Request>,
) {
    out.push(Request::AdmitPush {
        client: holding.client,
        hold: id.token(),
        repository,
        branch,
        expected,
        commit,
        admission,
    });
}

/// A branch that was absent must still be absent. The existing create
/// operation has that lease; the ordinary push with no expected head does not.
pub(super) fn leased_op(
    holding: &Holding,
    repository: u32,
    branch: Box<[u8]>,
    commit: Commit,
    expected: Option<Commit>,
) -> Op {
    let spec = nth(holding, repository);
    let at = place(holding.disk, spec);
    let remote = spec.remote.clone();
    let identity = spec.identity;
    let account = spec.account;
    match expected {
        Some(_) => Op::Push {
            at,
            remote,
            commit,
            branch,
            expected,
            rewind: false,
            lazy_blobs: super::head::lazy_blobs(spec),
            identity,
            account,
        },
        None => Op::Create { at, remote, commit, branch, identity, account },
    }
}

pub(super) fn refusal(branch: &[u8], why: &[u8]) -> Box<[u8]> {
    let parts: [&[u8]; 4] = [b"temper did not admit the push to ", branch, b": ", why];
    let mut len = 0_usize;
    for part in parts {
        len = len.saturating_add(part.len());
    }
    // Keep the beginning so the operation and destination survive a long reason.
    let mut room = len.min(crate::git::PushDiagnostic::CAPACITY);
    let mut text = Writer::new(room);
    for part in parts {
        let take = room.min(part.len());
        text.put(part.get(..take).expect("bounded part")).expect("measured refusal");
        room = room.checked_sub(take).expect("part fits the remaining room");
    }
    text.finish()
}
