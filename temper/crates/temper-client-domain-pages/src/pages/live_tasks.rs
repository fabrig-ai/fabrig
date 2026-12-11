//! A paced walk of a live task query (temper/docs/design/client/pages/tasks.md, 1.1).
use super::{Limits, Request, read, tasks::RowClock, unwatch};
use core::cmp::Reverse;
use jig_client::{Client, Handle, Latest, Link, Readout, Told, contract as c};
use skein_lib::{Duration, Env, List, Map, Queue, Set, Time, Wall};

const PACE: Duration = Duration::from_secs(2);

/// The watch's live signals, independent of its ended group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Window {
    pub(super) more: bool,
    head: [u8; 32],
    tail: Option<[u8; 32]>,
}
impl Window {
    pub(super) fn of(window: &c::Tasks) -> Self {
        Self { more: window.more, head: skein_lib::state_digest(&window.rows), tail: window.live_tail }
    }
}

/// A Work list's published live rows. Its watch and ended read belong to the page
/// (temper/docs/design/client/pages/work.md, 1, Complete live lists).
#[derive(Debug)]
pub(super) struct LiveList {
    pub(super) query: Option<c::TaskQuery>,
    window: Option<Window>,
    rows: Option<List<c::TaskLine>>,
    read: LiveRead,
    online: bool,
    status: LiveStatus,
    reproject: bool,
    published: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiveStatus {
    Open,
    Failed,
    Ended,
}

impl LiveList {
    pub(super) const fn new(query: Option<c::TaskQuery>) -> Self {
        Self {
            query,
            window: None,
            rows: None,
            read: LiveRead::new(),
            online: false,
            status: LiveStatus::Open,
            reproject: false,
            published: false,
        }
    }

    pub(super) fn changed(&mut self, client: &Client, handle: Handle, out: &mut Queue<Request>) {
        if self.query.is_none() {
            return;
        }
        let Some(document) = client.document(handle) else { return };
        if document.too_large.is_some() {
            self.end(out);
        } else if let Some(Latest::Jig(c::Delivery::Tasks(window))) = document.latest {
            if self.status == LiveStatus::Ended {
                self.reproject = true;
                self.status = LiveStatus::Open;
            }
            let seen = Window::of(window);
            if self.window == Some(seen) {
                return;
            }
            self.window = Some(seen);
            if window.more {
                self.read.schedule();
            } else {
                self.read.cancel(out);
                self.publish(window.rows.clone());
            }
        }
    }

    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        self.read.cancel(out);
    }

    pub(super) fn end(&mut self, out: &mut Queue<Request>) {
        self.status = LiveStatus::Ended;
        self.published = false;
        self.reproject = true;
        self.window = None;
        self.read.cancel(out);
    }

    pub(super) fn rows<'a>(&'a self, client: &Client, handle: Handle) -> Option<&'a List<c::TaskLine>> {
        if let Some(document) = client.document(handle)
            && document.too_large.is_some()
        {
            return None;
        }
        self.rows.as_ref()
    }

    pub(super) fn lines(&self, client: &Client, handle: Handle) -> &[c::TaskLine] {
        match self.rows(client, handle) {
            Some(rows) => rows.as_slice(),
            None => &[],
        }
    }

    pub(super) const fn ended_rows_changed(&mut self) {
        self.reproject = true;
    }

    pub(super) const fn take_reprojection(&mut self) -> bool {
        core::mem::replace(&mut self.reproject, false)
    }

    /// Only a whole live delivery can retire a kept chat, not a closed page or a failed walk.
    pub(super) const fn take_publication(&mut self) -> bool {
        core::mem::replace(&mut self.published, false)
    }

    fn publish(&mut self, rows: List<c::TaskLine>) {
        self.rows = Some(rows);
        self.status = LiveStatus::Open;
        self.reproject = true;
        self.published = true;
    }

    pub(super) const fn answered(&self) -> bool {
        self.ended() || self.rows.is_some()
    }

    /// A failed first traversal answers an empty section, but never replaces published rows.
    pub(super) const fn settled(&self) -> bool {
        self.answered()
            || match self.status {
                LiveStatus::Failed => true,
                LiveStatus::Open | LiveStatus::Ended => false,
            }
    }

    /// A failed walk with no retry scheduled or out.
    pub(super) fn walk_failed(&self) -> bool {
        self.status == LiveStatus::Failed && !self.read.pending()
    }

    pub(super) const fn held(&self) -> Option<&List<c::TaskLine>> {
        self.rows.as_ref()
    }

    pub(super) const fn ended(&self) -> bool {
        match self.status {
            LiveStatus::Ended => true,
            LiveStatus::Open | LiveStatus::Failed => false,
        }
    }

    /// The watch or its current complete-list read has answered, even if the read was refused.
    pub(super) const fn scan_settled(&self) -> bool {
        self.ended() || (self.window.is_some() && !self.read.pending())
    }

    pub(super) fn page(&mut self, told: &Told, env: &Env<Limits>, next: &mut u64, out: &mut Queue<Request>) -> bool {
        let (Some(query), Told::Page { handle, page }) = (&self.query, told) else { return false };
        let clock = RowClock::new(env.wall, env.now);
        match self.read.accept(*handle, page, query, clock, next, out) {
            Some(Progress::Whole(rows)) => {
                let rows = ordered(rows, query.order);
                self.publish(rows);
            }
            Some(Progress::Pending) => {}
            Some(Progress::Unavailable) => self.status = LiveStatus::Failed,
            None => return false,
        }
        true
    }

    pub(super) fn fire(&mut self, now: Time, link: Link, next: &mut u64, out: &mut Queue<Request>) {
        self.online = link == Link::Live;
        if let Some(query) = &self.query {
            self.read.fire(now, self.online, query, next, out);
        }
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.read.next_deadline(self.online)
    }
}

/// The ended page stays intact for its cursor; only duplicate display rows are filtered out.
pub(super) fn without_live(ended: &[c::TaskLine], live: &[c::TaskLine]) -> Option<List<c::TaskLine>> {
    let mut kept = None;
    for (index, line) in ended.iter().enumerate() {
        let mut duplicate = false;
        for row in live {
            if row.chip.task == line.chip.task {
                duplicate = true;
                break;
            }
        }
        if duplicate && kept.is_none() {
            let mut rows = List::allocated(u32::try_from(ended.len()).expect("ended page fits"));
            for prior in ended.get(..index).expect("index in ended page") {
                rows.push(prior.clone()).expect("filtered ended rows fit");
            }
            kept = Some(rows);
        } else if !duplicate && let Some(rows) = &mut kept {
            rows.push(line.clone()).expect("filtered ended rows fit");
        }
    }
    kept
}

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
