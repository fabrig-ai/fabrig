//! Read a checked change's claims, merge base and finish hook before admitting its push
//! (temper/docs/design/domain/finding-proofs.md, 3–4, 6; temper/docs/design/domain/worker/checkouts-push.md, 1).
use super::{Asked, Hold, Holding, Push, PushStep, State, admission, complete_push, end_push, io, nth, place};
use crate::git::{Commit, Done, Op};
use crate::{Admission, AdmitClaims, ClaimLine, Landing, Limits, Request};
use alloc::boxed::Box;
use skein_lib::{Env, Id, List, Queue};
use temper_protocol_member_message::{ClaimLineRead, all_trailers, claim_line};

const PAST_HISTORY: &[u8] = b"the change's claims: its commits are past what the worker reads";
const PAST_LINES: &[u8] = b"the change's claims: more than 64 finding lines in its commits";
const PAST_REVERTS: &[u8] = b"the change's claims: more than 16 reverted commits";

pub(super) fn read(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    (repository, commit, expected): (u32, Commit, Option<Commit>),
    pin: Commit,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let at = place(holding.disk, nth(holding, repository));
    io(id, Op::CommitMessages { at, pin, commit }, env, out);
    State::Pushing { push, step: PushStep::ReadClaims { repository, commit, expected }, asked: Asked::Nothing }
}

#[expect(clippy::too_many_arguments, reason = "the history read settles the proposed push and its lease")]
pub(super) fn after(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    (repository, commit, expected): (u32, Commit, Option<Commit>),
    asked: Asked,
    done: Done,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    if asked != Asked::Nothing {
        return end_push(holding, push, asked, out);
    }
    let target = admission::Target::Branch { repository };
    let why = match done {
        Done::CommitMessages { base, messages: Some(messages) } => match collect(&messages) {
            Ok(claims) => {
                let at = place(holding.disk, nth(holding, repository));
                io(id, Op::FinishHook { at, commit }, env, out);
                return State::Pushing {
                    push,
                    step: PushStep::ReadFinish { repository, commit, expected, merge_base: base, claims },
                    asked,
                };
            }
            Err(why) => why,
        },
        Done::CommitMessages { messages: None, .. } => PAST_HISTORY,
        failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. }) => {
            return complete_push(holding, id, push, repository, super::failed_landing(failure), asked, env, out);
        }
        Done::ChatFiles(_)
        | Done::DocumentFiles { .. }
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::ParentUnreachable { .. }
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Looked { .. }
        | Done::IsAncestor { .. }
        | Done::Message { .. }
        | Done::Brings { .. }
        | Done::Merged
        | Done::Conflicted { .. }
        | Done::Succeeded
        | Done::Fetched { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected => unreachable!("a history read has its own terminals"),
    };
    let words = admission::refusal(&target.branch(holding, &push.to), why);
    complete_push(holding, id, push, repository, Landing::Unadmitted { words }, asked, env, out)
}

#[expect(clippy::too_many_arguments, reason = "the hook read completes the proposed push's admission facts")]
pub(super) fn after_hook(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    (repository, commit, expected): (u32, Commit, Option<Commit>),
    (merge_base, claims): (Commit, AdmitClaims),
    asked: Asked,
    done: Done,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    if asked != Asked::Nothing {
        return end_push(holding, push, asked, out);
    }
    match done {
        Done::FinishHook { present, .. } => admission::ask_for(
            holding,
            id,
            push,
            admission::Target::Branch { repository },
            (commit, expected),
            Admission::Checked { claims, merge_base, finish_hook: present },
            out,
        ),
        failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. }) => {
            complete_push(holding, id, push, repository, super::failed_landing(failure), asked, env, out)
        }
        Done::ChatFiles(_)
        | Done::DocumentFiles { .. }
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::ParentUnreachable { .. }
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Looked { .. }
        | Done::IsAncestor { .. }
        | Done::Message { .. }
        | Done::Brings { .. }
        | Done::Merged
        | Done::Conflicted { .. }
        | Done::Succeeded
        | Done::Fetched { .. }
        | Done::Replayed { .. }
        | Done::CommitMessages { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists
        | Done::Rejected => unreachable!("a finish hook read has its own terminals"),
    }
}

fn collect(messages: &[Box<[u8]>]) -> Result<AdmitClaims, &'static [u8]> {
    let mut lines = List::with_capacity(64);
    let mut reverts = List::with_capacity(16);
    for message in messages {
        let trailers = all_trailers(message);
        read_lines(&trailers, &mut lines, &mut reverts, true)?;
        read_lines(message, &mut lines, &mut reverts, false)?;
    }
    Ok(AdmitClaims { lines: lines.into_boxed(), reverts: reverts.into_boxed() })
}

fn read_lines(
    message: &[u8],
    lines: &mut List<ClaimLine>,
    reverts: &mut List<[u8; 32]>,
    trailers: bool,
) -> Result<(), &'static [u8]> {
    let mut start = 0;
    for (end, &byte) in message.iter().chain(b"\n").enumerate() {
        if byte != b'\n' {
            continue;
        }
        let line = message.get(start..end).expect("bytes between line feeds");
        start = end.checked_add(1).expect("line end");
        if !trailers {
            if line.starts_with(b"This reverts commit ")
                && let Some(ClaimLineRead::Reverts(commit)) = claim_line(line)
                && !reverts.as_slice().contains(&commit)
                && reverts.push(commit).is_err()
            {
                return Err(PAST_REVERTS);
            }
            continue;
        }
        let line = match claim_line(line) {
            Some(ClaimLineRead::Fixes(finding)) => ClaimLine { finding, test: None },
            Some(ClaimLineRead::Test { finding, test }) => ClaimLine { finding, test: Some(test) },
            None | Some(ClaimLineRead::Reverts(_)) => continue,
        };
        if !lines.as_slice().contains(&line) && lines.push(line).is_err() {
            return Err(PAST_LINES);
        }
    }
    Ok(())
}
