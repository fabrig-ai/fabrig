//! The project's ways watch and the open stop card (temper/docs/design/client/forge/records.md, 13).
use crate::forge::{Limits, wire_limits};
use crate::{owner::Owner, pages::Request};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Latest, Told, Watchable, contract as c};
use skein_lib::Queue;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Loading,
    Shown(Box<w::WaysPanel>),
    Ended,
}

#[derive(Debug)]
pub struct ProjectWays {
    project: u32,
    handle: Option<Handle>,
    state: State,
    open: Option<u32>,
}

#[must_use]
pub fn watch(project: u32, limits: &Limits) -> Option<Watchable> {
    let bounds = wire_limits(limits)?;
    let subject = w::WaysSubject { project };
    let watching = w::Watching { watch: w::Watch::Ways(subject) };
    Some(Watchable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: watching.encode(&bounds).ok()? },
    })
}
impl ProjectWays {
    pub(crate) fn new(project: u32, next: &mut u64, limits: Limits, out: &mut Queue<Request>) -> Self {
        let mut page = Self { project, handle: None, state: State::Ended, open: None };
        if let Some(subject) = watch(project, &limits) {
            let handle = Handle { asker: Owner::Pages.asker(), number: *next };
            *next = next.checked_add(1).expect("page handles fit");
            page.handle = Some(handle);
            page.state = State::Loading;
            out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
        }
        page
    }
    pub(crate) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(handle) = self.handle {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }
    #[must_use]
    pub const fn open(&self) -> Option<u32> {
        self.open
    }
    pub(crate) fn show_stop(&mut self, project: u32, index: u32) {
        if project != self.project {
            return;
        }
        let Some(path) = self.path() else { return };
        let Some(stop) = path.stops.get(index) else { return };
        match &stop.actor {
            w::Actor::Bar => {}
            w::Actor::Person | w::Actor::Agent | w::Actor::Code => {
                self.open = if self.open == Some(index) { None } else { Some(index) };
            }
        }
    }
    fn show(&mut self, panel: w::WaysPanel) {
        if let Some(old) = self.path()
            && !same_stops(old, &panel.own)
        {
            self.open = None;
        }
        self.state = State::Shown(Box::new(panel));
    }
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.handle?)?.too_large
    }
    #[must_use]
    pub fn rules(&self) -> Option<&w::PathRules> {
        Some(&self.panel()?.rules)
    }
    #[must_use]
    pub fn path(&self) -> Option<&w::BranchPath> {
        Some(&self.panel()?.own)
    }
    fn panel(&self) -> Option<&w::WaysPanel> {
        match &self.state {
            State::Shown(panel) => Some(panel),
            State::Loading | State::Ended => None,
        }
    }
    /// The project's words the read carries, kind 10 (client/forge/records.md).
    #[must_use]
    pub fn words(&self) -> Option<&w::ProjectWords> {
        self.panel()?.words.as_ref()
    }
    pub(crate) fn told(&mut self, told: &Told, client: &Client, limits: Limits, out: &mut Queue<Request>) -> bool {
        match told {
            Told::Changed { handle } if Some(*handle) == self.handle => {
                let panel = match client.document(*handle) {
                    Some(document) if document.too_large.is_some() => return true,
                    Some(document) => match document.state {
                        jig_client::State::Ended => None,
                        jig_client::State::Opening | jig_client::State::Behind => return true,
                        jig_client::State::Live => match document.latest {
                            Some(Latest::Family(record)) => panel(record, limits),
                            Some(Latest::Jig(_)) => None,
                            None => return true,
                        },
                    },
                    None => return true,
                };
                match panel {
                    Some(panel) if panel.project == self.project => {
                        self.show(panel);
                    }
                    Some(_) | None => self.end(out),
                }
                true
            }
            Told::Ended { handle, .. } if Some(*handle) == self.handle => {
                self.end(out);
                true
            }
            Told::Link { .. }
            | Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Text { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Page { .. } => false,
        }
    }
    fn end(&mut self, out: &mut Queue<Request>) {
        self.leave(out);
        self.handle = None;
        self.state = State::Ended;
        self.open = None;
    }
}

fn panel(record: &Family, limits: Limits) -> Option<w::WaysPanel> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    wire::decode_ways_panel(&record.bytes, &wire_limits(&limits)?)
}

fn same_stops(old: &w::BranchPath, shown: &w::BranchPath) -> bool {
    if old.stops.len() != shown.stops.len() {
        return false;
    }
    for (old, shown) in old.stops.iter().zip(&shown.stops) {
        if old.actor != shown.actor || old.words != shown.words {
            return false;
        }
    }
    true
}
