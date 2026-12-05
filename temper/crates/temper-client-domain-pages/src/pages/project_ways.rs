//! The project's ways watch and the open stop card (temper/docs/design/client/forge/records.md, 13).
use crate::forge::{Limits, wire_limits};
use crate::{
    Address,
    forge::dismissed,
    owner::Owner,
    pages::{Request, Root, home},
};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Key, Latest, Told, Watchable, contract as c};
use skein_lib::Queue;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Classes, classes_from};

mod edit;
pub use edit::{Draft, Edit, Pick, Preview, Removal};

/// Only built ways can be appended by name.
#[must_use]
pub fn gallery_addable(row: &w::GalleryRow) -> bool {
    row.kind == w::GalleryKind::Way && row.needs.is_none()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Idle,
    Sending(Key),
    Refused,
    Kept,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Select { name: Box<[u8]> },
    Add { name: Box<[u8]> },
    Remove { name: Box<[u8]> },
    Restore { name: Box<[u8]> },
    Change { name: Box<[u8]>, words: Box<[u8]> },
    Keep,
    Later,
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
    selected: Option<Box<[u8]>>,
    keep: Keep,
    offer_limit: u32,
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
/// Project the same two watches that supply To begin's ways step.
#[must_use]
pub fn settings_step(root: &dyn Root, project: u32) -> Option<bool> {
    let forge = root.forge();
    let kept = forge.dismissed(dismissed::PersonFact::Ways { project });
    let kept =
        if forge.settled() || forge.dismissed_too_large(root.client()).is_some() { kept.or(Some(false)) } else { kept };
    let state = match root.pages().project_ways() {
        Some(ways) if ways.project == project => {
            if ways.too_large(root.client()).is_some() {
                &State::Ended
            } else {
                ways.state()
            }
        }
        Some(_) | None => &State::Loading,
    };
    home::ways_step(project, state, kept)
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
            selected: None,
            keep: Keep::Idle,
            offer_limit: match wire_limits(&limits) {
                Some(bounds) => bounds.ways_batch_read_offer,
                None => 0,
            },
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
        self.selected = None;
        self.keep = Keep::Idle;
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
    pub fn can_edit(&self, client: &Client) -> bool {
        let Some(panel) = self.panel() else { return false };
        self.live(client) && self.edit.sending().is_none() && self.keep_idle() && editable(panel)
    }

    fn live(&self, client: &Client) -> bool {
        if !self.editable_watch {
            return false;
        }
        let Some(handle) = self.handle else { return false };
        let Some(document) = client.document(handle) else { return false };
        document.state == jig_client::State::Live && document.too_large.is_none()
    }

    fn contains(&self, name: &[u8]) -> bool {
        if let Some(draft) = self.edit.draft() {
            for pick in draft.picks() {
                if pick.name.as_ref() == name {
                    return true;
                }
            }
        } else {
            for row in self.offered() {
                if row.name.as_ref() == name {
                    return true;
                }
            }
        }
        false
    }

    #[must_use]
    pub fn selected(&self) -> Option<&[u8]> {
        if let Some(name) = &self.selected
            && self.contains(name)
        {
            return Some(name);
        }
        if let Some(draft) = self.edit.draft() {
            return Some(&draft.picks().first()?.name);
        }
        Some(&self.offered().first()?.name)
    }

    #[must_use]
    pub fn room(&self) -> bool {
        if let Some(panel) = self.panel() { self.edit.room(panel, self.offer_limit) } else { false }
    }

    #[must_use]
    pub fn removal(&self, name: &[u8]) -> Removal {
        if let Some(panel) = self.panel() { self.edit.removal(panel, name) } else { Removal::Unknown }
    }

    pub(crate) fn change_allowed(&self, client: &Client, name: &[u8]) -> bool {
        if !self.can_edit(client) {
            return false;
        }
        if let Some(draft) = self.edit.draft() {
            for offered in draft.offer() {
                if offered.as_ref() == name {
                    return true;
                }
            }
            return false;
        }
        self.contains(name)
    }

    #[must_use]
    pub const fn keeping(&self) -> Keep {
        self.keep
    }

    const fn keep_idle(&self) -> bool {
        match self.keep {
            Keep::Idle | Keep::Refused => true,
            Keep::Sending(_) | Keep::Kept => false,
        }
    }

    #[must_use]
    pub fn can_keep(&self, client: &Client) -> bool {
        let Edit::Clean = self.edit else { return false };
        let Some(panel) = self.panel() else { return false };
        self.keep_idle() && self.live(client) && (panel.written_default.is_some() || !panel.offered.is_empty())
    }

    pub(crate) fn keep(&mut self, client: &Client, serial: &mut u64, limits: Limits, out: &mut Queue<Request>) {
        if !self.can_keep(client) {
            return;
        }
        let Some(request) = dismissed::ask(dismissed::PersonFact::Ways { project: self.project }, &limits) else {
            self.keep = Keep::Refused;
            return;
        };
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.keep = Keep::Sending(key);
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    }

    pub(crate) fn act(
        &mut self,
        act: Act,
        client: &Client,
        next: &mut u64,
        serial: &mut u64,
        limits: Limits,
        out: &mut Queue<Request>,
    ) {
        if let Act::Select { name } = act {
            if self.contains(&name) {
                self.selected = Some(name);
            }
            return;
        }
        if !self.can_edit(client) {
            return;
        }
        let State::Shown(panel) = &self.state else { return };
        if let Act::Save { preview } = act {
            self.edit.save(preview, serial, limits, out);
        } else {
            self.edit.revise(panel, act, next, limits, out);
        }
        self.prune_selection();
    }

    fn prune_selection(&mut self) {
        if let Some(name) = &self.selected
            && self.contains(name)
        {
            return;
        }
        self.selected = if let Some(name) = self.selected() { Some(name.into()) } else { None };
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
        self.prune_selection();
        if let Some(old) = self.panel()
            && (!editable(&panel)
                || old.written_default != panel.written_default
                || old.own_ways != panel.own_ways
                || old.own.repository != panel.own.repository
                || old.offered != panel.offered
                || old.gallery != panel.gallery)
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
        self.prune_selection();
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
        if let Keep::Sending(held) = self.keep {
            if let Told::Answered { key, outcome } = told
                && *key == held
            {
                match dismissed::answer(outcome, limits) {
                    dismissed::Answer::Dismissed => {
                        self.keep = Keep::Kept;
                        out.push(Request::Show { address: Address::Home { project: self.project } });
                    }
                    dismissed::Answer::Unknown | dismissed::Answer::Refused => self.keep = Keep::Refused,
                }
                return true;
            }
            if let Told::Pending { key } = told
                && *key == held
            {
                if let Some(pending) = client.pending(*key)
                    && pending.progress == jig_client::Progress::Unknown
                {
                    self.keep = Keep::Refused;
                }
                return true;
            }
        }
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
                        self.prune_selection();
                        return true;
                    }
                    Some(document) => match document.state {
                        jig_client::State::Ended => None,
                        jig_client::State::Opening | jig_client::State::Behind => {
                            self.editable_watch = false;
                            self.edit.discard_draft(out);
                            self.prune_selection();
                            return true;
                        }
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
        self.selected = None;
    }
}

fn editable(panel: &w::WaysPanel) -> bool {
    panel.may_change && panel.written_default.is_some()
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
