//! The ended work-roots index (temper/docs/design/client/pages/work.md, 1).
use super::roots::{Roots, query};
use crate::{
    Address,
    pages::{Request, Root, ended::EndedRead, handle, project_ways, unwatch},
};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Readable, Readout, Told, contract as c};
use skein_lib::{List, Queue, Set, Wall, bytes::copy_of};

#[derive(Debug)]
pub struct History {
    pub pieces: List<EndedPiece>,
    pub more: bool,
    pub reading: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndedPiece {
    pub task: u64,
    pub way: Option<Box<[u8]>>,
    /// One-based offer position; zero for a way no longer offered or unnamed work.
    pub place: u32,
    pub title: Box<[u8]>,
    pub ended_at: Wall,
    pub outcome: Outcome,
    pub linkable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Landed,
    Done,
    Failed,
    Closed,
}

/// The accepted prefix is kept in index order, independently of live duplicates.
#[derive(Debug)]
pub(super) struct Read {
    project: u32,
    handle: Handle,
    mark: EndedRead,
    continuing: bool,
    rows: Option<List<EndedPiece>>,
    after: Option<c::Cursor>,
}

impl Read {
    pub(super) fn open(project: u32, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let mut read =
            Self { project, handle: handle(next), mark: EndedRead::new(), continuing: false, rows: None, after: None };
        read.ask(None, out);
        read
    }

    fn ask(&mut self, ended: Option<c::Cursor>, out: &mut Queue<Request>) {
        self.mark.start();
        self.continuing = ended.is_some();
        out.push(Request::Client(Event::Read {
            handle: self.handle,
            read: Readable::Jig(c::Read::Tasks {
                query: c::TaskQuery {
                    phase: Some(c::PhaseClass::Ended),
                    order: c::QueryOrder::Ended,
                    ..query(self.project)
                },
                live: None,
                ended,
            }),
        }));
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        unwatch(self.handle, out);
    }

    pub(super) fn changed(&mut self, client: &Client, live: Handle, out: &mut Queue<Request>) {
        if self.mark.changed(client, live) {
            self.ask(None, out);
        }
    }

    pub(super) fn more(&mut self, out: &mut Queue<Request>) {
        if !self.mark.reading()
            && let Some(after) = &self.after
        {
            let cursor = if self.mark.needs_refresh() { None } else { Some(after.clone()) };
            self.ask(cursor, out);
        }
    }

    pub(super) fn told(&mut self, told: &Told, out: &mut Queue<Request>) -> bool {
        if !self.mark.reading() {
            return false;
        }
        if let Told::Page { handle, page } = told
            && *handle == self.handle
        {
            if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page {
                self.accept(page, out);
            } else {
                self.mark.answered(None);
                if self.continuing && (self.mark.needs_refresh() || unknown_cursor(page)) {
                    self.restart(out);
                }
            }
        } else if let Told::Ended { handle, .. } = told
            && *handle == self.handle
        {
            self.mark.answered(None);
        } else {
            return false;
        }
        true
    }

    fn accept(&mut self, page: &c::TaskPage, out: &mut Queue<Request>) {
        let mark = page.ended_mark;
        if self.continuing {
            self.mark.answered(None);
            if !self.mark.continues(mark) {
                self.restart(out);
                return;
            }
        } else if self.mark.answered(Some(mark)) {
            self.ask(None, out);
            return;
        } else {
            self.rows = Some(List::uncapped());
        }
        self.after = if let c::EndedGroup::Rows { rows, after, .. } = &page.ended {
            let held = self.rows.as_mut().expect("an accepted first page precedes continuations");
            for row in rows {
                if let Some(piece) = ended_piece(self.project, row) {
                    held.push(piece).expect("the scanned prefix fits");
                }
            }
            after.clone()
        } else {
            None
        };
    }

    fn restart(&mut self, out: &mut Queue<Request>) {
        self.after = None;
        self.ask(None, out);
    }
}

fn unknown_cursor(page: &Readout) -> bool {
    if let Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)) = page {
        return true;
    }
    false
}

/// Project the held history against the current complete live list and ways offer.
#[must_use]
pub fn history(root: &dyn Root, project: u32) -> Option<History> {
    let pages = root.pages();
    if pages.address() != &(Address::WorkOverview { project }) || pages.project() != Some(project) {
        return None;
    }
    pages.work_roots.as_ref()?.history(root.client(), pages.project_ways()?)
}

pub(super) fn project_history(
    read: &Read,
    client: &Client,
    roots: &Roots,
    ways: &project_ways::ProjectWays,
) -> Option<History> {
    if !roots.list.settled() || (ways.state() == &project_ways::State::Loading && ways.too_large(client).is_none()) {
        return None;
    }
    let rows = read.rows.as_ref()?;
    let live = roots.lines(client);
    let mut present = Set::with_capacity(u32::try_from(live.len()).expect("live rows fit"));
    for row in live {
        present.insert(row.chip.task).expect("one key per live row");
    }
    let offered = if ways.too_large(client).is_some() { &[] } else { ways.offered() };
    let mut pieces = List::with_capacity(rows.len());
    for row in rows {
        if present.contains(&row.task) {
            continue;
        }
        let mut piece = row.clone();
        if let Some(way) = &piece.way {
            piece.place = project_ways::place(offered, way);
        }
        pieces.push(piece).expect("at most one piece per index row");
    }
    Some(History { pieces, more: read.after.is_some(), reading: read.mark.reading() })
}

fn ended_piece(project: u32, row: &c::TaskLine) -> Option<EndedPiece> {
    let task = row.chip.task;
    if row.project != project || row.work != task || row.flags.conversation {
        return None;
    }
    let ended_at = row.ended_at?;
    let way = if let Some(recipes) = &row.recipes { Some(recipes.name.clone()) } else { None };
    Some(EndedPiece {
        task,
        way,
        place: 0,
        title: copy_of(row.chip.title.bytes()),
        ended_at,
        outcome: outcome(&row.chip),
        linkable: !row.summary_only,
    })
}

pub(in crate::pages) fn outcome(chip: &c::Chip) -> Outcome {
    // A cancellation can keep an earlier result, even one that reports landing.
    if chip.phase == c::Phase::Cancelled {
        return Outcome::Closed;
    }
    match &chip.details.details.ending {
        Some(c::ChipEnding::Done(c::ResultValue::Change { kind: 1, .. })) => Outcome::Landed,
        Some(c::ChipEnding::Done(_)) => Outcome::Done,
        Some(c::ChipEnding::Failed(_)) => Outcome::Failed,
        None if chip.phase == c::Phase::Done => Outcome::Done,
        None if chip.phase == c::Phase::Failed => Outcome::Failed,
        Some(c::ChipEnding::Cancelled { .. }) | None => Outcome::Closed,
    }
}
