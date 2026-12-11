//! One engine watch per subject, held through its closing terminal.
//! A stream its transport let go keeps its handles (jig/docs/design/client/domain/client/watches.md, 2).
use crate::{
    Domain, Latest, Limits, Request, State, Told, Up, Watchable, Why,
    contract::{Delivery, Inbox, PartFailure, RowPart, Tasks, TooLarge, WatchEnd, WatchEvent},
    domain::tell,
};
use alloc::boxed::Box;
use skein_lib::{Duration, Env, Map, Queue, Time, Token, length::len_u64};

#[derive(Clone, Debug)]
pub(crate) struct Held {
    pub value: Latest,
    pub digest: Option<[u8; 32]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RefusedDelivery {
    pub reason: TooLarge,
    pub digest: Option<[u8; 32]>,
}

#[derive(Clone, Debug)]
pub(crate) struct Previous {
    pub subject: Watchable,
    pub held: Box<Held>,
}

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "busy and a quiet resume are independent of the watch lifecycle")]
pub(crate) struct Watch {
    pub subject: Watchable,
    pub name: Option<Token>,
    // Allocate the document and its digest only once the watch holds them.
    pub latest: Option<Box<Held>>,
    pub refusal: Option<RefusedDelivery>,
    pub state: State,
    pub closing: bool,
    pub answered: bool,
    pub busy: bool,
    pub own: bool,
    pub quiet_resume: bool,
    pub until: Option<Time>,
    pub span: Option<Duration>,
}
impl Watch {
    pub(crate) fn latest(&self) -> Option<&Latest> {
        Some(&self.latest.as_ref()?.value)
    }

    pub(crate) fn previous(&self) -> Option<Previous> {
        let held = self.latest.clone()?;
        Some(Previous { held, subject: self.subject.clone() })
    }
}

impl Domain {
    fn select_other_watches(&mut self) {
        self.due.clear();
        for (id, w) in &self.watches {
            if !w.own {
                self.due.push(*id).expect("bounded watches");
            }
        }
    }
    /// The link detached the stream; keep the handles and their documents.
    pub fn rest_watches(&mut self) {
        self.stream_resting = true;
        self.select_other_watches();
        for id in &self.due {
            let w = self.watches.get_mut(id).expect("held watch");
            if w.closing {
                self.watches.remove(id);
            } else {
                w.name = None;
                w.answered = false;
                w.until = None;
                w.span = None;
            }
        }
        self.due.clear();
    }
    fn finish_rest(&mut self) -> bool {
        if !self.stream_resting {
            return false;
        }
        self.stream_resting = false;
        self.select_other_watches();
        true
    }
    fn resume_watches(&mut self, out: &mut Queue<Request>) {
        if self.finish_rest() {
            for index in 0..self.due.len() {
                let id = *self.due.get(index).expect("rested watch index");
                let name = self.token();
                let w = self.watches.get_mut(&id).expect("rested watch");
                w.name = Some(name);
                w.quiet_resume = true;
                crate::domain::down(out, w.opening(name));
            }
            self.due.clear();
        }
    }
    /// Keep a dropped stream's handle behind, but queue its fresh opening
    /// with the replacement stream rather than waiting on a watch backoff.
    pub fn stream_watch_dropped(&mut self, env: &Env<Limits>, watch: Token, out: &mut Queue<Request>) {
        self.up(env, Up::WatchEnded { watch, end: WatchEnd::Dropped }, true, out);
        self.flush(env, out);
    }

    pub(crate) fn up(&mut self, env: &Env<Limits>, up: Up, reopen: bool, out: &mut Queue<Request>) {
        let name = match &up {
            Up::SignedIn
            | Up::StreamsFull { .. }
            | Up::SignedOut
            | Up::NotKept { .. }
            | Up::Unreadable
            | Up::Served { .. }
            | Up::FamilyServed { .. }
            | Up::Answer { .. }
            | Up::ReadDone { .. } => {
                unreachable!("watch events only")
            }
            Up::Watched { watch, .. } | Up::FamilyDelivered { watch, .. } | Up::WatchEnded { watch, .. } => *watch,
        };
        let mut found = None;
        for (id, w) in &self.watches {
            if w.name == Some(name) {
                found = Some(*id);
            }
        }
        let Some(id) = found else {
            return;
        };
        match up {
            Up::SignedIn
            | Up::StreamsFull { .. }
            | Up::SignedOut
            | Up::NotKept { .. }
            | Up::Unreadable
            | Up::Served { .. }
            | Up::FamilyServed { .. }
            | Up::Answer { .. }
            | Up::ReadDone { .. } => {
                unreachable!("watch events only")
            }
            Up::Watched { event, .. } => match event {
                WatchEvent::Delivered(value) => {
                    self.opened(id, name, out);
                    self.deliver(env, id, Latest::Jig(value), None, out);
                }
                WatchEvent::Document { value, digest } => {
                    self.opened(id, name, out);
                    self.deliver(env, id, Latest::Jig(value), Some(digest), out);
                }
                WatchEvent::TooLarge { refused, digest } => {
                    self.opened(id, name, out);
                    self.keep_refusal(id, RefusedDelivery { reason: refused, digest }, out);
                }
                WatchEvent::Unchanged => {
                    self.opened(id, name, out);
                    let watch = self.watches.get(&id).expect("unchanged watch");
                    if !watch.closing && watch.latest.is_some() {
                        self.live(id, false, !watch.quiet_resume, out);
                    }
                }
                WatchEvent::Opened => self.opened(id, name, out),
                WatchEvent::Alive | WatchEvent::Behind => {}
            },
            Up::FamilyDelivered { record, digest, .. } => {
                self.opened(id, name, out);
                self.deliver(env, id, Latest::Family(record), Some(digest), out);
            }
            Up::WatchEnded { end, .. } => {
                self.ended(env, id, end, reopen, out);
                if name == Token::new(0) && self.finish_rest() {
                    for index in 0..self.due.len() {
                        let id = *self.due.get(index).expect("rested watch index");
                        self.ended(env, id, end, false, out);
                    }
                    self.due.clear();
                }
            }
        }
    }
    fn opened(&mut self, id: u64, name: Token, out: &mut Queue<Request>) {
        let w = self.watches.get_mut(&id).expect("answered watch");
        w.busy = false;
        if !w.answered {
            w.answered = true;
            if w.closing {
                crate::domain::down(out, crate::Down::Close { watch: name });
            }
        }
    }
    fn select_handles(&mut self, id: u64) {
        self.scratch.clear();
        for (handle, held) in &self.handles {
            if held.watch == Some(id) {
                self.scratch.push(*handle).expect("bounded handles");
            }
        }
    }
    fn keep_refusal(&mut self, id: u64, refusal: RefusedDelivery, out: &mut Queue<Request>) {
        let watch = self.watches.get_mut(&id).expect("delivery watch");
        if watch.closing || watch.refusal == Some(refusal) {
            return;
        }
        watch.refusal = Some(refusal);
        for (handle, held) in &self.handles {
            if held.watch == Some(id) {
                tell(out, Told::Changed { handle: *handle });
            }
        }
    }
    fn deliver(
        &mut self,
        env: &Env<Limits>,
        id: u64,
        latest: Latest,
        digest: Option<[u8; 32]>,
        out: &mut Queue<Request>,
    ) {
        if let Latest::Family(record) = &latest
            && len_u64(record.bytes.len()) > env.limits.document_bytes
        {
            self.refuse_watch(id, Why::Limit, out);
            return;
        }
        let w = self.watches.get_mut(&id).expect("delivery watch");
        if w.closing {
            return;
        }
        let (latest, streamed) = match latest {
            Latest::Jig(Delivery::Run(value)) => {
                let Some(text) = crate::text::merge(w, *value, env.limits.turn_bytes) else {
                    return;
                };
                (Latest::Jig(Delivery::Run(Box::new(text))), true)
            }
            Latest::Jig(Delivery::RunState(mut state)) => {
                if let Some(value) = state.writing.take() {
                    let Some(text) = crate::text::merge(w, value, env.limits.turn_bytes) else {
                        return;
                    };
                    state.writing = Some(text);
                }
                (Latest::Jig(Delivery::RunState(state)), true)
            }
            Latest::Jig(Delivery::Tasks(mut tasks)) => {
                keep_parts(&mut tasks, w.latest.take());
                (Latest::Jig(Delivery::Tasks(tasks)), false)
            }
            Latest::Jig(Delivery::Inbox(mut inbox)) => {
                keep_need_parts(&mut inbox, w.latest.take());
                (Latest::Jig(Delivery::Inbox(inbox)), false)
            }
            latest @ (Latest::Jig(_) | Latest::Family(_)) => (latest, false),
        };
        match &mut w.latest {
            Some(held) => **held = Held { value: latest, digest },
            None => w.latest = Some(Box::new(Held { value: latest, digest })),
        }
        self.live(id, streamed, true, out);
    }
    fn live(&mut self, id: u64, streamed: bool, changed: bool, out: &mut Queue<Request>) {
        let w = self.watches.get_mut(&id).expect("live watch");
        let healed = w.refusal.take().is_some();
        w.state = State::Live;
        w.quiet_resume = false;
        w.span = None;
        let own = w.own;
        self.select_handles(id);
        for index in 0..self.scratch.len() {
            let handle = *self.scratch.get(index).expect("selected handle");
            let held = self.handles.get_mut(&handle).expect("selected handle exists");
            held.state = State::Live;
            held.previous = None;
            if changed || healed {
                tell(out, Told::Changed { handle });
            }
            if streamed {
                tell(out, Told::Text { handle });
            }
        }
        self.scratch.clear();
        if own {
            self.set_link(crate::Link::Live, out);
            self.resume_watches(out);
        }
    }
    pub(crate) fn refuse_watch(&mut self, id: u64, why: Why, out: &mut Queue<Request>) {
        if self.watches.get(&id).expect("refused watch").closing {
            return;
        }
        self.select_handles(id);
        for index in 0..self.scratch.len() {
            let handle = *self.scratch.get(index).expect("selected handle");
            let held = self.handles.get_mut(&handle).expect("selected handle exists");
            held.state = State::Ended;
            held.watch = None;
            held.terminal(self.watches.get(&id).expect("refused watch").previous());
            tell(out, Told::Ended { handle, why });
        }
        self.scratch.clear();
        let watch = self.watches.get_mut(&id).expect("refused watch");
        watch.closing = true;
        watch.until = None;
        if let Some(name) = watch.name {
            if watch.answered {
                crate::domain::down(out, crate::Down::Close { watch: name });
            }
        } else {
            self.watches.remove(&id);
        }
    }
    fn ended(&mut self, env: &Env<Limits>, id: u64, end: WatchEnd, reopen: bool, out: &mut Queue<Request>) {
        let w = self.watches.get_mut(&id).expect("terminal watch");
        if !w.own {
            w.name = None;
        }
        w.answered = false;
        w.quiet_resume = false;
        if w.closing {
            self.watches.remove(&id);
            return;
        }
        w.busy = match end {
            WatchEnd::Busy => true,
            WatchEnd::Closed
            | WatchEnd::SubjectEnded
            | WatchEnd::Unknown
            | WatchEnd::NotAllowed
            | WatchEnd::Dropped
            | WatchEnd::Stopping
            | WatchEnd::NotServed
            | WatchEnd::SignedOut => false,
        };
        let why = match end {
            WatchEnd::Closed | WatchEnd::SubjectEnded | WatchEnd::Unknown | WatchEnd::NotAllowed if w.own => None,
            WatchEnd::Dropped | WatchEnd::Stopping | WatchEnd::Busy => None,
            WatchEnd::Closed | WatchEnd::SubjectEnded => Some(Why::SubjectEnded),
            WatchEnd::Unknown => Some(Why::Unknown),
            WatchEnd::NotAllowed => Some(Why::NotAllowed),
            WatchEnd::NotServed => Some(Why::NotServed),
            WatchEnd::SignedOut => Some(Why::SignedOut),
        };
        let reopen = reopen && !w.own && why.is_none();
        match why {
            None => {
                w.state = State::Behind;
                if !w.own && !reopen {
                    let span = match w.span {
                        Some(s) => core::cmp::min(s.saturating_mul(2), env.limits.backoff.most),
                        None => env.limits.backoff.first,
                    };
                    w.span = Some(span);
                    let nanos = span.as_nanos();
                    w.until = Some(
                        env.now.saturating_add(Duration::from_nanos(self.rng.between(nanos.div_euclid(2), nanos))),
                    );
                }
            }
            Some(_) => {
                w.state = State::Ended;
            }
        }
        let keep = w.own && end == WatchEnd::NotServed;
        if w.own && why.is_none() {
            self.set_link(crate::Link::Offline, out);
        }
        self.select_handles(id);
        for index in 0..self.scratch.len() {
            let handle = *self.scratch.get(index).expect("selected handle");
            let held = self.handles.get_mut(&handle).expect("selected handle exists");
            match why {
                None => {
                    held.state = State::Behind;
                    tell(out, Told::Changed { handle });
                }
                Some(why) => {
                    held.state = State::Ended;
                    held.watch = None;
                    held.terminal(self.watches.get(&id).expect("ending watch").previous());
                    tell(out, Told::Ended { handle, why });
                }
            }
        }
        self.scratch.clear();
        if why.is_some() && !keep {
            self.watches.remove(&id);
        } else if reopen {
            self.reopen_watch(id, out);
        }
    }

    pub(crate) fn reopen_watch(&mut self, id: u64, out: &mut Queue<Request>) {
        let name = self.token();
        let watch = self.watches.get_mut(&id).expect("watch to reopen");
        watch.name = Some(name);
        watch.until = None;
        crate::domain::down(out, watch.opening(name));
    }
}

fn keep_parts(tasks: &mut Tasks, held: Option<Box<Held>>) {
    let Some(held) = held else { return };
    let Latest::Jig(Delivery::Tasks(previous)) = held.value else { return };
    let mut parts = Map::with_capacity(previous.rows.len());
    for row in previous.rows.into_boxed() {
        if !row.parts.is_empty() {
            parts.insert(row.chip.task, row.parts).expect("one entry for each held row");
        }
    }
    // Both documents have the same query, including the order of its part kinds.
    for row in tasks.rows.iter_mut() {
        let Some(held) = parts.remove(&row.chip.task) else { continue };
        keep_busy(&mut row.parts, held);
    }
}

fn keep_need_parts(inbox: &mut Inbox, held: Option<Box<Held>>) {
    let Some(held) = held else { return };
    let Latest::Jig(Delivery::Inbox(previous)) = held.value else { return };
    let mut parts = Map::with_capacity(previous.needs.len());
    for row in previous.needs.into_boxed() {
        if !row.parts.is_empty() {
            parts.insert(row.cursor, row.parts).expect("one entry per held need");
        }
    }
    for row in inbox.needs.iter_mut() {
        let Some(held) = parts.remove(&row.cursor) else { continue };
        keep_busy(&mut row.parts, held);
    }
}

fn keep_busy(parts: &mut skein_lib::List<RowPart>, held: skein_lib::List<RowPart>) {
    for (part, previous) in parts.iter_mut().zip(held.into_boxed()) {
        if busy(part) && !busy(&previous) {
            *part = previous;
        }
    }
}

fn busy(part: &RowPart) -> bool {
    match part {
        RowPart::Failed(why) => *why == PartFailure::Busy,
        RowPart::Value(_) | RowPart::NotServed(_) | RowPart::Unknown | RowPart::Nothing => false,
    }
}
