//! The project's ways watch and the open stop card (temper/docs/design/client/forge/records.md, 13).
use crate::forge::{Limits, wire_limits};
use crate::pages::{Request, accounts, contains, handle, unwatch};
use crate::{Address, Limits as PageLimits, forge::dismissed, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Key, Latest, Told, Watchable, contract as c};
use skein_lib::{Duration, Env, Queue, Time};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Classes, classes_from};

mod edit;
pub use edit::{Draft, Edit, Pick, Preview, Removal};

/// Whether the line client has ways to keep or change (client/pages/settings-workflow.md, 1).
#[must_use]
pub fn configured(root: &dyn super::Root, project: u32) -> Option<bool> {
    let forge = root.forge();
    if forge.dismissed(dismissed::PersonFact::Ways { project }) == Some(true) {
        return Some(true);
    }
    let kept = if forge.settled() || forge.dismissed_too_large(root.client()).is_some() { Some(false) } else { None };
    let ways = root.pages().project_ways()?;
    if ways.project() != project {
        return None;
    }
    if ways.too_large(root.client()).is_some() {
        return None;
    }
    configured_from(project, ways.state(), kept)
}

/// A kept choice, a live write or own ways counts as configured. Both reads must be settled to say otherwise.
/// Pass `Some(false)` for `kept` if the dismissals watch was refused or ended.
#[must_use]
pub fn configured_from(project: u32, state: &State, kept: Option<bool>) -> Option<bool> {
    if kept == Some(true) {
        return Some(true);
    }
    match state {
        State::Shown(panel) if panel.project == project && (panel.writing.is_some() || panel.own_ways) => Some(true),
        State::Shown(panel) if panel.project == project => kept,
        State::Loading | State::Ended | State::Shown(_) => None,
    }
}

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
    Examples { open: bool },
    Add { name: Box<[u8]> },
    Remove { name: Box<[u8]> },
    Restore { name: Box<[u8]> },
    Describe { words: Box<[u8]> },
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
    watch: Watch,
    state: State,
    classes: Option<Classes>,
    edit: Edit,
    editable_watch: bool,
    selected: Option<Box<[u8]>>,
    examples: bool,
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

/// One-based position in the project's offer, or zero when absent.
#[must_use]
pub fn place(offered: &[w::WayRow], name: &[u8]) -> u32 {
    for (index, row) in offered.iter().enumerate() {
        if row.name.as_ref() == name {
            return u32::try_from(index).expect("offered ways fit").checked_add(1).expect("offer position fits");
        }
    }
    0
}

/// One page's watch. Jig handles Busy and dropped streams without ending the handle.
#[derive(Debug)]
pub(super) struct Watch {
    project: u32,
    handle: Option<Handle>,
    retry_at: Option<Time>,
    span: Option<Duration>,
    retry_ended: bool,
}

pub(super) enum Update {
    Unrelated,
    Behind,
    TooLarge,
    Ended,
    Shown(Box<w::WaysPanel>),
}

impl Watch {
    pub(super) fn new(project: u32, next: &mut u64, env: &Env<PageLimits>, out: &mut Queue<Request>) -> Self {
        let mut read = Self { project, handle: None, retry_at: None, span: None, retry_ended: true };
        read.open(next, env, out);
        read
    }

    fn open(&mut self, next: &mut u64, env: &Env<PageLimits>, out: &mut Queue<Request>) {
        self.retry_at = None;
        if let Some(subject) = watch(self.project, &env.limits.forge) {
            let handle = handle(next);
            self.handle = Some(handle);
            out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
        } else {
            self.retry(env);
        }
    }

    fn retry(&mut self, env: &Env<PageLimits>) {
        let backoff = env.limits.client.domain.backoff;
        let span = match self.span {
            Some(span) => span.saturating_mul(2).min(backoff.most),
            None => backoff.first,
        };
        self.span = Some(span);
        self.retry_at = Some(env.now.saturating_add(span));
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.retry_at
    }

    fn wanted(&self, client: &Client) -> bool {
        if let jig_client::Link::SignedOut | jig_client::Link::OutOfDate = client.link().state {
            return false;
        }
        match accounts::current_me(client) {
            Some(me) => contains(me, Some(self.project)),
            None => true,
        }
    }

    pub(super) fn fire(&mut self, client: &Client, next: &mut u64, env: &Env<PageLimits>, out: &mut Queue<Request>) {
        if let Some(at) = self.retry_at
            && at <= env.now
        {
            self.retry_at = None;
            if self.wanted(client) {
                self.open(next, env, out);
            }
        }
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(handle) = self.handle {
            unwatch(handle, out);
        }
    }

    fn end(&mut self, client: &Client, env: &Env<PageLimits>, out: &mut Queue<Request>, retry: bool) -> Update {
        self.leave(out);
        self.handle = None;
        if retry && self.wanted(client) {
            self.retry(env);
        }
        Update::Ended
    }

    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        env: &Env<PageLimits>,
        out: &mut Queue<Request>,
    ) -> Update {
        if let Told::Ended { handle, .. } = told
            && Some(*handle) == self.handle
        {
            return self.end(client, env, out, self.retry_ended);
        }
        let Told::Changed { handle } = told else { return Update::Unrelated };
        if Some(*handle) != self.handle {
            return Update::Unrelated;
        }
        let Some(document) = client.document(*handle) else { return Update::Unrelated };
        if document.too_large.is_some() {
            return Update::TooLarge;
        }
        let panel = match document.state {
            jig_client::State::Ended => None,
            jig_client::State::Opening | jig_client::State::Behind => return Update::Behind,
            jig_client::State::Live => match document.latest {
                Some(Latest::Family(record)) => panel(record, env.limits.forge),
                Some(Latest::Jig(_)) | None => None,
            },
        };
        if let Some(panel) = panel
            && panel.project == self.project
        {
            self.span = None;
            Update::Shown(Box::new(panel))
        } else {
            self.end(client, env, out, true)
        }
    }
}

impl ProjectWays {
    pub(crate) fn new(project: u32, next: &mut u64, env: &Env<PageLimits>, out: &mut Queue<Request>) -> Self {
        let watch = Watch::new(project, next, env, out);
        let state = if watch.handle.is_some() { State::Loading } else { State::Ended };
        Self {
            watch,
            state,
            classes: None,
            edit: Edit::Clean,
            editable_watch: false,
            selected: None,
            examples: false,
            keep: Keep::Idle,
            offer_limit: match wire_limits(&env.limits.forge) {
                Some(bounds) => bounds.ways_batch_read_offer,
                None => 0,
            },
        }
    }
    /// A role talk uses ways only for delegate tag colours
    /// (temper/docs/design/client/tui/pages/waiting.md, 3). A terminal refusal
    /// leaves the tags without way colours until the page is opened again.
    pub(super) fn for_talk(project: u32, next: &mut u64, env: &Env<PageLimits>, out: &mut Queue<Request>) -> Self {
        let mut ways = Self::new(project, next, env, out);
        ways.watch.retry_ended = false;
        ways
    }

    pub(super) fn fire(&mut self, client: &Client, next: &mut u64, env: &Env<PageLimits>, out: &mut Queue<Request>) {
        self.watch.fire(client, next, env, out);
    }
    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.watch.next_deadline()
    }
    pub(crate) fn leave(&mut self, out: &mut Queue<Request>) {
        self.leave_settings(out);
        self.watch.leave(out);
    }
    pub(crate) fn leave_settings(&mut self, out: &mut Queue<Request>) {
        self.edit.leave(out);
        self.selected = None;
        self.examples = false;
        self.keep = Keep::Idle;
    }
    #[must_use]
    pub const fn examples(&self) -> bool {
        self.examples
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
        let Some(handle) = self.watch.handle else { return false };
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
        let Some(request) = dismissed::ask(dismissed::PersonFact::Ways { project: self.project() }, &limits) else {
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
        if let Act::Examples { open } = act {
            self.examples = open && self.too_large(client).is_none() && self.panel().is_some();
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
        self.watch.project
    }
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }
    fn show(&mut self, panel: Box<w::WaysPanel>, out: &mut Queue<Request>) {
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
        self.classes = checked_classes(panel.classes.as_ref());
        self.state = State::Shown(panel);
        self.prune_selection();
    }
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.watch.handle?)?.too_large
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
    pub(crate) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        env: &Env<PageLimits>,
        out: &mut Queue<Request>,
    ) -> bool {
        let limits = env.limits.forge;
        if let Keep::Sending(held) = self.keep {
            if let Told::Answered { key, outcome } = told
                && *key == held
            {
                match dismissed::answer(outcome, limits) {
                    dismissed::Answer::Dismissed => {
                        self.keep = Keep::Kept;
                        out.push(Request::Show { address: Address::Home { project: self.project() } });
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
        match self.watch.told(told, client, env, out) {
            Update::Unrelated => return false,
            Update::Shown(panel) => self.show(panel, out),
            update @ (Update::Behind | Update::TooLarge | Update::Ended) => {
                self.editable_watch = false;
                self.edit.discard_draft(out);
                if let Update::TooLarge | Update::Ended = update {
                    self.classes = None;
                }
                if let Update::Ended = update {
                    self.state = State::Ended;
                    self.selected = None;
                }
                self.prune_selection();
            }
        }
        true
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
