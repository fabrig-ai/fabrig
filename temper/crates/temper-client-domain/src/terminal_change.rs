//! The terminal's change page keeps the screen underneath it live (temper/docs/design/client/tui/pages/change.md, 1 and 3).
use crate::{
    Domain, Limits, Request,
    forge::{change, panel},
    route,
};
use jig_client::{Asker, Client, Handle, Latest, Told, Watchable, contract as c};
use skein_lib::{Env, List, Queue};

// A local task-document watch, independent of the page's handles and the forge's panel.
pub(crate) const ASKER: Asker = Asker(5);

#[derive(Debug)]
struct Watching {
    handle: Handle,
    subject: panel::Subject,
    reopened: Option<u64>,
}

impl Watching {
    fn document<'a>(&self, client: &'a Client) -> Option<&'a c::Task> {
        let Latest::Jig(c::Delivery::Task(task)) = client.document(self.handle)?.latest? else { return None };
        if task.chip.task == self.subject.task && task.project == self.subject.project { Some(task) } else { None }
    }
}

#[derive(Debug)]
pub(crate) struct Read {
    active: Option<Watching>,
    lookup: Option<Watching>,
    history: List<panel::Subject>,
    pub(crate) refused: Option<u64>,
    pub(crate) revision: u64,
    serial: u64,
}

impl Read {
    pub(crate) fn new() -> Self {
        Self { active: None, lookup: None, history: List::uncapped(), refused: None, revision: 0, serial: 0 }
    }

    pub(crate) fn depth(&self) -> u32 {
        if self.active.is_some() { self.history.len().saturating_add(1) } else { 0 }
    }

    pub(crate) fn subject(&self) -> Option<panel::Subject> {
        Some(self.active.as_ref()?.subject)
    }

    pub(crate) fn document<'a>(&self, client: &'a Client) -> Option<&'a c::Task> {
        self.active.as_ref()?.document(client)
    }

    fn changed(&mut self) {
        self.revision = self.revision.checked_add(1).expect("change read revision fits");
    }
}

pub(crate) fn open(root: &mut Domain, env: &Env<Limits>, task: u64, known: bool, out: &mut Queue<Request>) {
    let Some(project) = root.pages.project() else { return };
    clear_refusal(root);
    let subject = panel::Subject { task, project };
    let lookup = root.terminal_change.lookup.take();
    unwatch(root, env, lookup, out);
    if root.terminal_change.subject() == Some(subject) {
        return;
    }
    begin(root, env, subject, known, out);
}

fn begin(root: &mut Domain, env: &Env<Limits>, subject: panel::Subject, known: bool, out: &mut Queue<Request>) {
    let read = &mut root.terminal_change;
    read.serial = read.serial.checked_add(1).expect("change document handles fit");
    let handle = Handle { asker: ASKER, number: read.serial };
    let next = Watching { handle, subject, reopened: None };
    if known {
        show(root, env, next, out);
    } else {
        read.lookup = Some(next);
    }
    route::client(
        root,
        env,
        jig_client::Event::Watch { handle, subject: Watchable::Jig(c::Subject::Task { task: subject.task }) },
        out,
    );
}

fn show(root: &mut Domain, env: &Env<Limits>, next: Watching, out: &mut Queue<Request>) {
    let read = &mut root.terminal_change;
    let previous = read.active.replace(next);
    if let Some(previous) = &previous {
        read.history.push(previous.subject).expect("change navigation history fits");
    }
    read.changed();
    unwatch(root, env, previous, out);
    route::panel_subject(root, env, out);
}

fn unwatch(root: &mut Domain, env: &Env<Limits>, watching: Option<Watching>, out: &mut Queue<Request>) {
    if let Some(watching) = watching {
        route::client(root, env, jig_client::Event::Unwatch { handle: watching.handle }, out);
    }
}

pub(crate) fn clear_refusal(root: &mut Domain) {
    if root.terminal_change.refused.take().is_some() {
        root.terminal_change.changed();
    }
}

pub(crate) fn close(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    clear_refusal(root);
    let read = &mut root.terminal_change;
    let lookup = read.lookup.take();
    let active = read.active.take();
    let previous =
        if let Some(last) = read.history.len().checked_sub(1) { read.history.swap_remove(last) } else { None };
    if active.is_some() {
        read.changed();
    }
    unwatch(root, env, lookup, out);
    unwatch(root, env, active, out);
    if let Some(subject) = previous {
        begin(root, env, subject, true, out);
    } else {
        route::panel_subject(root, env, out);
    }
}

pub(crate) fn leave(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if root.terminal_change.active.is_some()
        || root.terminal_change.lookup.is_some()
        || root.terminal_change.refused.is_some()
    {
        root.terminal_change.history.clear();
        close(root, env, out);
    }
}

pub(crate) fn told(root: &mut Domain, env: &Env<Limits>, told: Told, out: &mut Queue<Request>) {
    let (handle, ended) = match told {
        Told::Changed { handle } => (handle, false),
        Told::Ended { handle, .. } => (handle, true),
        Told::Text { .. }
        | Told::Page { .. }
        | Told::Link { .. }
        | Told::Dropped { .. }
        | Told::Kept { .. }
        | Told::Pending { .. }
        | Told::Answered { .. } => return,
    };
    let read = &mut root.terminal_change;
    if let Some(lookup) = &read.lookup
        && lookup.handle == handle
    {
        let number = lookup.subject.task;
        if let Some(task) = lookup.document(&root.client)
            && Some(task.project) == root.pages.project()
            && change::is_task(task, root.forge_number())
        {
            let known = root.terminal_change.lookup.take().expect("matching lookup");
            show(root, env, known, out);
        } else if ended || read_failed(root.client.document(handle)) {
            let failed = root.terminal_change.lookup.take();
            root.terminal_change.refused = Some(number);
            root.terminal_change.changed();
            unwatch(root, env, failed, out);
        }
    } else if let Some(active) = &read.active
        && active.handle == handle
    {
        let subject = active.subject;
        read.changed();
        refresh(root, env, subject, false, out);
    }
}

fn read_failed(document: Option<jig_client::Document<'_>>) -> bool {
    if let Some(document) = document {
        if document.latest.is_some() || document.too_large.is_some() {
            return true;
        }
        match document.state {
            jig_client::State::Live | jig_client::State::Ended => true,
            jig_client::State::Opening | jig_client::State::Behind => false,
        }
    } else {
        false
    }
}

pub(crate) fn refresh(
    root: &mut Domain,
    env: &Env<Limits>,
    subject: panel::Subject,
    ending: bool,
    out: &mut Queue<Request>,
) {
    let forge_number = root.forge_number();
    let Some(watch) = &mut root.terminal_change.active else { return };
    if watch.subject != subject {
        return;
    }
    if let Some(task) = watch.document(&root.client)
        && panel::refreshable(task, forge_number)
        && watch.reopened != Some(task.activity)
    {
        if ending {
            if task.chip.phase != c::Phase::Ended {
                return;
            }
            watch.reopened = Some(task.activity);
        }
        route::forge(root, env, crate::forge::Event::RefreshPanel { subject }, out);
    }
}
