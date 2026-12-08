//! The Settings batch and its keyed write (temper/docs/design/client/pages/settings-workflow.md, 1).
use super::{Act, Handle, Limits, Owner, Request, Told, c, w, wire, wire_limits};
use alloc::boxed::Box;
use jig_client::{Client, Key, Readable, Readout};
use skein_lib::bytes::copy_of;
use skein_lib::{List, Queue};
use w::Record;

#[derive(Debug)]
pub enum Edit {
    Clean,
    Draft(Box<Draft>),
    Pending { key: Key, draft: Option<Box<Draft>> },
    Opened(u64),
    Pushed(w::WaysPushed),
    Refused(w::WaysRefused),
    CoreRefused(Box<[u8]>),
    Unconfirmed,
}

#[derive(Clone, Debug)]
pub struct Pick {
    pub name: Box<[u8]>,
    pub removed: bool,
}

#[derive(Debug)]
pub struct Draft {
    picks: List<Pick>,
    batch: w::WaysBatchRead,
    preview: Preview,
}

#[derive(Debug)]
pub enum Preview {
    Reading(Handle),
    Answered { handle: Handle, answer: Box<w::WaysBatchAnswer> },
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    Allowed,
    LastExit,
    Unknown,
}

impl Draft {
    #[must_use]
    pub const fn preview(&self) -> &Preview {
        &self.preview
    }

    #[must_use]
    pub fn picks(&self) -> &[Pick] {
        self.picks.as_slice()
    }

    #[must_use]
    pub fn offer(&self) -> &[Box<[u8]>] {
        self.batch.offer.as_slice()
    }

    #[must_use]
    pub fn answer(&self) -> Option<&w::WaysBatchAnswer> {
        if let Preview::Answered { answer, .. } = &self.preview { Some(answer) } else { None }
    }

    #[must_use]
    pub fn ready(&self) -> Option<Handle> {
        let Preview::Answered { handle, answer } = &self.preview else { return None };
        if !answer.faults.is_empty() || answer.past != 0 || !same_order(&self.batch.offer, &answer.ways) {
            return None;
        }
        for row in &answer.ways {
            if !row.faults.is_empty() {
                return None;
            }
        }
        Some(*handle)
    }
}

impl Edit {
    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        self.discard_draft(out);
        *self = Self::Clean;
    }

    pub(super) fn discard_draft(&mut self, out: &mut Queue<Request>) {
        if let Self::Draft(draft) = self {
            if let Preview::Reading(handle) = draft.preview {
                out.push(Request::Client(jig_client::Event::Unwatch { handle }));
            }
            *self = Self::Clean;
        } else if let Self::Pending { draft, .. } = self {
            *draft = None;
        }
    }

    #[must_use]
    pub fn draft(&self) -> Option<&Draft> {
        match self {
            Self::Draft(draft) | Self::Pending { draft: Some(draft), .. } => Some(draft),
            Self::Clean
            | Self::Pending { draft: None, .. }
            | Self::Opened(_)
            | Self::Pushed(_)
            | Self::Refused(_)
            | Self::CoreRefused(_)
            | Self::Unconfirmed => None,
        }
    }

    pub(super) fn room(&self, panel: &w::WaysPanel, offer_limit: u32) -> bool {
        let count = if let Some(draft) = self.draft() { draft.batch.offer.len() } else { panel.offered.len() };
        count < offer_limit
    }

    pub(super) fn removal(&self, panel: &w::WaysPanel, name: &[u8]) -> Removal {
        if let Some(draft) = self.draft() {
            let Some(answer) = draft.answer() else { return Removal::Unknown };
            if !same_order(&draft.batch.offer, &answer.ways) {
                return Removal::Unknown;
            }
            for exit in &answer.exits {
                if exit.name.as_ref() != name && draft.batch.offer.as_slice().contains(&exit.name) {
                    return Removal::Allowed;
                }
            }
        } else {
            for row in &panel.offered {
                if row.name.as_ref() != name && row.exit.is_some() {
                    return Removal::Allowed;
                }
            }
        }
        Removal::LastExit
    }

    pub(super) fn revise(
        &mut self,
        panel: &w::WaysPanel,
        act: Act,
        next: &mut u64,
        limits: Limits,
        out: &mut Queue<Request>,
    ) {
        let Some(default) = &panel.written_default else { return };
        let Some(bounds) = wire_limits(&limits) else { return };
        let mut picks = if let Some(draft) = self.draft() { draft.picks.clone() } else { initial_picks(panel) };
        let room = self.room(panel, bounds.ways_batch_read_offer);
        let changed = match act {
            Act::MoveEarlier { name } => move_earlier(&mut picks, &name),
            Act::Add { name } => room && add(&mut picks, panel, &name),
            Act::Remove { name } => {
                self.removal(panel, &name) == Removal::Allowed && set_removed(&mut picks, &name, true)
            }
            Act::Restore { name } => room && set_removed(&mut picks, &name, false),
            Act::Select { .. }
            | Act::Examples { .. }
            | Act::Describe { .. }
            | Act::Change { .. }
            | Act::Keep
            | Act::Later
            | Act::Save { .. } => return,
        };
        if !changed {
            return;
        }
        let mut offer = List::with_capacity(bounds.ways_batch_read_offer);
        for pick in &picks {
            if !pick.removed {
                offer.push(pick.name.clone()).expect("picks fit the offer");
            }
        }
        let mut default = default.key.clone();
        for pick in &picks {
            if pick.removed && default.as_ref() == Some(&pick.name) {
                default = None;
            }
        }
        self.discard_draft(out);
        if same_order(&offer, &panel.offered) {
            return;
        }
        let batch = w::WaysBatchRead { project: panel.project, offer, default, files: List::with_capacity(0) };
        let preview = match read(&batch, next, limits, out) {
            Some(handle) => Preview::Reading(handle),
            None => Preview::Unavailable,
        };
        *self = Self::Draft(Box::new(Draft { picks, batch, preview }));
    }

    pub(super) fn save(&mut self, preview: Handle, serial: &mut u64, limits: Limits, out: &mut Queue<Request>) {
        let Self::Draft(draft) = self else { return };
        if draft.ready() != Some(preview) {
            return;
        }
        let project = draft.batch.project;
        let request = w::Request::WriteWays(w::WriteWays { batch: draft.batch.clone() });
        let Some(request) = crate::forge::family::scoped_request(c::Scope::Project(project), request, &limits) else {
            *self = Self::Unconfirmed;
            return;
        };
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        let Self::Draft(draft) = core::mem::replace(self, Self::Clean) else { unreachable!("ready draft") };
        *self = Self::Pending { key, draft: Some(draft) };
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    }

    pub(super) fn told(&mut self, told: &Told, client: &Client, limits: Limits) -> bool {
        match told {
            Told::Page { handle, page } => {
                let Self::Draft(draft) = self else { return false };
                let Preview::Reading(held) = draft.preview else { return false };
                if held != *handle {
                    return false;
                }
                draft.preview = preview(page, *handle, &draft.batch, limits);
                true
            }
            Told::Answered { key, outcome } if self.sending() == Some(*key) => {
                *self = answered(crate::forge::findings::outcome(outcome, limits));
                true
            }
            Told::Pending { key } if self.sending() == Some(*key) => {
                if let Some(pending) = client.pending(*key)
                    && pending.progress == jig_client::Progress::Unknown
                {
                    *self = Self::Unconfirmed;
                }
                true
            }
            Told::Answered { .. }
            | Told::Pending { .. }
            | Told::Link { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Changed { .. }
            | Told::Text { .. }
            | Told::Ended { .. } => false,
        }
    }

    #[must_use]
    pub const fn sending(&self) -> Option<Key> {
        if let Self::Pending { key, .. } = self { Some(*key) } else { None }
    }
}

fn answered(outcome: Option<w::Outcome>) -> Edit {
    if let Some(w::Outcome::Opened(result)) = outcome {
        Edit::Opened(result.task)
    } else if let Some(w::Outcome::WaysPushed(result)) = outcome {
        Edit::Pushed(result)
    } else if let Some(w::Outcome::WaysRefused(refused)) = outcome {
        Edit::Refused(refused)
    } else if let Some(w::Outcome::CoreRefused(refused)) = outcome {
        Edit::CoreRefused(refused.refusal)
    } else {
        Edit::Unconfirmed
    }
}

fn initial_picks(panel: &w::WaysPanel) -> List<Pick> {
    let mut picks = List::with_capacity(panel.offered.len().checked_add(panel.gallery.len()).expect("bounded rows"));
    for row in &panel.offered {
        picks.push(Pick { name: row.name.clone(), removed: false }).expect("one pick per offered way");
    }
    picks
}

fn add(picks: &mut List<Pick>, panel: &w::WaysPanel, name: &[u8]) -> bool {
    for row in &panel.offered {
        if row.name.as_ref() == name {
            return false;
        }
    }
    for row in &panel.gallery {
        if row.name.as_ref() == name && super::gallery_addable(row) {
            if let Some(at) = position(picks, name) {
                let pick = picks.get(at).expect("a named pick");
                if !pick.removed {
                    return false;
                }
                let mut ordered = List::with_capacity(picks.capacity());
                for pick in &*picks {
                    if pick.name.as_ref() != name {
                        ordered.push(pick.clone()).expect("subset of the picks");
                    }
                }
                *picks = ordered;
            }
            picks.push(Pick { name: copy_of(name), removed: false }).expect("one pick per catalogue or gallery entry");
            return true;
        }
    }
    false
}

fn set_removed(picks: &mut List<Pick>, name: &[u8], removed: bool) -> bool {
    let Some(at) = position(picks, name) else { return false };
    let pick = picks.get_mut(at).expect("a named pick");
    if pick.removed == removed {
        return false;
    }
    pick.removed = removed;
    true
}

fn move_earlier(picks: &mut List<Pick>, name: &[u8]) -> bool {
    let mut index = 0_u32;
    let mut previous = None;
    for pick in &*picks {
        if !pick.removed {
            if pick.name.as_ref() == name {
                let Some(earlier) = previous else { return false };
                let mut item = copy_of(name);
                core::mem::swap(&mut picks.get_mut(earlier).expect("previous pick").name, &mut item);
                picks.get_mut(index).expect("named pick").name = item;
                return true;
            }
            previous = Some(index);
        }
        index = index.checked_add(1).expect("bounded picks");
    }
    false
}

fn position(picks: &List<Pick>, name: &[u8]) -> Option<u32> {
    let mut index = 0_u32;
    for pick in picks {
        if pick.name.as_ref() == name {
            return Some(index);
        }
        index = index.checked_add(1).expect("bounded picks");
    }
    None
}

fn same_order(offer: &List<Box<[u8]>>, rows: &List<w::WayRow>) -> bool {
    if offer.len() != rows.len() {
        return false;
    }
    for (name, row) in offer.iter().zip(rows) {
        if *name != row.name {
            return false;
        }
    }
    true
}

fn read(batch: &w::WaysBatchRead, next: &mut u64, limits: Limits, out: &mut Queue<Request>) -> Option<Handle> {
    let bounds = wire_limits(&limits)?;
    let bytes = (w::Reading { read: w::Read::WaysBatch(batch.clone()) }).encode(&bounds).ok()?;
    let handle = Handle { asker: Owner::Pages.asker(), number: *next };
    *next = next.checked_add(1).expect("page handles fit");
    out.push(Request::Client(jig_client::Event::Read {
        handle,
        read: Readable::Family {
            scope: c::Scope::Project(batch.project),
            window: c::Window { rows: 0, after: None },
            record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        },
    }));
    Some(handle)
}

fn preview(page: &Readout, handle: Handle, batch: &w::WaysBatchRead, limits: Limits) -> Preview {
    let Readout::Family { family: wire::FORGE, record: Some(bytes) } = page else { return Preview::Unavailable };
    let Some(bounds) = wire_limits(&limits) else { return Preview::Unavailable };
    let Some(answer) = wire::decode_ways_batch_answer(bytes, &bounds) else { return Preview::Unavailable };
    // A whole-batch refusal has no way rows. No other partial or reordered response describes this offer.
    let refused = answer.ways.is_empty() && (!answer.faults.is_empty() || answer.past != 0);
    if same_order(&batch.offer, &answer.ways) || refused {
        return Preview::Answered { handle, answer: Box::new(answer) };
    }
    Preview::Unavailable
}
