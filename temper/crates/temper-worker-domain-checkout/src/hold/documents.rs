//! Documents prepare and write steps, in the hold's own operation lane.
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, Id, Queue, Writer};

use crate::{
    Admission, Landing, Limits, Request,
    documents::{self, File, Item, Operation, Saved},
    git::{Commit, Done, Fault, Missing, Op},
};

use super::{
    Asked, Hold, Holding, Next, Push, PushStep, State, To, admission, borrowed, end_push, failed_landing, io, push_from,
};

#[derive(Debug)]
pub(super) struct Held {
    pub(super) item: Box<Item>,
    pub(super) head: Option<Commit>,
    pub(super) files: Box<[File]>,
    pub(super) prepared: bool,
}

impl Held {
    pub(super) fn new(item: Box<Item>) -> Self {
        Self { head: item.start, item, files: Box::new([]), prepared: false }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Step {
    Scan,
    Commit { files: Box<[File]> },
    Admit { files: Box<[File]>, commit: Commit },
    Push { files: Box<[File]>, commit: Commit },
    Verify { files: Box<[File]>, commit: Commit, failure: Box<Done> },
    Tell { files: Box<[File]> },
}

fn store(holding: &Holding) -> &crate::cache::Borrowed {
    borrowed(holding, super::count(holding.repositories.len()))
}

fn held(holding: &Holding) -> &Held {
    holding.documents.as_deref().expect("documents in this hold")
}

impl Held {
    fn write_ref(&self) -> &[u8] {
        self.item.destination.as_deref().unwrap_or(&self.item.reference)
    }

    fn lease(&self) -> Option<Commit> {
        if self.item.destination.is_some() { None } else { self.head }
    }

    fn source_head(&self) -> Option<Commit> {
        if self.item.destination.is_some() { self.head } else { None }
    }
}

fn op(holding: &Holding, operation: Operation) -> Op {
    let item = &held(holding).item;
    Op::Documents {
        at: documents::Place {
            workspace: holding.disk,
            store: store(holding).token,
            name: item.name.clone(),
            git: item.git.clone(),
        },
        operation: Box::new(operation),
    }
}

pub(super) fn prepare(holding: &Holding) -> Op {
    let documents = held(holding);
    let item = &documents.item;
    op(
        holding,
        match documents.head {
            Some(start) => Operation::Prepare {
                start,
                remote: item.remote.clone(),
                reference: item.reference.clone(),
                identity: item.identity,
                account: item.account,
            },
            None => Operation::Empty,
        },
    )
}

pub(super) fn prepared(holding: &mut Holding, done: Done) -> Next {
    match done {
        Done::DocumentFiles { files } => {
            let documents = holding.documents.as_deref_mut().expect("documents in this hold");
            documents.files = files;
            documents.prepared = true;
            Next::Ready { pack_from: 0 }
        }
        Done::Failed { fault } | Done::FailedWithOutput { fault, .. } => Next::Failed(super::failure(
            super::count(holding.repositories.len()),
            if let Fault::Missing { missing: Missing::Branch } = fault {
                Fault::Missing { missing: Missing::Commit }
            } else {
                fault
            },
        )),
        other @ (Done::ChatFiles(_)
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::ParentUnreachable { .. }
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Looked { .. }
        | Done::IsAncestor { .. }
        | Done::Message { .. }
        | Done::CommitMessages { .. }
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
        | Done::Rejected) => unreachable!("documents prepare ended with {other:?}"),
    }
}

pub(super) fn begin(holding: &Holding, id: Id<Hold>, push: Push, env: &Env<Limits>, out: &mut Queue<Request>) -> State {
    if let Some(documents) = &holding.documents
        && documents.prepared
        && documents.item.writable
        && !holding.recovering
    {
        return run(id, push, Step::Scan, op(holding, Operation::Scan), Asked::Nothing, env, out);
    }
    push_from(holding, id, push, 0, env, out)
}

#[expect(clippy::too_many_arguments, reason = "the admission cell takes the state and its answer")]
pub(super) fn answer(
    holding: &Holding,
    id: Id<Hold>,
    push: Push,
    step: Step,
    asked: Asked,
    answer: Result<(), Box<[u8]>>,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let Step::Admit { files, commit } = step else { unreachable!("admission step") };
    let documents = held(holding);
    let item = &documents.item;
    match answer {
        Ok(()) => run(
            id,
            push,
            Step::Push { files, commit },
            op(
                holding,
                Operation::Push {
                    reference: documents.write_ref().into(),
                    remote: item.remote.clone(),
                    commit,
                    expected: documents.lease(),
                    identity: item.identity,
                    account: item.account,
                },
            ),
            asked,
            env,
            out,
        ),
        Err(why) => finish(
            holding,
            id,
            push,
            landing(Landing::Unadmitted { words: admission::refusal(documents.write_ref(), &why) }),
            asked,
            env,
            out,
        ),
    }
}

#[expect(clippy::too_many_arguments, reason = "the push cell takes the state and its terminal")]
pub(super) fn pushed(
    holding: &mut Holding,
    id: Id<Hold>,
    push: Push,
    step: Step,
    asked: Asked,
    done: Done,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let documents = held(holding);
    let item = &documents.item;
    let phase = if saving(&push.to) { crate::DocumentsSavePhase::RunEnd } else { crate::DocumentsSavePhase::Delivery };
    let (saved, files) = match (step, done) {
        (Step::Scan, Done::InvalidDocuments(invalid)) => (Saved::Invalid(invalid), None),
        // An unchanged scan can tell without an admission. Unlike a write's
        // settlement, that would start a new step.
        (Step::Scan, Done::DocumentFiles { files })
            if files == documents.files && asked == Asked::Nothing && push.expired(env.now) =>
        {
            return super::deadline_refused(holding, push, true, asked, out);
        }
        (Step::Scan, Done::DocumentFiles { files }) if files == documents.files => {
            let tell = if phase == crate::DocumentsSavePhase::Delivery && asked == Asked::Nothing {
                Some(Box::<[File]>::from([]))
            } else {
                None
            };
            (landing(Landing::Unchanged), tell)
        }
        (Step::Scan, Done::DocumentFiles { files }) if asked == Asked::Nothing => {
            let title = title(item, &push.to);
            return run(
                id,
                push,
                Step::Commit { files: files.clone() },
                op(holding, Operation::Commit { parent: documents.head, files, title, identity: item.identity }),
                asked,
                env,
                out,
            );
        }
        (Step::Commit { files }, Done::Committed { commit }) if asked == Asked::Nothing => {
            let changes = documents::compare(&documents.files, &files);
            admission::ask_with(
                holding,
                id,
                super::count(holding.repositories.len()),
                documents.write_ref().into(),
                documents.lease(),
                commit,
                Admission::Documents { change: changes, parent: documents.source_head() },
                out,
            );
            return State::Pushing { push, step: PushStep::Documents(Step::Admit { files, commit }), asked };
        }
        (Step::Scan, Done::DocumentFiles { .. }) | (Step::Commit { .. }, Done::Committed { .. }) => {
            (landing(Landing::Aborted), None)
        }
        (Step::Push { files, commit }, Done::Succeeded) => (landing(Landing::Landed { commit }), Some(files)),
        (Step::Push { .. }, Done::Rejected) => (landing(Landing::Moved), Some(Box::<[File]>::from([]))),
        (Step::Push { files, commit }, failure @ (Done::Failed { fault } | Done::FailedWithOutput { fault, .. }))
            if uncertain(fault) =>
        {
            return run(
                id,
                push,
                Step::Verify { files, commit, failure: Box::new(failure) },
                op(
                    holding,
                    Operation::Tip {
                        reference: documents.write_ref().into(),
                        remote: item.remote.clone(),
                        identity: item.identity,
                        account: item.account,
                    },
                ),
                asked,
                env,
                out,
            );
        }
        (Step::Verify { files, commit, .. }, Done::Fetched { commit: tip }) if commit == tip => {
            (landing(Landing::Landed { commit }), Some(files))
        }
        (Step::Verify { failure, .. }, Done::Fetched { .. } | Done::Failed { .. } | Done::FailedWithOutput { .. }) => {
            (landing(failed_landing(*failure)), Some(Box::<[File]>::from([])))
        }
        (Step::Push { .. }, failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. })) => {
            (landing(failed_landing(failure)), Some(Box::<[File]>::from([])))
        }
        (Step::Scan | Step::Commit { .. }, failure @ (Done::Failed { .. } | Done::FailedWithOutput { .. })) => {
            (landing(failed_landing(failure)), None)
        }
        (step, other) => unreachable!("documents {step:?} ended with {other:?}"),
    };
    if let Some(files) = files {
        let Saved::Landing(outcome) = &saved else { unreachable!("only a save outcome is told") };
        out.push(Request::TellDocuments { client: holding.client, hold: id.token(), outcome: outcome.clone(), phase });
        let mut push = push;
        push.documents = Some(Box::new(saved));
        State::Pushing { push, step: PushStep::Documents(Step::Tell { files }), asked }
    } else {
        finish(holding, id, push, saved, asked, env, out)
    }
}

#[expect(clippy::too_many_arguments, reason = "the settlement cell restores the write only after its engine answer")]
pub(super) fn told(
    holding: &mut Holding,
    id: Id<Hold>,
    mut push: Push,
    files: Box<[File]>,
    asked: Asked,
    answer: Result<(), Box<[u8]>>,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    match answer {
        Ok(()) => {
            let saved = push.documents.take().expect("outcome being told");
            if let Saved::Landing(landing) = saved.as_ref()
                && let Landing::Landed { commit } = landing.as_ref()
            {
                let documents = holding.documents.as_deref_mut().expect("documents in this hold");
                if let Some(destination) = documents.item.destination.take() {
                    documents.item.reference = destination;
                }
                documents.head = Some(*commit);
                documents.files = files;
            }
            finish(holding, id, push, *saved, asked, env, out)
        }
        Err(words) => {
            push.documents = Some(Box::new(Saved::Untold { words }));
            let asked = if asked == Asked::Nothing { Asked::Abort } else { asked };
            end_push(holding, push, asked, out)
        }
    }
}

const fn uncertain(fault: Fault) -> bool {
    match fault {
        Fault::Missing { .. } | Fault::Refused | Fault::Workflows => false,
        Fault::Unreachable | Fault::Broken | Fault::TimedOut | Fault::Cancelled => true,
    }
}

fn finish(
    holding: &Holding,
    id: Id<Hold>,
    mut push: Push,
    saved: Saved,
    asked: Asked,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let succeeded = if let Saved::Landing(landing) = &saved {
        match landing.as_ref() {
            Landing::Landed { .. } | Landing::Unchanged => true,
            Landing::Moved
            | Landing::Failed
            | Landing::Refused
            | Landing::Aborted
            | Landing::Unadmitted { .. }
            | Landing::Explained { .. }
            | Landing::CaughtUp { .. }
            | Landing::CaughtUpSaved { .. }
            | Landing::CaughtUpConflict { .. }
            | Landing::DesignMerged { .. }
            | Landing::DesignConflict { .. }
            | Landing::DesignCode { .. }
            | Landing::DesignMoving
            | Landing::DesignUnchecked
            | Landing::Conflicted { .. }
            | Landing::Prefixes { .. }
            | Landing::Offered { .. }
            | Landing::OfferStanding { .. } => false,
        }
    } else {
        false
    };
    push.documents = Some(Box::new(saved));
    match asked {
        Asked::Nothing if succeeded || saving(&push.to) => push_from(holding, id, push, 0, env, out),
        Asked::Nothing => end_push(holding, push, Asked::Abort, out),
        Asked::Abort | Asked::Release => end_push(holding, push, asked, out),
    }
}

fn run(
    id: Id<Hold>,
    push: Push,
    step: Step,
    op: Op,
    asked: Asked,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    io(id, op, env, out);
    State::Pushing { push, step: PushStep::Documents(step), asked }
}

fn landing(landing: Landing) -> Saved {
    Saved::Landing(Box::new(landing))
}

const fn saving(to: &To) -> bool {
    match to {
        To::Saved => true,
        To::Branches { .. } | To::Unchecked { .. } => false,
    }
}

fn title(item: &Item, to: &To) -> Box<[u8]> {
    let task = Decimal::of(item.task);
    let run = Decimal::of(item.run);
    let end: &[u8] = match to {
        To::Saved => b" as it ended",
        To::Branches { .. } | To::Unchecked { .. } => b" as it delivered",
    };
    let parts = [b"Documents of task ".as_slice(), task.as_bytes(), b", saved by run ", run.as_bytes(), end];
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("two numbers and fixed words");
    }
    let mut words = Writer::new(size);
    for part in parts {
        words.put(part).expect("measured subject");
    }
    words.finish()
}
