//! Resolve the owners of one notes page and answer the application's walk
//! (jig/docs/design/domain/engine/briefs.md, 2.3).

use super::route_notes;
use crate::engine::{Peer, Request, application, store};
use crate::routing::Work;
use crate::{Core, Limits, Output, Record};
use alloc::boxed::Box;
use application::EraseCharterNotesFailure as Failure;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Token};

#[derive(Hash, Debug)]
pub(crate) struct Erasure {
    waiting: Option<Waiting>,
    page: Option<Page>,
}

#[derive(Hash, Debug)]
struct Waiting {
    owner: Token,
    charter: u32,
}

#[derive(Hash, Debug)]
struct Page {
    owner: Token,
    charter: u32,
    scopes: List<notes::Scope>,
    at: u32,
    matched: List<notes::Scope>,
}

impl Erasure {
    pub(crate) const fn new() -> Self {
        Self { waiting: None, page: None }
    }

    pub(super) fn waiting(&self) -> bool {
        self.waiting.is_some()
    }
}

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    owner: Token,
    charter: u32,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let why = if core.stopping() {
        Failure::Stopping
    } else if core.charter_notes.waiting() {
        Failure::Busy
    } else if core.notes.busy() {
        core.charter_notes.waiting = Some(Waiting { owner, charter });
        return out;
    } else {
        return route_notes(core, env, work, notes::Event::EraseCharter { owner, charter });
    };
    report(&mut out, owner, notes::Erased { scopes: 0, notes: 0 }, Err(why));
    out
}

pub(crate) fn resume(core: &mut Core, work: &mut Queue<Work>) -> bool {
    if core.notes.busy() || core.stopping() {
        return false;
    }
    let Some(Waiting { owner, charter }) = core.charter_notes.waiting.take() else { return false };
    work.push(Work::Notes(notes::Event::EraseCharter { owner, charter }));
    true
}

pub(crate) fn stop_waiting(core: &mut Core, out: &mut Queue<Output>) {
    if let Some(waiting) = core.charter_notes.waiting.take() {
        report(out, waiting.owner, notes::Erased { scopes: 0, notes: 0 }, Err(Failure::Stopping));
    }
}

pub(super) fn lines_loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    owner: Token,
    result: store::Answer,
) -> Queue<Output> {
    let why = if core.stopping() {
        Failure::Stopping
    } else {
        match result {
            store::Answer::Failed(why) => Failure::Load(why),
            answer @ (store::Answer::Rows(_) | store::Answer::Cut { .. } | store::Answer::Output(_)) => {
                if let Some(event) = super::page(owner, answer, &env.limits.notes) {
                    return route_notes(core, env, work, event);
                }
                Failure::InvalidPage
            }
        }
    };
    let mut out = Queue::uncapped();
    failed(core, env, &mut out, owner, why);
    out
}

pub(super) fn check(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    owner: Token,
    charter: u32,
    scopes: List<notes::Scope>,
) {
    let matched = List::with_capacity(scopes.len());
    assert!(core.charter_notes.page.is_none(), "one page being checked");
    advance(core, env, work, out, Page { owner, charter, scopes, at: 0, matched });
}

fn advance(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, out: &mut Queue<Output>, mut page: Page) {
    for _ in page.at..page.scopes.len() {
        let (_, task) = goal(page.scopes.get(page.at).expect("one scope per check"));
        let Some(row) = core.tasks.task(task) else {
            core.loads.charter_task(&env.limits, page.owner, task, out);
            core.charter_notes.page = Some(page);
            return;
        };
        page.checked(Some(row));
    }
    work.push(Work::Notes(notes::Event::CharterMatched { owner: page.owner, scopes: page.matched }));
}

pub(crate) fn task_loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    owner: Token,
    answer: store::Answer,
) -> Queue<Output> {
    let mut page = core.charter_notes.page.take().expect("an ended task lookup has a notes page");
    assert!(page.owner == owner, "the lookup is for the current page");
    let (_, task) = goal(page.scopes.get(page.at).expect("lookup's scope"));
    let mut out = Queue::uncapped();
    if core.stopping() {
        failed(core, env, &mut out, owner, Failure::Stopping);
        return out;
    }
    match ended(answer, task) {
        Ok(row) => {
            page.checked(row.as_deref());
            advance(core, env, work, &mut out, page);
        }
        Err(why) => failed(core, env, &mut out, owner, why),
    }
    out
}

fn ended(answer: store::Answer, task: u64) -> Result<Option<Box<tasks::TaskRecord>>, Failure> {
    match answer {
        store::Answer::Failed(why) => Err(Failure::Load(why)),
        store::Answer::Rows(store::Rows::Records { records, more: false }) if records.len() <= 1 => {
            match records.into_iter().next() {
                None => Ok(None),
                Some(Record::Tasks(tasks::Stored::Ended(row))) if row.number == task => Ok(Some(row)),
                Some(_) => Err(Failure::InvalidPage),
            }
        }
        store::Answer::Rows(_) | store::Answer::Cut { .. } | store::Answer::Output(_) => Err(Failure::InvalidPage),
    }
}

impl Page {
    fn checked(&mut self, row: Option<&tasks::TaskRecord>) {
        let scope = self.scopes.get(self.at).expect("checked scope on this page");
        let (project, _) = goal(scope);
        if let Some(row) = row
            && row.project == project
            && row.executor() == (tasks::Executor::Agent { charter: self.charter })
        {
            self.matched.push(scope.clone()).expect("subset of the page's scopes");
        }
        self.at = self.at.checked_add(1).expect("bounded page");
    }
}

fn goal(scope: &notes::Scope) -> (u32, u64) {
    match scope {
        notes::Scope::Goal { project, goal } => (*project, *goal),
        notes::Scope::Deployment
        | notes::Scope::Project { .. }
        | notes::Scope::Resources { .. }
        | notes::Scope::Party { .. } => {
            unreachable!("charter walk checks only goal scopes")
        }
    }
}

pub(crate) fn failed(core: &mut Core, env: &Env<Limits>, out: &mut Queue<Output>, owner: Token, why: Failure) {
    core.charter_notes.page = None;
    let mut child = Queue::uncapped();
    crate::routing::step::step_notes(core, env, notes::Event::LoadFailed { owner }, &mut child);
    let Some(notes::Request::CharterFinished { owner, erased, result: Err(notes::CharterRefusal::LoadFailed) }) =
        child.pop()
    else {
        unreachable!("failed charter walk returns its partial counts")
    };
    assert!(child.is_empty(), "one terminal per charter walk");
    report(out, owner, erased, Err(why));
}

pub(crate) fn report(out: &mut Queue<Output>, owner: Token, erased: notes::Erased, result: Result<(), Failure>) {
    out.push(Output::Port(Request::Held(Peer::Application(application::Out::CharterNotesErased {
        owner,
        scopes: erased.scopes,
        notes: erased.notes,
        result,
    }))));
}
