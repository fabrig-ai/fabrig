//! Client-owned handles over shared engine watches (client/domain/client/watches.md, 1).
use crate::{
    Document, Down, Event, Handle, Limits, Request, State, Told, Watchable, Why,
    watches::{Held, Previous, Watch},
};
use alloc::boxed::Box;
use skein_lib::{Env, List, Map, Queue, RequestTable, Rng, Time, Token};
#[derive(Debug)]
pub(crate) struct Owner {
    pub spoken: crate::Spoken,
    pub served: bool,
}
#[derive(Debug)]
pub(crate) struct HandleState {
    pub watch: Option<u64>,
    pub state: State,
    pub previous: Option<Previous>,
}
impl HandleState {
    pub(crate) fn terminal(&mut self, document: Option<Previous>) {
        if document.is_some() {
            self.previous = document;
        }
        // Kept for display, never sent back on an opening after a terminal.
        if let Some(previous) = &mut self.previous {
            previous.held.digest = None;
        }
    }
}
#[derive(Debug)]
pub struct Domain {
    pub(crate) handles: Map<Handle, HandleState>,
    pub(crate) watches: Map<u64, Watch>,
    pub(crate) reads: Map<Handle, crate::reads::PendingRead>,
    pub(crate) next: u64,
    pub(crate) rng: Rng,
    pub(crate) scratch: List<Handle>,
    pub(crate) due: List<u64>,
    started: bool,
    pub(crate) link: crate::Link,
    pub(crate) unreadable: bool,
    // From transport let-go through the resumed stream's hello or failure.
    pub(crate) stream_resting: bool,
    pub(crate) streams_full: Option<crate::StreamsFull>,
    pub(crate) table: RequestTable<crate::Key, crate::Held>,
    pub(crate) requests: Map<crate::Key, crate::requests::PendingRequest>,
    pub(crate) owners: List<Owner>,
    pub(crate) not_served: List<u16>,
    pub(crate) blocked: List<Token>,
    pub(crate) carried: Map<crate::Key, crate::carried::Carrying>,
    // Attempts of requests carrying a value, apart from the table's, which count from 1.
    pub(crate) next_carried: u64,
}
impl Domain {
    #[must_use]
    pub fn new(limits: &Limits, seed: u64) -> Self {
        assert!(crate::valid(limits), "valid client limits");
        let bound = u32::try_from(limits.owners.len()).expect("bounded owners");
        let mut owners = List::with_capacity(bound);
        for spoken in limits.owners {
            owners.push(Owner { spoken: *spoken, served: true }).expect("declared owner");
        }
        Self {
            owners,
            not_served: List::with_capacity(bound),
            blocked: List::with_capacity(limits.requests.requests),
            handles: Map::with_capacity(limits.handles),
            watches: Map::with_capacity(limits.watches),
            reads: Map::with_capacity(limits.reads),
            next: 1,
            rng: Rng::new(seed),
            scratch: List::with_capacity(limits.handles),
            due: List::with_capacity(limits.watches),
            started: false,
            link: crate::Link::SignedOut,
            unreadable: false,
            stream_resting: false,
            streams_full: None,
            table: RequestTable::new(&limits.requests, seed),
            requests: Map::with_capacity(limits.requests.requests),
            carried: Map::with_capacity(limits.requests.requests),
            next_carried: 1 << 63,
        }
    }
    #[must_use]
    pub fn document(&self, handle: Handle) -> Option<Document<'_>> {
        let held = self.handles.get(&handle)?;
        let previous = match &held.previous {
            Some(previous) => Some(&previous.held.value),
            None => None,
        };
        let watch = match held.watch {
            Some(id) => self.watches.get(&id),
            None => None,
        };
        let (latest, too_large) = match watch {
            Some(watch) => {
                let too_large = match watch.refusal {
                    Some(refusal) => Some(refusal.reason),
                    None => None,
                };
                (watch.latest().or(previous), too_large)
            }
            None => (previous, None),
        };
        Some(Document { state: held.state, latest, too_large })
    }
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_watch_digest(&self, handle: Handle) -> Option<[u8; 32]> {
        let id = self.handles.get(&handle)?.watch?;
        self.watches.get(&id)?.latest.as_ref()?.digest
    }
    pub(crate) fn token(&mut self) -> Token {
        let name = self.next;
        self.next = self.next.checked_add(1).expect("client names never wrap");
        Token::new(name)
    }
    pub(crate) fn declared(&self, record: &crate::Family) -> bool {
        for owner in &self.owners {
            if owner.spoken.family == record.family && owner.spoken.version == record.version {
                return true;
            }
        }
        false
    }
    pub(crate) fn family(&self, record: &crate::Family) -> &Owner {
        let mut declared = None;
        for owner in &self.owners {
            if owner.spoken.family == record.family {
                assert!(owner.spoken.version == record.version, "family version must be declared");
                declared = Some(owner);
            }
        }
        assert!(declared.is_some(), "family owner must be declared");
        declared.expect("declared owner")
    }
    #[must_use]
    pub fn not_served(&self) -> &[u16] {
        self.not_served.as_slice()
    }
    fn family_served(&mut self, family: u16, served: bool, out: &mut Queue<Request>) {
        let mut index = None;
        for i in 0..self.owners.len() {
            if self.owners.get(i).expect("owner index").spoken.family == family {
                index = Some(i);
            }
        }
        let Some(index) = index else { return };
        let owner = self.owners.get_mut(index).expect("declared owner");
        owner.served = served;
        self.not_served.clear();
        for owner in &self.owners {
            if !owner.served {
                self.not_served.push(owner.spoken.family).expect("declared owners");
            }
        }
        if !served {
            self.refuse_reads(Some(family), out);
            for _ in 0..self.watches.len() {
                let mut found = None;
                for (id, w) in &self.watches {
                    let same = match &w.subject {
                        Watchable::Family { record: f, .. } => f.family == family,
                        Watchable::Jig(_) => false,
                    };
                    if !w.closing && same {
                        found = Some(*id);
                    }
                }
                let Some(id) = found else { break };
                self.refuse_watch(id, Why::NotServed, out);
            }
        }
    }
    fn previous(&self, handle: Handle) -> Option<Previous> {
        let held = self.handles.get(&handle)?;
        if let Some(id) = held.watch
            && let Some(watch) = self.watches.get(&id)
            && let Some(previous) = watch.previous()
        {
            return Some(previous);
        }
        held.previous.clone()
    }
    /// A new subject would hit the watch limit while a closing still occupies a slot.
    #[must_use]
    pub fn watch_waits_for_close(&self, subject: &Watchable, limits: &Limits) -> bool {
        if self.watches.len() < limits.watches.saturating_sub(1) {
            return false;
        }
        let (shared, reserved, closing) = self.watch_use(subject);
        shared.is_none()
            && closing
            && self.watches.len() >= limits.watches.checked_sub(reserved).expect("room for own watch")
    }

    fn watch_use(&self, subject: &Watchable) -> (Option<u64>, u32, bool) {
        let mut shared = None;
        let mut closing = false;
        let mut reserved = u32::from(*subject != Watchable::Jig(crate::contract::Subject::Me));
        for (id, watch) in &self.watches {
            if watch.closing {
                closing = true;
            } else if watch.subject == *subject {
                shared = Some(*id);
            }
            if watch.own {
                reserved = 0;
            }
        }
        (shared, reserved, closing)
    }

    pub(crate) fn watch(&mut self, env: &Env<Limits>, handle: Handle, subject: Watchable, out: &mut Queue<Request>) {
        if let Watchable::Family { record, .. } = &subject {
            self.family(record);
        }
        let mut previous = self.previous(handle);
        if !self.handles.contains_key(&handle) && self.handles.len() == env.limits.handles {
            tell(out, Told::Ended { handle, why: Why::Limit });
            return;
        }
        let (shared, reserved, _) = self.watch_use(&subject);
        if let Some(held) = self.handles.get(&handle)
            && held.watch == shared
            && shared.is_some()
        {
            return;
        }
        self.unwatch(handle, out);
        if let Watchable::Family { record, .. } = &subject
            && !self.family(record).served
        {
            let mut held = HandleState { watch: None, state: State::Ended, previous };
            held.terminal(None);
            self.handles.insert(handle, held).expect("handle admitted");
            tell(out, Told::Ended { handle, why: Why::NotServed });
            return;
        }
        let id = match shared {
            Some(id) => id,
            None => {
                if self.watches.len() >= env.limits.watches.checked_sub(reserved).expect("room for own watch") {
                    tell(out, Told::Ended { handle, why: Why::Limit });
                    return;
                }
                let own = subject == Watchable::Jig(crate::contract::Subject::Me);
                let initial = if let Some(document) = &previous
                    && document.subject == subject
                    && document.held.digest.is_some()
                {
                    Some(previous.take().expect("matching held document").held)
                } else {
                    None
                };
                self.open(subject, own, initial, out)
            }
        };
        let w = self.watches.get(&id).expect("watch exists");
        let state = if w.state == State::Live {
            State::Live
        } else if previous.is_some() || w.state == State::Behind {
            State::Behind
        } else {
            State::Opening
        };
        self.handles.insert(handle, HandleState { watch: Some(id), state, previous }).expect("handle admitted");
        if state == State::Behind || state == State::Live || w.refusal.is_some() {
            tell(out, Told::Changed { handle });
        }
    }
    pub(crate) fn open(
        &mut self,
        subject: Watchable,
        own: bool,
        latest: Option<Box<Held>>,
        out: &mut Queue<Request>,
    ) -> u64 {
        let name = self.token();
        let id = name.raw();
        let name = if self.link == crate::Link::SignedOut {
            None
        } else if own {
            Some(Token::new(0))
        } else if self.stream_resting {
            None
        } else {
            let holds = match &latest {
                Some(held) => held.digest,
                None => None,
            };
            down(out, Down::Open { watch: name, subject: subject.clone(), holds });
            Some(name)
        };
        let state = if latest.is_some() { State::Behind } else { State::Opening };
        self.watches
            .insert(
                id,
                Watch {
                    subject,
                    name,
                    latest,
                    refusal: None,
                    state,
                    closing: false,
                    answered: false,
                    busy: false,
                    own,
                    quiet_resume: false,
                    until: None,
                    span: None,
                },
            )
            .expect("watch admitted");
        id
    }
    pub(crate) fn unwatch(&mut self, handle: Handle, out: &mut Queue<Request>) {
        self.reads.remove(&handle);
        let Some(held) = self.handles.remove(&handle) else {
            return;
        };
        let Some(id) = held.watch else {
            return;
        };
        for (_, other) in &self.handles {
            if other.watch == Some(id) {
                return;
            }
        }
        let w = self.watches.get_mut(&id).expect("held watch exists");
        if w.own {
            return;
        }
        w.closing = true;
        w.until = None;
        match w.name {
            Some(watch) => {
                if w.answered {
                    down(out, Down::Close { watch });
                }
            }
            None => {
                self.watches.remove(&id);
            }
        }
    }
}
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::Start { kept } => {
            assert!(!domain.started, "start once");
            domain.started = true;
            domain.restore_record(env, kept, out);
        }
        Event::Send { key, name, request } => domain.send(env, key, name, request, out),
        Event::Carry { key, name, request, value } => domain.carry(env, key, name, request, value, out),
        Event::Watch { handle, subject } => domain.watch(env, handle, subject, out),
        Event::Unwatch { handle } => domain.unwatch(handle, out),
        Event::Read { handle, read } => domain.read(env, handle, read, out),
        Event::Up { up } => match up {
            crate::Up::StreamsFull { full } => {
                domain.streams_full = Some(full);
                tell(out, Told::Link { link: domain.link() });
            }
            crate::Up::SignedIn => domain.signed_in(out),
            crate::Up::SignedOut => domain.signed_out(out),
            crate::Up::NotKept { key } => domain.not_kept(key, out),
            crate::Up::FamilyServed { family, served } => domain.family_served(family, served, out),
            crate::Up::Unreadable => {
                domain.unreadable = true;
                domain.set_link(crate::Link::OutOfDate, out);
                domain.refuse_reads(None, out);
            }
            crate::Up::Served { served } => {
                if !served {
                    domain.set_link(crate::Link::OutOfDate, out);
                    domain.refuse_reads(None, out);
                    domain.up(
                        env,
                        crate::Up::WatchEnded { watch: Token::new(0), end: crate::contract::WatchEnd::NotServed },
                        out,
                    );
                }
            }
            crate::Up::ReadDone { read, result } => domain.read_done(read, result, out),
            crate::Up::Answer { attempt, envelope, answer, why } => {
                domain.answer(env, attempt, envelope, answer, why, out);
            }
            crate::Up::Watched { .. } | crate::Up::FamilyDelivered { .. } | crate::Up::WatchEnded { .. } => {
                domain.up(env, up, out);
            }
        },
    }
    domain.flush(env, out);
}
pub fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    domain.due.clear();
    for (id, w) in &domain.watches {
        if let Some(t) = w.until
            && t <= env.now
        {
            domain.due.push(*id).expect("one deadline per watch");
        }
    }
    for index in 0..domain.due.len() {
        let id = *domain.due.get(index).expect("due index");
        let name = domain.token();
        let w = domain.watches.get_mut(&id).expect("due watch");
        w.name = Some(name);
        w.until = None;
        down(out, w.opening(name));
    }
    domain.due.clear();
    domain.flush(env, out);
}
#[must_use]
pub fn next_deadline(domain: &Domain) -> Option<Time> {
    let mut next = domain.table.next_deadline();
    for (_, w) in &domain.watches {
        if let Some(t) = w.until {
            next = Some(match next {
                Some(n) => core::cmp::min(n, t),
                None => t,
            });
        }
    }
    next
}
pub fn reclaim(domain: &mut Domain) {
    domain.table.reclaim();
}
pub(crate) fn down(out: &mut Queue<Request>, down: Down) {
    out.push(Request::Down { down });
}
pub(crate) fn tell(out: &mut Queue<Request>, told: Told) {
    out.push(Request::Told { told });
}
