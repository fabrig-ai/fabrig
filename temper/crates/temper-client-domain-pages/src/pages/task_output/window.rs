//! Whole, ordered pages bounded by chunk and gap bytes (temper/docs/design/client/pages/task-output.md, 3).

use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Map};

#[derive(Debug)]
pub(super) struct Window {
    pages: Map<i128, Page>,
    bound: u64,
    bytes: u128,
    holds_end: bool,
}

#[derive(Debug)]
struct Page {
    before: Option<c::Cursor>,
    after: c::Cursor,
    records: List<c::OutputRecord>,
    bytes: u128,
}

impl Window {
    pub(super) fn new(bound: u64) -> Self {
        // Every nonempty page spends at least one byte, except for begin and end.
        // Allow those, an empty first answer, and a page just before trimming.
        let pages = u32::try_from(bound.saturating_add(4)).unwrap_or(u32::MAX);
        Self { pages: Map::with_capacity(pages), bound, bytes: 0, holds_end: false }
    }

    pub(super) fn before(&self) -> Option<&c::Cursor> {
        self.pages.first()?.1.before.as_ref()
    }

    pub(super) fn after(&self) -> Option<&c::Cursor> {
        Some(&self.pages.last()?.1.after)
    }

    pub(super) fn holds_head(&self) -> bool {
        self.pages.first().is_some() && self.before().is_none()
    }

    pub(super) const fn holds_end(&self) -> bool {
        self.holds_end
    }

    pub(super) fn reach(&self) -> (u64, bool) {
        let Some((_, page)) = self.pages.last() else { return (0, false) };
        let Some(last) = page.records.last() else { return (0, false) };
        let ended = match last.part {
            c::OutputPart::End(_) => true,
            c::OutputPart::Begin(_) | c::OutputPart::Chunk(_) | c::OutputPart::Gap(_) => false,
        };
        (last.at.saturating_add(weight(last)), ended)
    }

    pub(super) fn records(&self) -> Box<[c::OutputRecord]> {
        let mut count = 0_u32;
        for (_, page) in &self.pages {
            count = count.checked_add(page.records.len()).expect("records fit the drawn window");
        }
        let mut records = List::with_capacity(count);
        for (_, page) in &self.pages {
            for record in &page.records {
                records.push(record.clone()).expect("counted records fit");
            }
        }
        records.into_boxed()
    }

    pub(super) fn page(&mut self, from: &c::OutputFrom, page: c::OutputPage, place: &c::OutputProcess) {
        let earlier = match from {
            c::OutputFrom::Before(_) => true,
            c::OutputFrom::After(_) | c::OutputFrom::Start | c::OutputFrom::End => false,
        };
        match from {
            c::OutputFrom::End | c::OutputFrom::Start => {
                *self = Self::new(self.bound);
                self.holds_end = true;
            }
            c::OutputFrom::After(_) if page.records.is_empty() => {
                self.holds_end = true;
                return;
            }
            c::OutputFrom::After(_) | c::OutputFrom::Before(_) => {}
        }
        let index = if earlier {
            match self.pages.first() {
                Some((first, _)) => first.checked_sub(1).expect("page order fits"),
                None => 0,
            }
        } else {
            match self.pages.last() {
                Some((last, _)) => last.checked_add(1).expect("page order fits"),
                None => 0,
            }
        };
        let mut bytes = 0_u128;
        for record in &page.records {
            bytes = bytes.saturating_add(u128::from(weight(record)));
        }
        self.bytes = self.bytes.saturating_add(bytes);
        let held = Page { before: page.before, after: page.after, records: page.records, bytes };
        let replaced = self.pages.insert(index, held).expect("the window has room for one more page");
        assert!(replaced.is_none(), "pages are put past an edge");
        self.trim(earlier);
        if let c::OutputFrom::After(_) = from {
            let (reach, ended) = self.reach();
            if reach >= place.length && (place.end.is_none() || ended) {
                self.holds_end = true;
            }
        }
    }

    fn trim(&mut self, earlier: bool) {
        for _ in 1..self.pages.len() {
            if self.bytes <= u128::from(self.bound) {
                break;
            }
            let edge = if earlier { self.pages.last() } else { self.pages.first() };
            let index = *edge.expect("at least two pages left to trim").0;
            let page = self.pages.remove(&index).expect("edge page exists");
            self.bytes = self.bytes.checked_sub(page.bytes).expect("dropped page was counted");
            if earlier {
                self.holds_end = false;
            }
        }
    }
}

// A nonempty page advances an opaque cursor, including across begin and end.
pub(super) fn advances(from: &c::OutputFrom, page: &c::OutputPage) -> bool {
    match from {
        c::OutputFrom::Before(cursor) => page.before.as_ref() != Some(cursor),
        c::OutputFrom::After(cursor) => (page.after == *cursor) == page.records.is_empty(),
        c::OutputFrom::Start | c::OutputFrom::End => true,
    }
}

fn weight(record: &c::OutputRecord) -> u64 {
    match &record.part {
        c::OutputPart::Begin(_) | c::OutputPart::End(_) => 0,
        c::OutputPart::Chunk(chunk) => u64::try_from(chunk.bytes.len()).expect("chunk size fits its stream offset"),
        c::OutputPart::Gap(gap) => gap.bytes,
    }
}
