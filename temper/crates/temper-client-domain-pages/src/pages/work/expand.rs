//! Work's opened rows (temper/docs/design/client/pages/work.md, 1, Opening a line).
use super::{Facts, Item, gather_pieces, on_milestone};
use crate::pages::{Pages, Request, ended::EndedRead, goal, handle, unwatch};
use crate::{Address, WorkFilter};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Link, Readable, Readout, Told, Watchable, contract as c};
use skein_lib::{List, Map, Queue, Wall, bytes::copy_of};
use temper_client_domain_forge::parts;

#[derive(Debug)]
pub(in crate::pages) enum Open {
    Milestone,
    Goal(Box<GoalTasks>),
}

/// One direct delegate of an opened goal.
#[derive(Debug, PartialEq, Eq)]
pub struct GoalTask {
    pub task: u64,
    pub title: Box<[u8]>,
    pub state: GoalTaskState,
    pub landed_at: Option<Wall>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalTaskState {
    Landed,
    Done,
    Running,
    Waiting,
    Closed,
}

/// Only the direct-delegate watch and first ended page of an opened goal.
#[derive(Debug)]
pub struct GoalTasks {
    task: u64,
    query: c::TaskQuery,
    live: Handle,
    ended: Handle,
    read: EndedRead,
    ended_rows: List<c::TaskLine>,
    // Decoded clocks follow their row through a part refusal, not through removal.
    clocks: Map<u64, Wall>,
}

impl GoalTasks {
    fn open(project: u32, task: u64, window: u32, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let mut asks = List::with_capacity(1);
        asks.push(parts::asks(temper_client_protocol_wire::CHANGE_PART)).expect("one part");
        let query = c::TaskQuery {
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
            parts: asks,
        };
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
            if goal_task_state(delegate.chip).is_none() {
                continue;
            }
            let clock = match parts::change(line) {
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
    pub fn rows(&self, client: &Client) -> List<GoalTask> {
        let delegates = self.delegates(client);
        let mut rows = List::with_capacity(delegates.len());
        for (task, row) in &delegates {
            let Some(state) = goal_task_state(row.chip) else { continue };
            rows.push(GoalTask {
                task: *task,
                title: copy_of(row.chip.title.bytes()),
                state,
                landed_at: self.clocks.get(task).copied(),
            })
            .expect("at most one row per delegate");
        }
        rows
    }
}

fn goal_task_state(chip: &c::Chip) -> Option<GoalTaskState> {
    let state = match goal::line(chip, false)? {
        goal::Line::Landed => GoalTaskState::Landed,
        goal::Line::Done => GoalTaskState::Done,
        goal::Line::Running => GoalTaskState::Running,
        goal::Line::Failed => GoalTaskState::Closed,
        goal::Line::WaitsOn(_)
        | goal::Line::WaitsOnTasks(_)
        | goal::Line::WaitsOnYou
        | goal::Line::WaitsOnResources
        | goal::Line::Held
        | goal::Line::Waits => match chip.phase {
            c::Phase::Cancelled => return None,
            c::Phase::Done => GoalTaskState::Done,
            c::Phase::Ended | c::Phase::Failed => GoalTaskState::Closed,
            c::Phase::Waiting
            | c::Phase::Idle
            | c::Phase::Due
            | c::Phase::Preparing
            | c::Phase::Claimed
            | c::Phase::Running
            | c::Phase::BackingOff
            | c::Phase::Active
            | c::Phase::Closing
            | c::Phase::Held => GoalTaskState::Waiting,
        },
    };
    Some(state)
}

pub(in crate::pages) fn toggle(
    pages: &mut Pages,
    client: &Client,
    project: u32,
    task: u64,
    window: u32,
    out: &mut Queue<Request>,
) -> bool {
    if project_of(&pages.address) != Some(project) || !in_project(pages, client, project) {
        return false;
    }
    if let Some(open) = pages.work_rows.remove(&task) {
        close(open, out);
        return true;
    }
    let (Some(goals), Some(milestones), Some(chats), Some(changes)) =
        (&pages.goals, &pages.milestones, &pages.chats, &pages.changes)
    else {
        return false;
    };
    if !goals.shown(client, milestones) || !chats.known(client) || !changes_known(changes, client) {
        return false;
    }
    let mut facts = Facts::default();
    gather_pieces(&mut facts, goals, milestones, client);
    let open = match item(&facts, task) {
        Some(Item::Milestone(_)) => Open::Milestone,
        Some(Item::Goal(_)) => Open::Goal(Box::new(GoalTasks::open(project, task, window, &mut pages.next, out))),
        Some(Item::Change(_) | Item::Chat(_)) | None => return false,
    };
    pages.work_rows.insert(task, open).expect("one opening per task");
    true
}

fn changes_known(changes: &crate::pages::changes::Changes, client: &Client) -> bool {
    use crate::pages::changes::State;
    match changes.state() {
        State::Loading => changes.too_large(client).is_some(),
        State::Shown(_) | State::Ended => true,
    }
}

pub(in crate::pages) const fn project_of(address: &Address) -> Option<u32> {
    if let Address::Work { project, filter: WorkFilter::All } = address { Some(*project) } else { None }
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

fn item(facts: &Facts, task: u64) -> Option<Item> {
    for milestone in &facts.milestones {
        if milestone.task == task && milestone.live {
            return Some(Item::Milestone(task));
        }
    }
    for goal in &facts.goals {
        if goal.task == task && goal.live && !on_milestone(facts, goal) {
            return Some(Item::Goal(task));
        }
    }
    None
}

/// A failed or still-cut list isn't evidence that a row went away.
pub(in crate::pages) fn reconcile(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if pages.work_rows.is_empty() {
        return;
    }
    let Some(project) = project_of(&pages.address) else { return leave(pages, out) };
    if !in_project(pages, client, project) {
        return leave(pages, out);
    }
    let (Some(goals), Some(milestones)) = (&pages.goals, &pages.milestones) else { return };
    let confirmed_goals = goals.live_list.query.is_none() || goals.live(client).is_some();
    let confirmed_milestones =
        milestones.live_list.query.is_none() || milestones.live_list.rows(client, milestones.live).is_some();
    if !confirmed_milestones {
        return;
    }
    let mut facts = Facts::default();
    gather_pieces(&mut facts, goals, milestones, client);
    let mut removed = List::with_capacity(pages.work_rows.len());
    for (task, row) in &pages.work_rows {
        let keep = match row {
            Open::Milestone => item(&facts, *task) == Some(Item::Milestone(*task)),
            Open::Goal(_) => !confirmed_goals || item(&facts, *task) == Some(Item::Goal(*task)),
        };
        if !keep {
            removed.push(*task).expect("at most one removal per open row");
        }
    }
    for task in &removed {
        if let Some(open) = pages.work_rows.remove(task) {
            close(open, out);
        }
    }
}

pub(in crate::pages) fn told(pages: &mut Pages, client: &Client, told: &Told, out: &mut Queue<Request>) -> bool {
    let (Told::Changed { handle } | Told::Ended { handle, .. } | Told::Page { handle, .. }) = told else {
        return false;
    };
    let mut task = None;
    for (number, open) in &pages.work_rows {
        if let Open::Goal(goal) = open
            && (*handle == goal.live || *handle == goal.ended)
        {
            task = Some(*number);
            break;
        }
    }
    if let Some(task) = task
        && let Some(Open::Goal(goal)) = pages.work_rows.get_mut(&task)
    {
        return goal.told(client, told, out);
    }
    false
}

pub(in crate::pages) fn leave(pages: &mut Pages, out: &mut Queue<Request>) {
    let rows = core::mem::replace(&mut pages.work_rows, Map::uncapped());
    for (_, open) in &rows {
        if let Open::Goal(goal) = open {
            goal.leave(out);
        }
    }
}

fn close(open: Open, out: &mut Queue<Request>) {
    if let Open::Goal(goal) = open {
        goal.leave(out);
    }
}
