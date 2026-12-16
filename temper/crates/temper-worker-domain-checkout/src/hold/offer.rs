//! The preflight and the separately admitted offer ref of a checked copy delivery
//! (temper/docs/design/domain/copies/offers.md, 2).
use super::{
    Asked, Hold, Holding, Push, PushStep, State, To, admission, answer, complete_push, count, documents,
    failed_landing, io, nth, place, tips,
};
use crate::git::{Done, Fault, Op};
use crate::{Landing, Limits, Offer, Outcome, Request, goals};
use alloc::boxed::Box;
use skein_lib::{Env, Id, Queue};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Step {
    Hook { copy_moved: bool },
    Push { offer: Offer, copy_moved: bool },
    Verify { offer: Offer, copy_moved: bool, failure: Box<Done> },
}

pub(super) fn checked(holding: &Holding, to: &To, repository: u32) -> bool {
    if let To::Branches { .. } = to { nth(holding, repository).offer.is_some() } else { false }
}

/// Check the requested way before scanning documents or committing the copy.
pub(super) fn preflight(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    if let To::Branches { way, .. } = &push.to {
        for (index, item) in holding.repositories.iter().enumerate() {
            if let Some(target) = &item.offer {
                let repository = count(index);
                out.push(Request::CheckOfferWay {
                    client: holding.client,
                    hold: id.token(),
                    repository,
                    branch: target.branch.clone(),
                    way: way.clone(),
                });
                return State::Pushing { push, step: PushStep::CheckOfferWay { repository }, asked: Asked::Nothing };
            }
        }
    }
    documents::begin(holding, id, push, env, out)
}

/// Deliver the engine's exact words against the copy; nothing else was written.
pub(super) fn refused(
    holding: &Holding,
    mut push: Push,
    repository: u32,
    words: Box<[u8]>,
    out: &mut Queue<Request>,
) -> State {
    let mut why = Some(words);
    for index in 0..count(holding.repositories.len()) {
        let landing = if index == repository {
            Landing::Unadmitted { words: why.take().expect("one copy refusal") }
        } else {
            Landing::Unchanged
        };
        push.landings.push(landing).expect("room for each repository's landing");
    }
    answer(holding.client, &push.to, Outcome::Pushed { landings: push.landings.into_boxed(), documents: None }, out);
    State::Ready
}

#[expect(clippy::too_many_arguments, reason = "the offer starts with the copy push outcome and its hold")]
pub(super) fn begin(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    repository: u32,
    copy_moved: bool,
    asked: Asked,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    if asked != Asked::Nothing {
        return complete_push(holding, id, push, repository, Landing::Aborted, asked, env, out);
    }
    let spec = nth(holding, repository);
    let commit = tips(holding, repository).head;
    io(id, Op::FinishHook { at: place(holding.disk, spec), commit }, env, out);
    State::Pushing { push, step: PushStep::Offer { repository, step: Step::Hook { copy_moved } }, asked }
}

#[expect(clippy::too_many_arguments, reason = "the offer terminal takes the pending push and its step")]
pub(super) fn after(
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
    let commit = tips(holding, repository).head;
    let landing = match (step, done) {
        (Step::Hook { copy_moved }, Done::FinishHook { finish, hook, .. }) => {
            if asked == Asked::Nothing {
                return admission::read(
                    holding,
                    id,
                    push,
                    admission::Target::Offer { repository, finish, hook, goals: read_goals(holding), copy_moved },
                    commit,
                    env,
                    out,
                );
            }
            Landing::Aborted
        }
        (Step::Push { offer, copy_moved }, Done::Succeeded) => landed(holding, repository, commit, offer, copy_moved),
        (Step::Verify { offer, copy_moved, .. }, Done::Fetched { commit: found }) if commit == found => {
            landed(holding, repository, commit, offer, copy_moved)
        }
        (
            Step::Push { offer, copy_moved },
            failure @ (Done::Failed { fault: Fault::TimedOut | Fault::Unreachable | Fault::Broken | Fault::Cancelled }
            | Done::FailedWithOutput {
                fault: Fault::TimedOut | Fault::Unreachable | Fault::Broken | Fault::Cancelled,
                ..
            }),
        ) => {
            let spec = nth(holding, repository);
            let branch = spec.offer.as_ref().expect("offer target").branch.clone();
            io(id, admission::fetch(holding, repository, branch), env, out);
            return State::Pushing {
                push,
                step: PushStep::Offer {
                    repository,
                    step: Step::Verify { offer, copy_moved, failure: Box::new(failure) },
                },
                asked,
            };
        }
        (Step::Verify { failure, .. }, _) => failed_landing(*failure),
        (Step::Push { .. }, Done::Rejected | Done::Exists) => Landing::Moved,
        (Step::Push { .. } | Step::Hook { .. }, failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. })) => {
            failed_landing(failure)
        }
        (Step::Hook { .. }, Done::Rejected | Done::Exists | Done::Succeeded)
        | (
            Step::Hook { .. } | Step::Push { .. },
            Done::Fetched { .. }
            | Done::Committed { .. }
            | Done::Unchanged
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
            | Done::Conflicted { .. }
            | Done::Replayed { .. },
        )
        | (Step::Push { .. }, Done::FinishHook { .. }) => unreachable!("each offer step has its own terminals"),
    };
    complete_push(holding, id, push, repository, landing, asked, env, out)
}

fn read_goals(holding: &Holding) -> goals::Delivery {
    if let Some(documents) = &holding.documents {
        // A delivery reaches the offer only after its documents save settles.
        for file in &documents.files {
            if file.name.as_ref() == goals::FILE {
                return match goals::read(&file.bytes) {
                    Ok(read) => goals::Delivery::Read(read),
                    Err(fault) => goals::Delivery::Fault(fault),
                };
            }
        }
    }
    goals::Delivery::None
}

fn landed(
    holding: &mut Holding,
    repository: u32,
    commit: crate::git::Commit,
    offer: Offer,
    copy_moved: bool,
) -> Landing {
    let spec = holding.repositories.get_mut(skein_lib::usize_of(repository)).expect("the offer's repository");
    spec.offer.as_mut().expect("offer target").expected = Some(commit);
    Landing::Offered { commit, offer, copy_moved }
}
