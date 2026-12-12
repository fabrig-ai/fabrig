//! Work's opened rows (temper/docs/design/client/pages/work.md, 1, Opening a line).
use super::row::{self, RowState};
use crate::Address;
use crate::pages::{Pages, Request, Root, attention, ended::EndedRead, goal, handle, task, unwatch};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Link, Readable, Readout, Told, Watchable, contract as c};
use skein_lib::{List, Map, Queue, Wall, bytes::copy_of};
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::v1 as w;

/// One direct delegate of an opened piece.
#[derive(Debug, PartialEq, Eq)]
pub struct DirectTask {
    pub task: u64,
    pub title: Box<[u8]>,
    pub recipe: Option<Box<[u8]>>,
    pub state: DirectTaskState,
    pub word: Option<Box<[u8]>>,
    pub landed_at: Option<Wall>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectTaskState {
    Landed,
    Done,
    Live(RowState),
    Closed,
}

/// Only the direct-delegate watch and first ended page of an opened piece.
#[derive(Debug)]
pub struct DirectTasks {
    task: u64,
    query: c::TaskQuery,
    live: Handle,
    ended: Handle,
    read: EndedRead,
    ended_rows: List<c::TaskLine>,
    // Decoded clocks follow their row through a part refusal, not through removal.
    clocks: Map<u64, Wall>,
}

pub(super) fn parts_query(project: u32, task: u64) -> c::TaskQuery {
    c::TaskQuery {
        project: Some(project),
        requester: None,
        root: None,
        parent: Some(task),
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: c::QueryOrder::Number,
        parts: List::from_boxed(Box::new([parts::asks(temper_client_protocol_wire::CHANGE_PART)])),
    }
}

impl DirectTasks {
    fn open(project: u32, task: u64, window: u32, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let query = parts_query(project, task);
        let mut goal = Self {
            task,
            live: handle(next),
            ended: handle(next),
            query,
            read: EndedRead::new(),
            ended_rows: List::uncapped(),
            clocks: Map::uncapped(),
        };
        out.push(Request::Client(jig_client::Event::Watch {
            handle: goal.live,
            subject: Watchable::Jig(c::Subject::Tasks { query: goal.query.clone(), window }),
        }));
        goal.read_ended(out);
        goal
    }

    fn read_ended(&mut self, out: &mut Queue<Request>) {
        self.read.start();
        out.push(Request::Client(jig_client::Event::Read {
            handle: self.ended,
            read: Readable::Jig(c::Read::Tasks {
                query: c::TaskQuery {
                    phase: Some(c::PhaseClass::Ended),
                    order: c::QueryOrder::Ended,
                    ..self.query.clone()
                },
                live: None,
                ended: None,
            }),
        }));
    }

    fn leave(&self, out: &mut Queue<Request>) {
        unwatch(self.live, out);
        unwatch(self.ended, out);
    }

    fn told(&mut self, client: &Client, told: &Told, out: &mut Queue<Request>) -> bool {
        let again = match told {
            Told::Changed { handle } if *handle == self.live => self.read.changed(client, self.live),
            Told::Ended { handle, .. } if *handle == self.live => false,
            Told::Page { handle, page } if *handle == self.ended && self.read.reading() => {
                let mark = if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page {
                    self.ended_rows = match &page.ended {
                        c::EndedGroup::Rows { rows, .. } => rows.clone(),
                        c::EndedGroup::None => List::uncapped(),
                    };
                    Some(page.ended_mark)
                } else {
                    None
                };
                self.read.answered(mark)
            }
            Told::Ended { handle, .. } if *handle == self.ended && self.read.reading() => self.read.answered(None),
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Page { .. }
            | Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. } => return false,
        };
        self.clocks = self.clocks(client);
        if again {
            self.read_ended(out);
        }
        true
    }

    fn clocks(&self, client: &Client) -> Map<u64, Wall> {
        let mut clocks = Map::uncapped();
        for (task, delegate) in &self.delegates(client) {
            let Some(line) = delegate.task_line else { continue };
            let change = parts::change(line);
            if direct_task_state(line, change.as_ref(), false).is_none() {
                continue;
            }
            let clock = match change {
                Some(part) => match part.goal_branch_landing {
                    Some(landing) if landing.goal == self.task => Some(Wall::from_nanos(landing.at)),
                    Some(_) | None => None,
                },
                None => self.clocks.get(task).copied(),
            };
            if let Some(clock) = clock {
                clocks.insert(*task, clock).expect("one clock per held row");
            }
        }
        clocks
    }

    fn delegates<'a>(&'a self, client: &'a Client) -> Map<u64, goal::Delegate<'a>> {
        let mut rows = &[][..];
        if let Some(document) = client.document(self.live)
            && document.state != jig_client::State::Ended
            && document.too_large.is_none()
            && let Some(Latest::Jig(c::Delivery::Tasks(tasks))) = document.latest
        {
            rows = tasks.rows.as_slice();
        }
        let project = self.query.project.expect("Work delegate query has a project");
        goal::delegates(self.task, self.ended_rows.as_slice(), goal::DelegateSource::Tasks { project, rows })
    }

    /// First ended page and live watch, in task-number order.
    #[must_use]
    pub fn rows(&self, root: &dyn Root) -> List<DirectTask> {
        let client = root.client();
        let delegates = self.delegates(client);
        let project = self.query.project.expect("Work delegate query has a project");
        let needs = attention::needs(root, project);
        let me = root.pages().me(client);
        let mut rows = List::with_capacity(delegates.len());
        for (task, delegate) in &delegates {
            let Some(line) = delegate.task_line else { continue };
            let change = parts::change(line);
            let on_you = attention::waits(&needs, *task).is_some() || waits_on_reader(line, me);
            let Some(state) = direct_task_state(line, change.as_ref(), on_you) else { continue };
            let word = match state {
                DirectTaskState::Live(state) => match state.word(change.as_ref()) {
                    Some(word) => Some(copy_of(word)),
                    None => None,
                },
                DirectTaskState::Landed | DirectTaskState::Done | DirectTaskState::Closed => None,
            };
            rows.push(DirectTask {
                task: *task,
                title: copy_of(line.chip.title.bytes()),
                recipe: match recipe(line, change.as_ref()) {
                    Some(name) => Some(copy_of(name)),
                    None => None,
                },
                state,
                word,
                landed_at: self.clocks.get(task).copied(),
            })
            .expect("at most one row per delegate");
        }
        rows
    }
}

// Jig's recipe edge takes precedence over a display-only name kept by Forge.
pub(super) fn recipe<'a>(line: &'a c::TaskLine, change: Option<&'a w::ChangePart>) -> Option<&'a [u8]> {
    if let Some(name) = &line.recipe {
        return Some(name);
    }
    change?.recipe.as_deref()
}

fn direct_task_state(line: &c::TaskLine, change: Option<&w::ChangePart>, on_you: bool) -> Option<DirectTaskState> {
    let chip = &line.chip;
    if chip.details.phase == c::ChipPhase::Ended {
        match &chip.details.details.ending {
            Some(c::ChipEnding::Done(c::ResultValue::Change { kind: 1, .. })) => return Some(DirectTaskState::Landed),
            Some(c::ChipEnding::Done(_)) => return Some(DirectTaskState::Done),
            Some(c::ChipEnding::Failed(_)) => return Some(DirectTaskState::Closed),
            Some(c::ChipEnding::Cancelled { .. }) => return None,
            None => {}
        }
    }
    match chip.phase {
        c::Phase::Done => Some(DirectTaskState::Done),
        c::Phase::Ended | c::Phase::Failed => Some(DirectTaskState::Closed),
        c::Phase::Cancelled => None,
        c::Phase::Idle
        | c::Phase::Due
        | c::Phase::Preparing
        | c::Phase::Claimed
        | c::Phase::Running
        | c::Phase::BackingOff
        | c::Phase::Active
        | c::Phase::Closing
        | c::Phase::Held
        | c::Phase::Waiting => Some(DirectTaskState::Live(row::row_state(line, change, on_you)?)),
    }
}

fn waits_on_reader(line: &c::TaskLine, me: Option<&c::Me>) -> bool {
    let Some(me) = me else { return false };
    if let c::WaitsOn::Party { whom, .. } = line.waits_on
        && task::reader(whom, line.project, me)
    {
        return true;
    }
    if let Some(wait) = &line.wait
        && let c::WaitObject::Question { answerer, .. } = wait.object
    {
        return me.party.number == answerer;
    }
    false
}

pub(in crate::pages) fn toggle(
    pages: &mut Pages,
    client: &Client,
    project: u32,
    task: u64,
    window: u32,
    out: &mut Queue<Request>,
) -> bool {
    if visible_project(pages) != Some(project) || !in_project(pages, client, project) {
        return false;
    }
    if let Some(open) = pages.work_rows.remove(&task) {
        open.leave(out);
        return true;
    }
    let Some(roots) = &pages.work_roots else { return false };
    for row in roots.lines(client) {
        if row.chip.task == task && row.delegates_total > 0 && roots.is_root(row) {
            let tasks = DirectTasks::open(project, task, window, &mut pages.next, out);
            pages.work_rows.insert(task, tasks).expect("one opening per task");
            return true;
        }
    }
    false
}

fn visible_project(pages: &Pages) -> Option<u32> {
    if let Address::WorkOverview { project } = pages.address {
        return Some(project);
    }
    if let Address::Home { project } = pages.address {
        let home = pages.home.as_ref()?;
        if !home.launchpad && home.mode() == super::super::home::Mode::Dashboard {
            return Some(project);
        }
        return None;
    }
    None
}

fn in_project(pages: &Pages, client: &Client, project: u32) -> bool {
    if pages.project != Some(project)
        || client.link().state == Link::SignedOut
        || client.link().state == Link::OutOfDate
    {
        return false;
    }
    if let Some(me) = pages.me(client) {
        for row in &me.projects {
            if row.project == project {
                return true;
            }
        }
    }
    false
}

/// A failed or still-cut list isn't evidence that a row went away.
pub(in crate::pages) fn reconcile(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if pages.work_rows.is_empty() {
        return;
    }
    let Some(project) = visible_project(pages) else { return leave(pages, out) };
    if !in_project(pages, client, project) {
        return leave(pages, out);
    }
    let Some(roots) = &pages.work_roots else { return leave(pages, out) };
    if !roots.usable(client) {
        return;
    }
    let mut present = skein_lib::Set::with_capacity(u32::try_from(roots.lines(client).len()).expect("live rows fit"));
    for row in roots.lines(client) {
        if roots.is_root(row) {
            present.insert(row.chip.task).expect("one key per live piece");
        }
    }
    let mut removed = List::with_capacity(pages.work_rows.len());
    for (task, _) in &pages.work_rows {
        if !present.contains(task) {
            removed.push(*task).expect("at most one removal per open row");
        }
    }
    for task in &removed {
        if let Some(open) = pages.work_rows.remove(task) {
            open.leave(out);
        }
    }
}

pub(in crate::pages) fn told(pages: &mut Pages, client: &Client, told: &Told, out: &mut Queue<Request>) -> bool {
    let (Told::Changed { handle } | Told::Ended { handle, .. } | Told::Page { handle, .. }) = told else {
        return false;
    };
    let mut task = None;
    for (number, open) in &pages.work_rows {
        if *handle == open.live || *handle == open.ended {
            task = Some(*number);
            break;
        }
    }
    if let Some(task) = task
        && let Some(open) = pages.work_rows.get_mut(&task)
    {
        return open.told(client, told, out);
    }
    false
}

pub(in crate::pages) fn leave(pages: &mut Pages, out: &mut Queue<Request>) {
    let rows = core::mem::replace(&mut pages.work_rows, Map::uncapped());
    for (_, open) in &rows {
        open.leave(out);
    }
}
