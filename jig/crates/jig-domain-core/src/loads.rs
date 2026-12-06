//! The core's store flights (`jig/docs/design/domain/engine/vocabulary.md`, 2.4).

use crate::engine::{Peer, Request};
use crate::{Core, Limits, Output, engine::store, reads, routing::Work};
use alloc::boxed::Box;
use jig_domain_notes as notes;
use skein_lib::{Env, Map, Queue, Token};

pub(crate) mod point;
use point::Point;

/// The engine's store read lane, including two slots for erasure's walks.
/// See `jig/docs/design/domain/engine/decisions.md`, 1.3.
#[must_use]
pub const fn read_slots(load_slots: u32) -> u32 {
    load_slots.saturating_add(2)
}

#[derive(Hash, Debug)]
enum WorkFlight {
    Point(Point),
    Window(u64),
    Notes(Token),
    CharterTask(Token),
}

/// Each continuation joins behind the loads already waiting.
#[derive(Hash, Debug)]
enum Waiting {
    Result { request: Token, task: u64 },
    Notes { owner: Token, range: Box<notes::Range> },
    CharterTask { owner: Token, task: u64 },
}

#[derive(Hash, Debug)]
pub(crate) struct Loads {
    read_flights: Map<Token, reads::Pending>,
    waiting_reads: Queue<Box<reads::WaitingRead>>,
    work_flights: Map<Token, WorkFlight>,
    // One sequence for both lanes, so an old token cannot reach another flight.
    next_token: u64,
    retired_reads: u32,
    retired_work: bool,
    waiting: Queue<Waiting>,
    // Project deletion retries the page the child asked for after a local refusal.
    note_retry: Option<(Token, notes::Range)>,
}

impl Loads {
    pub(crate) fn new(read_slots: u32, load_slots: u32, result_flights: u32) -> Self {
        // The two lanes price the table: read room (including retired reads)
        // plus load_slots. Work terminals free storage before any continuation.
        Self {
            read_flights: Map::with_capacity(read_slots),
            waiting_reads: Queue::with_capacity(load_slots),
            work_flights: Map::with_capacity(load_slots),
            next_token: 0,
            retired_reads: 0,
            retired_work: false,
            // One wait per result flight and one for the notes child's single operation.
            waiting: Queue::with_capacity(result_flights.saturating_add(1)),
            note_retry: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn capacity(&self) -> u64 {
        u64::from(self.read_flights.capacity())
            .checked_add(u64::from(self.work_flights.capacity()))
            .expect("both lane capacities are u32")
    }

    pub(crate) fn reads(&self) -> u32 {
        self.read_flights.len().checked_add(self.retired_reads).expect("read room includes retired reads")
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.reads() == 0
            && self.waiting_reads.is_empty()
            && self.work_flights.is_empty()
            && !self.retired_work
            && self.waiting.is_empty()
            && self.note_retry.is_none()
    }

    fn read_room(&self) -> bool {
        self.reads() < self.waiting_reads.capacity()
    }

    /// A new flight cannot use room owed to a waiting read.
    pub(crate) fn accepts_new_read(&self) -> bool {
        !self.has_waiting_reads() && self.read_room()
    }

    pub(crate) fn waiting_read_ready(&self) -> bool {
        self.has_waiting_reads() && self.read_room()
    }

    pub(crate) fn has_waiting_reads(&self) -> bool {
        !self.waiting_reads.is_empty()
    }

    pub(crate) fn waiting_read_count(&self) -> u32 {
        self.waiting_reads.len()
    }

    pub(crate) fn wait_read(&mut self, waiting: reads::WaitingRead) -> Option<reads::WaitingRead> {
        if self.waiting_reads.room() == 0 {
            return Some(waiting);
        }
        self.waiting_reads.push(Box::new(waiting));
        None
    }

    pub(crate) fn take_waiting_read(&mut self) -> Option<Box<reads::WaitingRead>> {
        self.waiting_reads.pop()
    }

    fn read_slots_full(&self) -> bool {
        self.reads() == self.read_flights.capacity()
    }

    pub(crate) fn name(&mut self) -> Token {
        let load = Token::new(self.next_token);
        self.next_token = self.next_token.checked_add(1).expect("store load tokens are never reused");
        load
    }

    #[expect(clippy::result_large_err, reason = "refused reads return the original pending value without boxing it")]
    pub(crate) fn insert_read(&mut self, pending: reads::Pending) -> Result<Token, reads::Pending> {
        if self.read_slots_full() {
            return Err(pending);
        }
        let load = self.name();
        let previous = self.read_flights.insert(load, pending).expect("read load room reserved");
        assert!(previous.is_none(), "fresh read load token");
        Ok(load)
    }

    pub(crate) fn read(&self, load: Token) -> Option<&reads::Pending> {
        self.read_flights.get(&load)
    }

    pub(crate) fn read_mut(&mut self, load: Token) -> Option<&mut reads::Pending> {
        self.read_flights.get_mut(&load)
    }

    /// A continued relation load borrows the read's slot, but needs a fresh reply name.
    pub(crate) fn continue_read(&mut self, load: Token) -> Token {
        let pending = self.read_flights.remove(&load).expect("continuing read");
        self.insert_read(pending).expect("continuation owns its slot")
    }

    /// The next range uses the same slot and a fresh reply name.
    pub(crate) fn replace_read(&mut self, load: Token, pending: reads::Pending) -> Token {
        drop(self.read_flights.remove(&load).expect("continuing read owns its slot"));
        self.insert_read(pending).expect("continuation owns its slot")
    }

    pub(crate) fn retire(&mut self, load: Token) {
        drop(self.read_flights.remove(&load).expect("one terminal per read load"));
        self.retired_reads = self.retired_reads.checked_add(1).expect("bounded read flights");
    }

    pub(crate) fn reclaim(&mut self) {
        self.retired_reads = 0;
        self.retired_work = false;
    }

    /// Reads and retired loads do not occupy a slot in the engine's own load lane.
    pub(crate) fn room(&self, limits: &Limits) -> bool {
        self.waiting.is_empty() && self.has_slot(limits)
    }

    pub(crate) fn window(&mut self, task: u64, from: (u64, u32)) -> Output {
        let load = self.insert_work(WorkFlight::Window(task));
        Output::Port(Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Window { task, from } })))
    }

    pub(crate) fn notes(&mut self, owner: Token, range: notes::Range) -> Output {
        let load = self.insert_work(WorkFlight::Notes(owner));
        Output::Port(Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Notes(range) })))
    }

    pub(crate) fn wait_notes(&mut self, owner: Token, range: notes::Range) {
        self.waiting.push(Waiting::Notes { owner, range: Box::new(range) });
    }

    pub(crate) fn charter_task(&mut self, limits: &Limits, owner: Token, task: u64, out: &mut Queue<Output>) {
        if self.room(limits) {
            out.push(self.send_charter_task(owner, task));
        } else {
            self.waiting.push(Waiting::CharterTask { owner, task });
        }
    }

    fn send_charter_task(&mut self, owner: Token, task: u64) -> Output {
        let load = self.insert_work(WorkFlight::CharterTask(owner));
        let range = store::Range::Record(crate::Key::Tasks(jig_domain_tasks::Key::Ended(task)));
        Output::Port(Request::Held(Peer::Store(store::Out::Load { load, range })))
    }

    pub(crate) fn retry_notes(&mut self, owner: Token, range: notes::Range) {
        assert!(self.note_retry.replace((owner, range)).is_none(), "one notes operation");
    }

    pub(crate) fn cancel_window(&mut self, task: u64) {
        let mut name = None;
        for (load, flight) in &self.work_flights {
            if let WorkFlight::Window(owner) = flight
                && *owner == task
            {
                name = Some(*load);
                break;
            }
        }
        if let Some(load) = name {
            let _window = self.finish_work(load);
        }
    }

    fn insert_work(&mut self, flight: WorkFlight) -> Token {
        let load = self.name();
        let previous = self.work_flights.insert(load, flight).expect("work load room reserved");
        assert!(previous.is_none(), "fresh work load token");
        load
    }

    fn finish_work(&mut self, load: Token) -> WorkFlight {
        let flight = self.work_flights.remove(&load).expect("one terminal per work load");
        // Quiescence still waits for the iteration's reclaim point.
        self.retired_work = true;
        flight
    }

    fn has_slot(&self, limits: &Limits) -> bool {
        self.work_flights.len() < limits.load_slots.min(self.work_flights.capacity())
    }
}

pub(crate) fn read(load: Token, range: reads::Range) -> Output {
    held(load, store::Range::Read(Box::new(range)))
}

pub(crate) fn held(load: Token, range: store::Range) -> Output {
    Output::Port(Request::Held(Peer::Store(store::Out::Load { load, range })))
}

pub(crate) fn awaited(core: &Core, load: Token) -> bool {
    if let Some(pending) = core.loads.read(load) {
        pending.awaiting_store()
    } else {
        core.loads.work_flights.contains_key(&load)
    }
}

pub(crate) fn loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    load: Token,
    result: store::Answer,
) -> Queue<Output> {
    if let Some(pending) = core.loads.read(load) {
        if pending.reading_output() || pending.reading_origin() || pending.reading_timeline_title() {
            return reads::loaded(core, env, work, load, result);
        }
        let result = match result {
            store::Answer::Rows(store::Rows::Read { .. } | store::Rows::ReadStart | store::Rows::Timeline(_))
            | store::Answer::Failed(
                store::Failure::Busy
                | store::Failure::Gone
                | store::Failure::TooLinked { .. }
                | store::Failure::TurnProblem { .. }
                | store::Failure::Failed,
            ) => result,
            store::Answer::Rows(
                store::Rows::Records { .. } | store::Rows::Turns { .. } | store::Rows::Start { .. },
            )
            | store::Answer::Cut { .. }
            | store::Answer::Output(_)
            | store::Answer::Failed(store::Failure::Unread) => store::Answer::Failed(store::Failure::Failed),
        };
        return reads::loaded(core, env, work, load, result);
    }
    match core.loads.work_flights.get(&load) {
        Some(WorkFlight::Point(_)) => {
            let WorkFlight::Point(point) = core.loads.finish_work(load) else { unreachable!("point load flight") };
            point::loaded(core, env, work, point, result)
        }
        Some(WorkFlight::Window(task)) => {
            let task = *task;
            let more = match &result {
                store::Answer::Rows(store::Rows::Turns { more, .. }) | store::Answer::Cut { more, .. } => *more,
                store::Answer::Rows(
                    store::Rows::Timeline(_)
                    | store::Rows::Read { .. }
                    | store::Rows::ReadStart
                    | store::Rows::Records { .. }
                    | store::Rows::Start { .. },
                )
                | store::Answer::Output(_)
                | store::Answer::Failed(_) => false,
            };
            if !more || core.stopping() || core.settling() {
                let _window = core.loads.finish_work(load);
            }
            if core.stopping() || core.settling() {
                return Queue::uncapped();
            }
            crate::routing::run::preparation::transcript_loaded(core, env, work, task, result)
        }
        Some(WorkFlight::Notes(owner)) => {
            let owner = *owner;
            let _notes = core.loads.finish_work(load);
            crate::routing::effect::note::loaded(core, env, work, owner, result)
        }
        Some(WorkFlight::CharterTask(owner)) => {
            let owner = *owner;
            let _task = core.loads.finish_work(load);
            crate::routing::effect::note::charter::task_loaded(core, env, work, owner, result)
        }
        None => Queue::uncapped(),
    }
}

/// A result read already owns one of the bounded result flights.
pub(crate) fn wait_point(core: &mut Core, request: Token, task: u64) {
    core.loads.waiting.push(Waiting::Result { request, task });
}

/// Drop a cancelled result's queued get. An issued get owns its slot until
/// the store terminal; its result route is already gone.
pub(crate) fn cancel_waiting_result(core: &mut Core, request: Token) {
    for _ in 0..core.loads.waiting.len() {
        match core.loads.waiting.pop().expect("waiting load count") {
            Waiting::Result { request: queued, .. } if queued == request => {}
            waiting @ (Waiting::Result { .. } | Waiting::Notes { .. } | Waiting::CharterTask { .. }) => {
                core.loads.waiting.push(waiting);
            }
        }
    }
}

/// Drop unsent loads on stop, returning any page whose reader needs a terminal.
pub(crate) fn discard_waiting(core: &mut Core) -> Option<Token> {
    let mut notes = None;
    for _ in 0..core.loads.waiting.len() {
        match core.loads.waiting.pop().expect("waiting load count") {
            Waiting::Result { request, .. } => crate::routing::run::results::discard(core, request),
            Waiting::Notes { owner, .. } | Waiting::CharterTask { owner, .. } => notes = Some(owner),
        }
    }
    core.loads.note_retry = None;
    notes
}

pub(crate) fn resume_waiting(core: &mut Core, limits: &Limits, out: &mut Queue<Output>) {
    if core.stopping() {
        assert!(discard_waiting(core).is_none(), "stopping notes do not queue pages");
        return;
    }
    for _ in 0..core.loads.waiting.len() {
        if !core.loads.has_slot(limits) {
            break;
        }
        match core.loads.waiting.pop().expect("waiting load count") {
            Waiting::Result { request, task } => send_point(core, out, Point::Result { request, task }),
            Waiting::Notes { owner, range } => out.push(core.loads.notes(owner, *range)),
            Waiting::CharterTask { owner, task } => out.push(core.loads.send_charter_task(owner, task)),
        }
    }
    if core.loads.room(limits)
        && let Some((owner, range)) = core.loads.note_retry.take()
    {
        out.push(core.loads.notes(owner, range));
    }
}

/// Immediate loads cannot overtake a queued result or notes page.
pub(crate) fn try_point(core: &mut Core, limits: &Limits, out: &mut Queue<Output>, point: Point) -> bool {
    if !core.loads.room(limits) {
        return false;
    }
    send_point(core, out, point);
    true
}

fn send_point(core: &mut Core, out: &mut Queue<Output>, point: Point) {
    let range = point.range();
    let load = core.loads.insert_work(WorkFlight::Point(point));
    out.push(Output::Port(Request::Held(Peer::Store(store::Out::Load { load, range }))));
}
