//! Watches of projectless Task documents as their payer (jig/docs/design/domain/authority.md, 6.1).
//! A local watch has no client window or outstanding delivery; its marks share
//! the ordinary Task document's change sites and decision boundary.
use crate::{
    Core, Limits, Output,
    documents::{self, Document, Subject, Window},
    engine::{
        Peer, Request,
        application::{AccountLimit, Out, TaskWatch},
    },
};
use jig_domain_accounts::{Holder, State};
use jig_domain_tasks as tasks;
use skein_lib::{Env, Map, Queue, Set};

#[derive(Hash, Debug)]
pub(crate) struct TaskWatches {
    watches: Map<u64, Watch>,
    changed: Set<u64>,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Watch {
    party: u64,
    account: u32,
}

impl TaskWatches {
    pub(crate) fn new(tasks: u32) -> Self {
        Self { watches: Map::with_capacity(tasks), changed: Set::with_capacity(tasks) }
    }

    fn try_open(&mut self, task: u64, party: u64, account: u32) -> bool {
        if self.watches.contains_key(&task) {
            return false;
        }
        let _prior =
            self.watches.insert(task, Watch { party, account }).expect("at most one application watch per live task");
        self.touch(task);
        true
    }

    fn reset(&mut self, tasks: u32) {
        *self = Self::new(tasks);
    }

    fn take_marks(&mut self, tasks: u32) -> Set<u64> {
        core::mem::replace(&mut self.changed, Set::with_capacity(tasks))
    }

    pub(crate) fn touch(&mut self, task: u64) {
        if self.watches.contains_key(&task) {
            let _new = self.changed.insert(task).expect("one mark per task watch");
        }
    }

    pub(crate) fn touch_run_waits(&mut self, tasks: &tasks::Domain) {
        for (task, _) in &self.watches {
            if let Some(row) = tasks.task(*task)
                && let tasks::Phase::Active(tasks::Active::Due | tasks::Active::Preparing) = row.phase
            {
                let _new = self.changed.insert(*task).expect("one mark per task watch");
            }
        }
    }

    pub(crate) fn owed(&self, stopping: bool) -> bool {
        !self.changed.is_empty() || (stopping && !self.watches.is_empty())
    }

    pub(crate) fn close(&mut self, task: u64) {
        let _mark = self.changed.remove(&task);
        let _watch = self.watches.remove(&task);
    }
}

pub(crate) fn open(core: &mut Core, task: u64, party: u64, account: u32) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if core.stopping()
        || visible(core, task, party).is_none()
        || !core.watches.application_mut().try_open(task, party, account)
    {
        out.push(Output::Port(delivery(TaskWatch::Ended { task })));
    }
    out
}

fn visible(core: &Core, task: u64, party: u64) -> Option<&tasks::TaskRecord> {
    let row = core.tasks.task(task)?;
    if super::known_party(core, party)
        && documents::task_tree::person_funded(row, party)
        && !super::application::is_ended(&row.phase)
    {
        Some(row)
    } else {
        None
    }
}

pub(crate) fn finish(core: &mut Core, env: &Env<Limits>, out: &mut Queue<Output>) {
    if !core.watches.application().owed(core.stopping()) {
        return;
    }
    if core.stopping() {
        for (task, _) in &core.watches.application().watches {
            out.push(Output::Port(delivery(TaskWatch::Ended { task: *task })));
        }
        core.watches.application_mut().reset(env.limits.tasks.tasks);
        return;
    }
    let changed = core.watches.application_mut().take_marks(env.limits.tasks.tasks);
    for &task in &changed {
        let Some(watch) = core.watches.application().watches.get(&task) else { continue };
        if visible(core, task, watch.party).is_some()
            && let Ok(Document::Task(document)) = documents::make(
                core,
                &env.limits,
                watch.party,
                &Subject::Task { task },
                &Window { rows: env.limits.documents.rows, after: None },
                env.wall,
            )
        {
            out.push(Output::Port(delivery(TaskWatch::Document(document))));
        } else {
            core.watches.application_mut().close(task);
            out.push(Output::Port(delivery(TaskWatch::Ended { task })));
        }
    }
}

pub(crate) fn refused(core: &Core, task: u64) -> Option<Request> {
    let watch = core.watches.application().watches.get(&task)?;
    let row = visible(core, task, watch.party)?;
    let took = row.kept_account();
    let account = took.unwrap_or(watch.account);
    let owned = super::application::held_by(core, account, Holder::Party(watch.party));
    let limit = if (took.is_some() || owned)
        && let Some(State::Limited { until }) = core.accounts.account_state(account)
    {
        Some(AccountLimit {
            until: match until {
                Some(deadline) => Some(deadline.wall),
                None => None,
            },
        })
    } else {
        None
    };
    Some(delivery(TaskWatch::RunRefused { task, took, limit }))
}

fn delivery(value: TaskWatch) -> Request {
    Request::Held(Peer::Application(Out::TaskWatch(value)))
}
