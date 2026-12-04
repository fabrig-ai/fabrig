//! The Settings order edit and its keyed Save (temper/docs/design/client/pages/settings-workflow.md, 1).
use super::{Handle, Limits, Owner, Request, Told, c, w, wire, wire_limits};
use alloc::boxed::Box;
use jig_client::{Client, Key, Readable, Readout};
use skein_lib::{List, Queue};
use w::Record;

#[derive(Debug)]
pub enum Edit {
    Clean,
    Draft(Box<Draft>),
    Pending(Key),
    Opened(u64),
    Pushed(w::WaysPushed),
    Refused(w::WaysRefused),
    CoreRefused(Box<[u8]>),
    Unconfirmed,
}

#[derive(Debug)]
pub struct Draft {
    batch: w::WaysBatchRead,
    preview: Preview,
}

#[derive(Debug)]
pub enum Preview {
    Reading(Handle),
    Ready(Handle),
    Faulted(Box<w::WaysBatchAnswer>),
    Unavailable,
}

impl Draft {
    #[must_use]
    pub const fn preview(&self) -> &Preview {
        &self.preview
    }

    #[must_use]
    pub fn offer(&self) -> &[Box<[u8]>] {
        self.batch.offer.as_slice()
    }
}

#[must_use]
pub fn can_edit(panel: &w::WaysPanel) -> bool {
    panel.may_change && panel.written_default.is_some() && panel.offered.len() > 1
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
        }
    }

    pub(super) fn move_earlier(
        &mut self,
        panel: &w::WaysPanel,
        name: &[u8],
        next: &mut u64,
        limits: Limits,
        out: &mut Queue<Request>,
    ) {
        let Some(default) = &panel.written_default else { return };
        let offered = match self {
            Self::Draft(draft) => draft.batch.offer.clone(),
            Self::Pending(_) => return,
            Self::Clean
            | Self::Opened(_)
            | Self::Pushed(_)
            | Self::Refused(_)
            | Self::CoreRefused(_)
            | Self::Unconfirmed => names(&panel.offered),
        };
        let Some(offer) = moved(offered, name) else { return };
        self.discard_draft(out);
        if same_order(&offer, &panel.offered) {
            return;
        }
        let batch = w::WaysBatchRead {
            project: panel.project,
            offer,
            default: default.key.clone(),
            files: List::with_capacity(0),
        };
        let preview = match read(&batch, next, limits, out) {
            Some(handle) => Preview::Reading(handle),
            None => Preview::Unavailable,
        };
        *self = Self::Draft(Box::new(Draft { batch, preview }));
    }

    pub(super) fn save(&mut self, preview: Handle, serial: &mut u64, limits: Limits, out: &mut Queue<Request>) {
        let Self::Draft(draft) = self else { return };
        let Preview::Ready(handle) = draft.preview else { return };
        if handle != preview {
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
        *self = Self::Pending(key);
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    }

    pub(super) fn told(&mut self, told: &Told, client: &Client, limits: Limits) -> bool {
        match told {
            Told::Page { handle, page } => {
                let Self::Draft(draft) = self else { return false };
                if !draft.reading(*handle) {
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
        if let Self::Pending(key) = self { Some(*key) } else { None }
    }
}

impl Draft {
    fn reading(&self, handle: Handle) -> bool {
        if let Preview::Reading(held) = self.preview { held == handle } else { false }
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

fn names(rows: &List<w::WayRow>) -> List<Box<[u8]>> {
    let mut names = List::with_capacity(rows.len());
    for row in rows {
        names.push(row.name.clone()).expect("one name per offered way");
    }
    names
}

fn moved(mut offer: List<Box<[u8]>>, name: &[u8]) -> Option<List<Box<[u8]>>> {
    let index = offered_at(&offer, name)?;
    let earlier = index.checked_sub(1)?;
    let mut item = Box::default();
    core::mem::swap(offer.get_mut(index).expect("found the named way"), &mut item);
    core::mem::swap(offer.get_mut(earlier).expect("way before the named way"), &mut item);
    *offer.get_mut(index).expect("found the named way") = item;
    Some(offer)
}

fn offered_at(offer: &List<Box<[u8]>>, name: &[u8]) -> Option<u32> {
    let mut index = 0_u32;
    for item in offer {
        if item.as_ref() == name {
            return Some(index);
        }
        index = index.checked_add(1).expect("bounded offer");
    }
    None
}

pub(super) fn same_offers(old: &List<w::WayRow>, new: &List<w::WayRow>) -> bool {
    if old.len() != new.len() {
        return false;
    }
    for (old, new) in old.iter().zip(new) {
        if old.name != new.name {
            return false;
        }
    }
    true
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
    if !answer.faults.is_empty() || answer.past != 0 {
        return Preview::Faulted(Box::new(answer));
    }
    for row in &answer.ways {
        if !row.faults.is_empty() {
            return Preview::Faulted(Box::new(answer));
        }
    }
    if same_order(&batch.offer, &answer.ways) { Preview::Ready(handle) } else { Preview::Unavailable }
}
