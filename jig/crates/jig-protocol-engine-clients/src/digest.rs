//! Whole-document and held part digests (jig/docs/design/protocol/client/README.md, 5).
use alloc::boxed::Box;
use jig_client_protocol_wire::{self as w, Record as _};
use skein_lib::{
    List, Map,
    sha256::{self, Sha256},
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Row {
    Task(u64),
    Need(jig_domain_core_vocabulary::documents::Cursor),
}

// A watch's asks are fixed: the slot identifies the owner, kind and version.
type PartKey = (Row, u32);

#[derive(Debug)]
pub(crate) struct State {
    prefix: Sha256,
    opening: Option<[u8; 32]>,
    held: Option<Made>,
    pending: Option<Made>,
}

#[derive(Debug)]
pub(crate) struct Made {
    bytes: [u8; 32],
    parts: Map<PartKey, [u8; 32]>,
    busy: bool,
}

impl Made {
    pub(crate) fn bytes(&self) -> [u8; 32] {
        self.bytes
    }
}

pub(crate) struct Prepared {
    pub document: w::Owned,
    pub made: Made,
}

pub(crate) enum Compare {
    Whole,
    Unchanged,
    Equal,
}

impl State {
    pub(crate) fn new(layout: &[u8; 32], subject: &[u8], holds: Option<w::Digest>) -> Self {
        let mut prefix = Sha256::new();
        prefix.update(layout);
        prefix.update(subject);
        let opening = match holds {
            Some(digest) => Some(digest.bytes),
            None => None,
        };
        Self { prefix, opening, held: None, pending: None }
    }

    pub(crate) fn compare(&self, made: &Made) -> Compare {
        if let Some(held) = &self.held {
            if held.bytes == made.bytes {
                return Compare::Equal;
            }
        } else if self.opening == Some(made.bytes) && !made.busy {
            return Compare::Unchanged;
        }
        Compare::Whole
    }

    pub(crate) fn taken(&mut self, made: Made) {
        self.opening = None;
        self.held = Some(made);
    }

    pub(crate) fn held(&self) -> Option<[u8; 32]> {
        Some(self.held.as_ref()?.bytes)
    }

    pub(crate) fn stage(&mut self, made: Made) {
        self.pending = Some(made);
    }

    pub(crate) fn sent(&mut self) {
        let made = self.pending.take().expect("streamed delivery holds its digest");
        self.taken(made);
    }

    pub(crate) fn discard(&mut self) {
        self.pending = None;
    }

    pub(crate) fn whole(&self, document: w::Owned) -> Prepared {
        let mut hash = self.prefix.clone();
        hash.update(&document.record);
        let made = Made { bytes: hash.finish(), parts: Map::with_capacity(0), busy: false };
        Prepared { document, made }
    }

    fn part(&self, key: PartKey) -> Option<[u8; 32]> {
        self.held.as_ref()?.parts.get(&key).copied()
    }
}

/// Each row is written both as sent and with its part list empty. The
/// ordered digests follow the whole stripped record, not each row's bytes.
pub(crate) struct Parts {
    bare: List<Box<[u8]>>,
    ordered: List<[u8; 32]>,
    kept: Map<PartKey, [u8; 32]>,
    busy: bool,
}

impl Parts {
    pub(crate) fn new(rows: u32, parts: u32) -> Self {
        let entries = rows.checked_mul(parts).expect("bounded row and part counts");
        Self {
            bare: List::with_capacity(rows),
            ordered: List::with_capacity(entries),
            kept: Map::with_capacity(entries),
            busy: false,
        }
    }

    pub(crate) fn task_row(
        &mut self,
        state: &State,
        task: u64,
        mut row: w::TaskLine,
        limits: &w::Limits,
    ) -> Result<Box<[u8]>, w::Problem> {
        let encoded = row.encode(limits)?;
        let parts = core::mem::replace(&mut row.parts, List::with_capacity(0));
        self.parts(state, Row::Task(task), &parts, limits)?;
        self.bare.push(row.encode(limits)?).expect("one bare row per delivered row");
        Ok(encoded)
    }

    pub(crate) fn need_row(
        &mut self,
        state: &State,
        cursor: jig_domain_core_vocabulary::documents::Cursor,
        mut row: w::InboxEntry,
        limits: &w::Limits,
    ) -> Result<Box<[u8]>, w::Problem> {
        let encoded = row.encode(limits)?;
        let parts = core::mem::replace(&mut row.parts, List::with_capacity(0));
        self.parts(state, Row::Need(cursor), &parts, limits)?;
        self.bare.push(row.encode(limits)?).expect("one bare row per delivered row");
        Ok(encoded)
    }

    fn parts(
        &mut self,
        state: &State,
        row: Row,
        parts: &List<w::RowPart>,
        limits: &w::Limits,
    ) -> Result<(), w::Problem> {
        for index in 0..parts.len() {
            let part = parts.get(index).expect("part in row");
            let key = (row, index);
            let busy = match part {
                w::RowPart::Failed(value) => value.why == w::PartFailure::Busy,
                w::RowPart::Value(_) | w::RowPart::NotServed(_) | w::RowPart::Unknown | w::RowPart::Nothing => false,
            };
            let digest = if busy {
                self.busy = true;
                state.part(key)
            } else {
                Some(sha256::digest(&part.encode(limits)?))
            };
            let effective = if let Some(digest) = digest {
                self.kept.insert(key, digest).expect("part table bounded by the document");
                digest
            } else {
                sha256::digest(&part.encode(limits)?)
            };
            self.ordered.push(effective).expect("part order bounded by the document");
        }
        Ok(())
    }

    pub(crate) fn bare(&self) -> &List<Box<[u8]>> {
        &self.bare
    }

    pub(crate) fn finish(self, state: &State, bare: &w::DeliveryValue, limits: &w::Limits) -> Result<Made, w::Problem> {
        let record = bare.encode(limits)?;
        let mut hash = state.prefix.clone();
        hash.update(&record);
        for part in &self.ordered {
            hash.update(part);
        }
        Ok(Made { bytes: hash.finish(), parts: self.kept, busy: self.busy })
    }
}
