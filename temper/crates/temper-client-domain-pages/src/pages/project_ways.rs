//! The project's ways watch and the open stop card (temper/docs/design/client/forge/records.md, 13).
use crate::forge::{Limits, wire_limits};
use crate::{owner::Owner, pages::Request};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Latest, Told, Watchable, contract as c};
use skein_lib::Queue;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Classes, classes_from};

mod edit;
pub use edit::{Draft, Edit, Preview};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    MoveEarlier { name: Box<[u8]> },
    Save { preview: Handle },
}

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
    classes: Option<Classes>,
    open: Option<u32>,
    edit: Edit,
    editable_watch: bool,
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
        let mut page = Self {
            project,
            handle: None,
            state: State::Ended,
            classes: None,
            open: None,
            edit: Edit::Clean,
            editable_watch: false,
        };
        if let Some(subject) = watch(project, &limits) {
            let handle = Handle { asker: Owner::Pages.asker(), number: *next };
            *next = next.checked_add(1).expect("page handles fit");
            page.handle = Some(handle);
            page.state = State::Loading;
            out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
        }
        page
    }
    pub(crate) fn leave(&mut self, out: &mut Queue<Request>) {
        self.leave_settings(out);
        if let Some(handle) = self.handle {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }
    pub(crate) fn leave_settings(&mut self, out: &mut Queue<Request>) {
        self.edit.leave(out);
    }
    #[must_use]
    pub const fn edit(&self) -> &Edit {
        &self.edit
    }
    #[must_use]
    pub fn offered(&self) -> &[w::WayRow] {
        if let Some(panel) = self.panel() { panel.offered.as_slice() } else { &[] }
    }
    #[must_use]
    pub fn can_edit_order(&self) -> bool {
        if let Some(panel) = self.panel() { self.editable_watch && edit::can_edit(panel) } else { false }
    }
    pub(crate) fn act(&mut self, act: Act, next: &mut u64, serial: &mut u64, limits: Limits, out: &mut Queue<Request>) {
        if !self.editable_watch {
            return;
        }
        let State::Shown(panel) = &self.state else { return };
        if !edit::can_edit(panel) {
            return;
        }
        match act {
            Act::MoveEarlier { name } => self.edit.move_earlier(panel, &name, next, limits, out),
            Act::Save { preview } => self.edit.save(preview, serial, limits, out),
        }
    }
    pub(super) const fn project(&self) -> u32 {
        self.project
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
    fn show(&mut self, panel: w::WaysPanel, out: &mut Queue<Request>) {
        if let Some(old) = self.panel()
            && (!edit::can_edit(&panel)
                || old.written_default != panel.written_default
                || !edit::same_offers(&old.offered, &panel.offered))
        {
            self.edit.discard_draft(out);
        }
        self.editable_watch = true;
        if let Some(old) = self.path()
            && !same_stops(old, &panel.own)
        {
            self.open = None;
        }
        self.classes = checked_classes(panel.classes.as_ref());
        self.state = State::Shown(Box::new(panel));
    }
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.handle?)?.too_large
    }
    #[must_use]
    pub fn classes(&self) -> Option<&Classes> {
        self.classes.as_ref()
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
    pub(crate) fn told(&mut self, told: &Told, client: &Client, limits: Limits, out: &mut Queue<Request>) -> bool {
        if self.edit.told(told, client, limits) {
            return true;
        }
        match told {
            Told::Changed { handle } if Some(*handle) == self.handle => {
                let panel = match client.document(*handle) {
                    Some(document) if document.too_large.is_some() => {
                        self.editable_watch = false;
                        self.classes = None;
                        self.edit.discard_draft(out);
                        return true;
                    }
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
                        self.show(panel, out);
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
        self.editable_watch = false;
        self.edit.discard_draft(out);
        if let Some(handle) = self.handle.take() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
        self.classes = None;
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

fn checked_classes(record: Option<&w::ProjectClasses>) -> Option<Classes> {
    let classes = classes_from(record?);
    classes.check().ok()?;
    Some(classes)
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
