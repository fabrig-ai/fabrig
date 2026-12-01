//! GitHub returns the whole tree; only the requested slice is kept (skein/docs/design/forge/github-operations.md, 1.5).
use super::{Bounds, Plan, Read, Request, Response, Stage, Step, api, document, size};
use crate::{api::Excess, measure::TREE_ENTRY_BYTES};
use skein_lib::{List, len_u64};

#[derive(Debug)]
pub(super) struct Page {
    start: u64,
    end: u64,
    seen: u64,
    bytes: u64,
    entries: List<api::TreeEntry>,
}
impl Page {
    pub(super) fn new() -> Self {
        Self { start: 0, end: 0, seen: 0, bytes: 0, entries: List::with_capacity(0) }
    }
    pub(super) fn admit(&mut self, page: u32, bounds: Bounds) -> Result<(), api::Error> {
        let index = page.checked_sub(1).ok_or(api::Error::Empty)?;
        let capacity = size::capacity(bounds, TREE_ENTRY_BYTES)?;
        let size = size::page_size(bounds, capacity)?;
        let width = u64::from(size);
        self.start = u64::from(index).checked_mul(width).expect("u32 page and size fit u64");
        self.end = self.start.checked_add(width).expect("u32 page times size fits u64");
        self.entries = List::with_capacity(size);
        Ok(())
    }
    fn row(&mut self, entry: api::TreeEntry, bounds: Bounds) -> Result<(), api::Error> {
        let index = self.seen;
        self.seen = index.checked_add(1).ok_or(api::Error::TooLarge(Excess::unnamed()))?;
        if index < self.start || index >= self.end {
            return Ok(());
        }
        let width = len_u64(TREE_ENTRY_BYTES);
        let width = width.checked_add(len_u64(entry.name.len())).ok_or(api::Error::TooLarge(Excess::unnamed()))?;
        self.bytes = self.bytes.checked_add(width).ok_or(api::Error::TooLarge(Excess::unnamed()))?;
        if self.bytes <= u64::from(bounds.answer_bytes) {
            self.entries.push(entry).expect("page capacity checked");
        }
        Ok(())
    }
}
impl Plan {
    pub(super) fn tree_initial(&mut self) -> Result<Step, api::Error> {
        let Read::Tree { object, .. } = self.read else { return Err(api::Error::InvalidAnswer) };
        let row = self.row.as_ref().ok_or(api::Error::InvalidAnswer)?;
        let request = Request::Tree { owner: row.owner.clone(), name: row.name.clone(), object };
        self.stage = Stage::Tree;
        Ok(self.send(request))
    }
    pub(super) fn tree_row(&mut self, row: document::Row, bounds: Bounds) -> Result<(), api::Error> {
        if self.stage != Stage::Tree {
            return Err(api::Error::InvalidAnswer);
        }
        let document::Row::TreeEntry(entry) = row else { return Err(api::Error::InvalidAnswer) };
        self.tree.row(entry, bounds)
    }
    pub(super) fn tree_done(&mut self, truncated: bool, bounds: Bounds) -> Result<Option<Step>, api::Error> {
        if self.stage != Stage::Tree {
            return Err(api::Error::InvalidAnswer);
        }
        let Response::Body { .. } = self.response else { return Err(api::Error::InvalidAnswer) };
        if truncated {
            return Err(api::Error::TooLarge(Excess::unnamed()));
        }
        let limit = u64::from(bounds.answer_bytes);
        if self.tree.bytes > limit {
            return Err(api::Error::TooLarge(Excess::exact(api::Bound::AnswerBytes, limit, self.tree.bytes)));
        }
        let more = self.tree.seen > self.tree.end;
        let entries = core::mem::replace(&mut self.tree.entries, List::with_capacity(0)).into_boxed();
        self.terminal(api::Answer::Tree { entries, more }, bounds)
    }
}
