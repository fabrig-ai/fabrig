//! A scripted root's history rows: it keeps what the connector saves and answers its loads page by page.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary test fixtures collect and inspect bounded fixture rows"
)]
use super::*;
use crate::history::{HistoryRange, InLanding, Operation, Query, Reply, Step, What};
use alloc::collections::{BTreeMap, VecDeque};

const PAGE_ROWS: u32 = 32;

pub(super) struct Root {
    pub(super) d: Domain,
    pub(super) clock: Env<Limits>,
    rows: BTreeMap<Key, Stored>,
    page: u32,
    hold: bool,
    pending: VecDeque<Event>,
    held: VecDeque<Event>,
    loads: Vec<(HistoryRange, Option<Key>, u32)>,
    replies: Vec<(u64, Reply)>,
}

impl Root {
    /// An active connector holding changes 51 to 53 of project 5, keeping at most `events` events.
    pub(super) fn new(events: u64) -> Self {
        let limits = Limits { history_events: events, ..LIMITS };
        let mut d = active_domain_with_limits(&limits);
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        for task in [51, 52, 53] {
            let mut row = fixtures::opening_row();
            row.task = task;
            row.change.task = task;
            outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        }
        Self {
            d,
            clock: env().with(limits),
            rows: BTreeMap::new(),
            page: PAGE_ROWS,
            hold: false,
            pending: VecDeque::new(),
            held: VecDeque::new(),
            loads: Vec::new(),
            replies: Vec::new(),
        }
    }

    fn apply(&mut self, mut out: Queue<Request>) {
        while let Some(request) = out.pop() {
            if let Request::Save { record, .. } = request {
                self.rows.insert(stored_key(&record), record);
            } else if let Request::Erase { key } = request {
                self.rows.remove(&key);
            } else if let Request::LoadHistory { load, range, after, most } = request {
                self.load(load, range, after, most);
            } else if let Request::HistoryPage { read, answer } = request {
                self.replies.push((read, answer));
            }
        }
    }

    fn load(&mut self, load: u64, range: HistoryRange, after: Option<Key>, most: u32) {
        let most = most.min(self.page);
        let mut rows = Vec::new();
        let mut next = None;
        for (key, row) in &self.rows {
            if after.as_ref().is_some_and(|after| key <= after) || !range.contains(key) {
                continue;
            }
            if rows.len() >= usize::try_from(most).expect("page rows") {
                next = rows.last().map(stored_key);
                break;
            }
            rows.push(row.clone());
        }
        self.loads.push((range, after, most));
        let event = Event::HistoryLoaded { load, rows: rows.into_boxed_slice(), next };
        if self.hold { self.held.push_back(event) } else { self.pending.push_back(event) }
    }

    pub(super) fn event(&mut self, event: Event) {
        let mut out = Queue::uncapped();
        crate::step(&mut self.d, &self.clock, event, &mut out);
        self.apply(out);
    }

    /// Write one event through the connector; its saves reach the root and its loads wait to be answered.
    pub(super) fn write(&mut self, change: u64, wall: Wall, landing: Option<u64>) -> u64 {
        let step = Step {
            what: What::Ready,
            landing: landing.map(|task| InLanding { task, round: 1, unit: 1 }),
            head: None,
            base: None,
            operation: Operation::Own,
            attempt: 0,
            source_at: None,
            destination: None,
        };
        let mut out = Queue::uncapped();
        let number = self.d.write_event(wall, change, step, &mut out).expect("history change adopted");
        self.apply(out);
        number
    }

    /// Answer every load that is not held, and the loads those answers ask for.
    pub(super) fn settle(&mut self) {
        while let Some(event) = self.pending.pop_front() {
            self.event(event);
        }
    }

    pub(super) fn reply(&mut self, read: u64, query: Query) -> Reply {
        self.event(Event::ReadHistory { read, query });
        self.finish(read)
    }

    pub(super) fn finish(&mut self, read: u64) -> Reply {
        loop {
            if let Some(at) = self.replies.iter().position(|(found, _)| *found == read) {
                return self.replies.remove(at).1;
            }
            let event = self.pending.pop_front().expect("history must progress without time");
            self.event(event);
        }
    }

    /// The replies nobody waited for.
    pub(super) fn unclaimed(&mut self) -> Vec<(u64, Reply)> {
        core::mem::take(&mut self.replies)
    }

    /// Keep the loads from now on until they are answered one by one or released.
    pub(super) fn hold(&mut self) {
        self.hold = true;
    }

    pub(super) fn answer(&mut self) {
        let event = self.held.pop_front().expect("a held history load");
        self.event(event);
    }

    pub(super) fn refuse(&mut self) {
        let Some(Event::HistoryLoaded { load, .. }) = self.held.pop_front() else { panic!("a held history load") };
        self.event(Event::HistoryUnloaded { load });
    }

    pub(super) fn release(&mut self) {
        self.hold = false;
        self.pending.append(&mut self.held);
        self.settle();
    }

    /// Bound the rows one load may return.
    pub(super) fn page_rows(&mut self, rows: u32) {
        self.page = rows;
    }

    pub(super) fn loads(&self) -> &[(HistoryRange, Option<Key>, u32)] {
        &self.loads
    }

    /// Deliver the connector's hourly wall deadline.
    pub(super) fn hour(&mut self, wall: Wall) {
        assert!(self.d.next_wall_deadline().is_some_and(|due| due <= wall));
        let step = wall.as_nanos().saturating_sub(self.clock.wall.as_nanos());
        self.clock.now = self.clock.now.saturating_add(Duration::from_nanos(step));
        self.clock.wall = wall;
        let mut out = Queue::uncapped();
        fire(&mut self.d, &self.clock, &mut out);
        self.apply(out);
    }

    pub(super) fn erase(&mut self, key: &Key) {
        self.rows.remove(key).expect("row to erase");
    }

    pub(super) fn has(&self, key: &Key) -> bool {
        self.rows.contains_key(key)
    }

    pub(super) fn project(&self) -> &crate::history::Project {
        let Some(Stored::HistoryProject(row)) = self.rows.get(&Key::HistoryProject { project: 5 }) else {
            panic!("project history")
        };
        row
    }

    /// The event numbers a change's index rows lead to, in order.
    pub(super) fn numbers(&self, change: u64) -> Vec<u64> {
        let mut numbers = Vec::new();
        for (key, row) in &self.rows {
            if let (Key::HistoryChange { change: found, number, .. }, Stored::HistoryChange(_)) = (key, row)
                && *found == change
                && self.has(&Key::HistoryEvent { project: 5, number: *number })
            {
                numbers.push(*number);
            }
        }
        numbers
    }

    /// The event numbers a landing's index rows lead to, in order.
    pub(super) fn landing_numbers(&self, landing: u64) -> Vec<u64> {
        let mut numbers = Vec::new();
        for (key, row) in &self.rows {
            if let (Key::HistoryLanding { landing: found, number, .. }, Stored::HistoryLanding(_)) = (key, row)
                && *found == landing
                && self.has(&Key::HistoryEvent { project: 5, number: *number })
            {
                numbers.push(*number);
            }
        }
        numbers
    }
}
