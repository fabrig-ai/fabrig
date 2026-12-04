//! A paced walk of a live task query (temper/docs/design/client/pages/tasks.md, 1.1).
use super::{Request, read, tasks::RowClock, unwatch};
use core::cmp::Reverse;
use jig_client::{Handle, Readout, contract as c};
use skein_lib::{Duration, List, Map, Queue, Set, Time, Wall};

const PACE: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub(super) struct Received {
    pub(super) row: c::TaskLine,
    pub(super) clock: RowClock,
}

pub(super) enum Progress {
    Pending,
    Whole(Map<u64, Received>),
    Unavailable,
}

/// One walk at a time for a caller's unchanged, phase-free project query.
#[derive(Debug)]
pub(super) struct LiveRead {
    traversal: Option<Traversal>,
    scheduled: bool,
    next_start: Time,
}

#[derive(Debug)]
struct Traversal {
    handle: Handle,
    phase: c::PhaseClass,
    cursor: Option<c::Cursor>,
    rows: Map<u64, Received>,
}

impl LiveRead {
    pub(super) const fn new() -> Self {
        Self { traversal: None, scheduled: false, next_start: Time::ZERO }
    }

    pub(super) const fn schedule(&mut self) {
        self.scheduled = true;
    }

    pub(super) const fn pending(&self) -> bool {
        self.traversal.is_some() || self.scheduled
    }

    pub(super) const fn next_deadline(&self, online: bool) -> Option<Time> {
        if online && self.traversal.is_none() && self.scheduled { Some(self.next_start) } else { None }
    }

    /// Discard this walk and any restart without forgetting the start pace.
    pub(super) fn cancel(&mut self, out: &mut Queue<Request>) {
        if let Some(traversal) = self.traversal.take() {
            unwatch(traversal.handle, out);
        }
        self.scheduled = false;
    }

    pub(super) fn fire(
        &mut self,
        now: Time,
        online: bool,
        query: &c::TaskQuery,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        if let Some(at) = self.next_deadline(online)
            && at <= now
        {
            self.scheduled = false;
            self.next_start = now.saturating_add(PACE);
            let phase = c::PhaseClass::Working;
            self.traversal = Some(Traversal {
                handle: read_tasks(query, phase, None, next, out),
                phase,
                cursor: None,
                rows: Map::uncapped(),
            });
        }
    }

    pub(super) fn accept(
        &mut self,
        handle: Handle,
        page: &Readout,
        query: &c::TaskQuery,
        clock: RowClock,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> Option<Progress> {
        if self.traversal.as_ref()?.handle != handle {
            return None;
        }
        let mut read = self.traversal.take().expect("only the traversal's handle reaches its page");
        let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page else {
            if let Readout::Jig(c::ReadResult::None(why)) = page
                && retry(*why, read.cursor.is_some())
            {
                self.schedule();
            }
            return Some(Progress::Unavailable);
        };
        collect(&mut read.rows, query.project, &page.live, clock);
        if let Some(after) = &page.live_after {
            if read.cursor.as_ref() == Some(after) {
                // A non-advancing continuation cannot complete the list.
                self.schedule();
                return Some(Progress::Unavailable);
            }
            read.cursor = Some(after.clone());
        } else if let Some(phase) = next_phase(read.phase) {
            read.phase = phase;
            read.cursor = None;
        } else {
            return Some(Progress::Whole(read.rows));
        }
        read.handle = read_tasks(query, read.phase, read.cursor.clone(), next, out);
        self.traversal = Some(read);
        Some(Progress::Pending)
    }
}

fn retry(why: c::ReadNone, continuing: bool) -> bool {
    match why {
        c::ReadNone::Unknown | c::ReadNone::Malformed => continuing,
        c::ReadNone::Busy | c::ReadNone::Unreachable => true,
        c::ReadNone::TooLarge { .. }
        | c::ReadNone::TooLinked { .. }
        | c::ReadNone::Gone
        | c::ReadNone::Refused
        | c::ReadNone::SignedOut => false,
    }
}

pub(super) fn collect(rows: &mut Map<u64, Received>, project: Option<u32>, lines: &List<c::TaskLine>, clock: RowClock) {
    for row in lines {
        if let Some(project) = project
            && row.project != project
        {
            continue;
        }
        drop(rows.insert(row.chip.task, Received { row: row.clone(), clock }).expect("live task rows fit"));
    }
}

// Jig has no union of live phase keys. Explicit phases on reads skip the ended
// index; the phase-free watch can still supply all phases in one delivery.
const fn next_phase(phase: c::PhaseClass) -> Option<c::PhaseClass> {
    match phase {
        c::PhaseClass::Working => Some(c::PhaseClass::Waiting),
        c::PhaseClass::Waiting => Some(c::PhaseClass::Held),
        c::PhaseClass::Held => Some(c::PhaseClass::Closing),
        c::PhaseClass::Closing | c::PhaseClass::Ended => None,
    }
}

fn read_tasks(
    query: &c::TaskQuery,
    phase: c::PhaseClass,
    live: Option<c::Cursor>,
    next: &mut u64,
    out: &mut Queue<Request>,
) -> Handle {
    let query = c::TaskQuery { phase: Some(phase), ..query.clone() };
    read(c::Read::Tasks { query, live, ended: None }, next, out)
}

/// Project a completed walk in Jig's live query order, without its receipt clocks.
#[expect(dead_code, reason = "Work's task lists use this projection when they adopt LiveRead")]
pub(super) fn ordered(mut rows: Map<u64, Received>, order: c::QueryOrder) -> List<c::TaskLine> {
    let mut list = List::allocated(rows.len());
    let mut ranked = Set::with_capacity(rows.len());
    for (&number, received) in &rows {
        let row = &received.row;
        let key = match order {
            c::QueryOrder::Number | c::QueryOrder::Ended => (false, Reverse(Wall::EPOCH), 0, number),
            c::QueryOrder::Changed => (false, Reverse(row.changed), 0, number),
            c::QueryOrder::Activity => (false, Reverse(row.last_activity), 0, number),
            c::QueryOrder::Priority => (row.tracked.is_none(), Reverse(Wall::EPOCH), row.tracked.unwrap_or(0), number),
        };
        let _: bool = ranked.insert(key).expect("one rank per live task");
    }
    for (_, _, _, number) in &ranked {
        list.push(rows.remove(number).expect("ranked row is present").row).expect("live task rows fit");
    }
    list
}
