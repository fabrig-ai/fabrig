//! The changes watch and each row’s provenance (temper/docs/design/client/pages/README.md, temper/docs/design/client/forge/records.md).
use super::{Request, Root, project_ways, work::roots::Roots};
use crate::{forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Told, contract as c};
use skein_lib::Queue;
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub enum State {
    Loading,
    Shown(Box<w::ChangesPanel>),
    Ended,
}
#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "project is the page's public identity; its handles are owned here")]
pub struct Changes {
    pub project: u32,
    handle: Option<Handle>,
    state: State,
}
#[derive(Debug, PartialEq, Eq)]
pub enum From<'a> {
    Goal(&'a [u8]),
    Chat(u64),
}
impl Changes {
    pub(super) const fn new(project: u32) -> Self {
        Self { project, handle: None, state: State::Loading }
    }
    pub(super) fn configure(&mut self, serial: &mut u64, limits: forge::Limits, out: &mut Queue<Request>) {
        if self.handle.is_some() {
            return;
        }
        match self.state {
            State::Shown(_) | State::Ended => return,
            State::Loading => {}
        }
        if let Some(subject) = forge::changes::watch(self.project, &limits) {
            let handle = Handle { asker: Owner::Pages.asker(), number: *serial };
            *serial = serial.checked_add(1).expect("page handles fit");
            self.handle = Some(handle);
            out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
        } else {
            self.state = State::Ended;
        }
    }
    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(handle) = self.handle {
            unwatch(handle, out);
        }
    }
    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        limits: forge::Limits,
        out: &mut Queue<Request>,
    ) -> bool {
        match told {
            Told::Changed { handle } if Some(*handle) == self.handle => {
                let panel = match client.document(*handle) {
                    Some(document) if document.state == jig_client::State::Ended => None,
                    Some(document) if document.too_large.is_some() => return true,
                    Some(document) => match document.latest {
                        Some(Latest::Family(record)) => forge::changes::panel(record, limits),
                        Some(Latest::Jig(_)) => None,
                        None => return true,
                    },
                    None => return true,
                };
                match panel {
                    Some(panel) if panel.project == self.project => {
                        self.state = State::Shown(Box::new(panel));
                    }
                    Some(_) | None => self.end(out),
                }
                true
            }
            Told::Ended { handle, .. } if Some(*handle) == self.handle => {
                self.end(out);
                true
            }
            Told::Page { .. }
            | Told::Link { .. }
            | Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Text { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => false,
        }
    }
    fn end(&mut self, out: &mut Queue<Request>) {
        self.leave(out);
        self.handle = None;
        self.state = State::Ended;
    }
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.handle?)?.too_large
    }
    /// The goal named by a listed change's row.
    #[must_use]
    pub fn goal(&self, task: u64) -> Option<u64> {
        Some(self.origins(task).0?.task)
    }
    /// Where a listed change's row says it came from.
    #[must_use]
    pub fn from(&self, task: u64) -> Option<From<'_>> {
        let (goal, chat) = self.origins(task);
        if let Some(goal) = goal {
            return Some(From::Goal(&goal.title));
        }
        Some(From::Chat(chat?.task))
    }
    fn origins(&self, task: u64) -> (Option<&w::ChangeFrom>, Option<&w::ChangeFrom>) {
        let panel = match &self.state {
            State::Shown(panel) => panel,
            State::Loading | State::Ended => return (None, None),
        };
        for queue in &panel.queues {
            if let Some(flight) = &queue.in_flight
                && flight.member == task
            {
                return (flight.goal.as_ref(), flight.chat.as_ref());
            }
            for row in queue.batch.iter().chain(&queue.changes) {
                if row.task == task {
                    return (row.goal.as_ref(), row.chat.as_ref());
                }
            }
        }
        for row in panel.landed.iter().chain(panel.landed_default.iter()) {
            if row.task == task {
                return (row.goal.as_ref(), row.chat.as_ref());
            }
        }
        (None, None)
    }
}
/// The complete live work-root and way reads used by the Changes rows
/// (temper/docs/design/client/forge/pages.md, Changes).
#[derive(Debug)]
pub struct Ways<'a> {
    roots: &'a Roots,
    rows: &'a [c::TaskLine],
    offered: Option<&'a [w::WayRow]>,
}

impl<'a> Ways<'a> {
    #[must_use]
    pub fn read(root: &'a dyn Root, project: u32) -> Option<Self> {
        let pages = root.pages();
        let client = root.client();
        let roots = pages.work_roots.as_ref()?;
        let ways = pages.project_ways()?;
        let ways_refused = ways.too_large(client).is_some();
        if roots.project() != project
            || ways.project() != project
            || !roots.list.settled()
            || (ways.state() == &project_ways::State::Loading && !ways_refused)
        {
            return None;
        }
        let usable = roots.usable(client) && !ways_refused && matches_ways(ways.state());
        let rows = if usable { roots.lines(client) } else { &[] };
        let offered = if usable { Some(ways.offered()) } else { None };
        Some(Self { roots, rows, offered })
    }

    #[must_use]
    pub fn way(&self, task: u64) -> Option<&'a [u8]> {
        for row in self.rows {
            if row.chip.task == task
                && self.roots.is_root(row)
                && let Some(recipes) = &row.recipes
                && !recipes.name.is_empty()
            {
                return Some(&recipes.name);
            }
        }
        None
    }

    #[must_use]
    pub fn place(&self, name: &[u8]) -> Option<u32> {
        Some(project_ways::place(self.offered?, name))
    }
}

const fn matches_ways(state: &project_ways::State) -> bool {
    match state {
        project_ways::State::Shown(_) => true,
        project_ways::State::Loading | project_ways::State::Ended => false,
    }
}

fn unwatch(handle: Handle, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Unwatch { handle }));
}
