//! Requests keep their own attempts; reads and watches can share an exchange (protocol/client/wire.md, 2.3).
//! A family's admission refusal uses jig's wire (client/domain/contract/requests.md, 3).
//! Transport admission counts unfinished exchanges (jig/docs/design/protocol/client/README.md, 10).
//! The link gathers transport work until settling (protocol/client/wire.md, 2.3).
//! Stream bounds and order refusals differ from unreadable records (protocol/client/versions.md, 1).
use crate::{Event, Fact, Limits, Message, Request, Streamed, Undecodable, Unusable, hello, translate};
use alloc::boxed::Box;
use jig_client_domain::contract::{Delivery, TooLarge, WatchEvent};
use jig_client_domain::{Answered, Ask, Family, Readable, Readout, Retry, Watchable};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire as wire;
use jig_client_protocol_wire::Record as _;
use skein_lib::{List, Map, Queue, Reader, RequestEnvelope, RequestKey, Secret, Time, Token, Wall, Writer};
#[derive(Debug)]
pub(crate) struct Attempt {
    pub(super) token: Token,
    pub(super) owner: w::Owner,
    pub(super) version: u32,
    pub(super) kind: ExchangeKind,
    pub(super) held: Option<Secret>,
    pub(super) parts: List<jig_client_domain::contract::PartAsk>,
}
impl Attempt {
    pub(super) fn carrying(&self) -> bool {
        match self.kind {
            ExchangeKind::Attempt { carrying, .. } => carrying,
            ExchangeKind::LinkAsk
            | ExchangeKind::Approval(_)
            | ExchangeKind::SignInApproval
            | ExchangeKind::Authorize
            | ExchangeKind::SignIn
            | ExchangeKind::SignOut { .. }
            | ExchangeKind::Read { .. }
            | ExchangeKind::WatchOpen { .. }
            | ExchangeKind::WatchClose { .. } => false,
        }
    }
}
#[derive(Debug)]
pub(super) enum ExchangeKind {
    LinkAsk,
    Authorize,
    Approval(crate::approval::ApprovalKind),
    SignInApproval,
    SignIn,
    SignOut { generation: u64 },
    // `carrying`: an exchange carrying a value either way, sent once and never held
    // behind the store (protocol/client/README.md, 3, and protocol/client/small-store.md, 1).
    Attempt { carrying: bool, key: RequestKey },
    Read { turn: Option<(u64, u64, u32)>, retry: Option<Readable>, thinking: bool },
    WatchOpen { name: u64 },
    WatchClose { name: u64 },
}
#[derive(Debug)]
enum StreamRefusal {
    Record(Undecodable),
    Order,
}
const DELIVERY: u8 = 1;
const TEXT: u8 = 2;
#[derive(Debug)]
pub(super) enum Gathered {
    Exchange { exchange: Token, credential: Option<Secret>, message: Message },
    OpenStream { credential: Option<Secret> },
    CloseStream,
}
#[derive(Debug)]
pub struct Link {
    pub(super) limits: Limits,
    pub(super) attempts: Map<Token, Attempt>,
    // Cancellation ends the logical attempt; transport credit ends with its HTTP terminal.
    pub(super) transport: Map<Token, ()>,
    pub(super) gathered: Queue<Gathered>,
    pub(super) batches: Map<Token, Map<u16, Token>>,
    pub(super) next: u64,
    pub(super) credential: Option<Secret>,
    pub(super) expires: Option<Wall>,
    pub(super) generation: u64,
    pub(super) stream: Option<crate::silence::Silence>,
    pub(super) resting: bool,
    judgements: List<hello::Judgement>,
    pub(super) retired: Map<u64, Token>,
    pub(super) predecessor: Option<[u8; 16]>,
    watches: crate::watches::Watches,
    pub(super) store: crate::store::Store,
}
impl Link {
    pub fn new(limits: &Limits) -> Result<Self, Unusable> {
        Ok(Self {
            limits: *limits,
            store: crate::store::Store::new(),
            attempts: Map::uncapped(),
            transport: Map::uncapped(),
            gathered: Queue::uncapped(),
            next: 1,
            credential: None,
            expires: None,
            generation: 0,
            stream: None,
            resting: false,
            judgements: List::with_capacity(w::CEILINGS.hello_served),
            retired: Map::uncapped(),
            predecessor: None,
            batches: Map::uncapped(),
            watches: crate::watches::Watches::new(limits),
        })
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let Some(stream) = &self.stream else { return None };
        Some(stream.silence())
    }
    /// Whether a read can own a logical attempt, independently of transport credit.
    #[must_use]
    pub fn has_exchange_room(&self) -> bool {
        let mut reads = 0_u32;
        for (_, attempt) in &self.attempts {
            match attempt.kind {
                ExchangeKind::Read { .. } => reads = reads.saturating_add(1),
                ExchangeKind::LinkAsk
                | ExchangeKind::Authorize
                | ExchangeKind::Approval(_)
                | ExchangeKind::SignInApproval
                | ExchangeKind::SignIn
                | ExchangeKind::SignOut { .. }
                | ExchangeKind::Attempt { .. }
                | ExchangeKind::WatchOpen { .. }
                | ExchangeKind::WatchClose { .. } => {}
            }
        }
        reads < self.limits.client().reads
    }
    /// Unfinished transport exchanges; a batch counts once until its terminal.
    #[must_use]
    pub fn in_flight(&self) -> u32 {
        self.transport.len()
    }
    pub(super) fn emit_exchange(&mut self, exchange: Token, credential: Option<Secret>, message: Message) {
        self.gathered.push(Gathered::Exchange { exchange, credential, message });
    }
    pub fn step(&mut self, now: Time, event: Event, out: &mut Queue<Request>) {
        match event {
            Event::SignIn { with } => self.sign_in(with, out),
            Event::SignOut => self.sign_out(out),
            Event::OpenStream => self.open_stream(now, out),
            Event::Authorize { query } => self.authorize(query, out),
            Event::AskLink => self.ask_link(out),
            Event::AskApproval { port } => self.ask_approval(port, out),
            Event::ReadApproval { code } => self.read_approval(code, out),
            Event::DecideApproval { code, approve } => self.decide_approval(code, approve, out),
            Event::Start { kept } => self.start_store(kept, out),
            Event::Save { record } => self.save(record, out),
            Event::Erase { key } => self.erase(key, out),
            Event::Stored => self.written(),
            Event::NotStored => self.write_failed(out),
            Event::Open { watch, subject, holds } => self.open(watch, subject, holds, out),
            Event::Continue { watch, subject } => {
                self.forget(watch, out);
                self.open(watch, Watchable::Jig(subject), None, out);
            }
            Event::Close { watch } => self.close(watch, out),
            Event::Streamed { message } => self.streamed(now, message, out),
            Event::StreamGone => self.drop_stream(out),
            Event::StreamLetGo => self.let_go(out),
            Event::StreamResume => {
                if self.resting {
                    self.resting = false;
                    self.begin_stream(now);
                }
            }
            Event::Send { attempt, key, ask, value } => self.send(attempt, key, ask, value, out),
            Event::Read { read, what } => self.read(read, what, false, out),
            Event::ReadAgain { read, what } => self.read(read, what, true, out),
            Event::Reply { exchange, message } => {
                self.transport.remove(&exchange);
                if self.batches.contains_key(&exchange) {
                    self.batch_lost(exchange, out);
                    self.batches.remove(&exchange);
                } else {
                    self.answered(exchange, &message, out);
                }
            }
            Event::Part { exchange, message } => self.part(exchange, &message, out),
            Event::Done { exchange } => {
                if self.batches.contains_key(&exchange) {
                    self.transport.remove(&exchange);
                    self.batch_lost(exchange, out);
                    self.batches.remove(&exchange);
                }
            }
            Event::Lost { exchange } => {
                self.transport.remove(&exchange);
                if self.batches.contains_key(&exchange) {
                    self.batch_lost(exchange, out);
                    self.batches.remove(&exchange);
                } else if let Some(attempt) = self.attempts.remove(&exchange) {
                    self.failure(attempt, out);
                }
            }
        }
        // Settle after the whole event: sign-out and stream loss discard held work first.
        // This also covers cancellation and store failure releasing logical attempts.
        self.resume_watches(out);
    }
    pub fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        if let Some(stream) = &self.stream
            && now >= stream.silence()
        {
            self.drop_stream(out);
        }
    }
    fn send(&mut self, attempt: Token, key: RequestKey, ask: Ask, value: Option<Secret>, out: &mut Queue<Request>) {
        let mut carrying = value.is_some();
        if let Ask::Jig(ask) = &ask
            && let jig_client_domain::contract::Ask::AccountChange {
                change: jig_client_domain::contract::AccountChange::MoveOut { .. },
                ..
            } = ask.as_ref()
        {
            carrying = true;
        }
        // An exchange carrying a value either way never left if it cannot be sent.
        let refuse: fn(Token, &mut Queue<Request>) = if carrying { unsent } else { lost };
        let mut keyed_count = 0_u32;
        for (_, attempt) in &self.attempts {
            match attempt.kind {
                ExchangeKind::Attempt { .. } => keyed_count = keyed_count.saturating_add(1),
                ExchangeKind::LinkAsk
                | ExchangeKind::Authorize
                | ExchangeKind::Approval(_)
                | ExchangeKind::SignInApproval
                | ExchangeKind::SignIn
                | ExchangeKind::SignOut { .. }
                | ExchangeKind::Read { .. }
                | ExchangeKind::WatchOpen { .. }
                | ExchangeKind::WatchClose { .. } => {}
            }
        }
        if keyed_count >= self.limits.client().requests.requests {
            refuse(attempt, out);
            return;
        }
        let Some(next) = self.next.checked_add(1) else {
            refuse(attempt, out);
            return;
        };
        let Ok(record) = keyed(key, ask, value, self.limits.wire()) else {
            refuse(attempt, out);
            return;
        };
        let Ok(bytes) = record.encode(self.limits.wire()) else {
            refuse(attempt, out);
            return;
        };
        let exchange = Token::new(self.next);
        self.next = next;
        let state = Attempt {
            parts: List::with_capacity(0),
            held: None,
            token: attempt,
            owner: record.owner.clone(),
            version: record.version,
            kind: ExchangeKind::Attempt { carrying, key },
        };
        self.attempts.insert(exchange, state).expect("checked exchange capacity");
        self.exchange(exchange, Message::Request(bytes), out);
    }
    fn read(&mut self, read: Token, what: Readable, again: bool, out: &mut Queue<Request>) {
        let turn = if let Readable::Jig(jig_client_domain::contract::Read::Turn { task, attempt, turn }) = &what {
            Some((*task, *attempt, *turn))
        } else {
            None
        };
        let owner = match &what {
            Readable::Jig(_) => w::Owner::Jig,
            Readable::Family { record: value, .. } => w::Owner::Family(w::Family { number: value.family }),
        };
        if !self.has_exchange_room() {
            read_none(read, &owner, jig_client_domain::contract::ReadNone::Unreachable, out);
            return;
        }
        let Some(next) = self.next.checked_add(1) else {
            read_none(read, &owner, jig_client_domain::contract::ReadNone::Unreachable, out);
            return;
        };
        let thinking = if let Readable::Jig(
            jig_client_domain::contract::Read::Activity { thinking, .. }
            | jig_client_domain::contract::Read::ActivityBeside { thinking, .. },
        ) = &what
        {
            *thinking
        } else {
            false
        };
        let retry = if again { None } else { Some(what.clone()) };
        let parts = match &what {
            Readable::Jig(jig_client_domain::contract::Read::Tasks { query, .. }) => query.parts.clone(),
            Readable::Jig(_) | Readable::Family { .. } => List::with_capacity(0),
        };
        let Ok(record) = translate::reads::owned(what, self.limits.wire()) else {
            read_none(read, &owner, jig_client_domain::contract::ReadNone::Unreachable, out);
            return;
        };
        let Ok(bytes) = record.encode(self.limits.wire()) else {
            read_none(read, &owner, jig_client_domain::contract::ReadNone::Unreachable, out);
            return;
        };
        let exchange = Token::new(self.next);
        self.next = next;
        let state = Attempt {
            parts,
            held: None,
            token: read,
            owner,
            version: record.version,
            kind: ExchangeKind::Read { turn, retry, thinking },
        };
        self.attempts.insert(exchange, state).expect("checked exchange capacity");
        self.exchange(exchange, Message::Read(bytes), out);
    }
    pub(super) fn answered(&mut self, exchange: Token, body: &[u8], out: &mut Queue<Request>) {
        let Some(attempt) = self.attempts.remove(&exchange) else { return };
        match attempt.kind {
            ExchangeKind::SignIn | ExchangeKind::SignInApproval | ExchangeKind::SignOut { .. } => {
                self.signing_answer(attempt.kind, attempt.held, body, out);
                return;
            }
            ExchangeKind::LinkAsk => {
                self.asked_link(body, out);
                return;
            }
            ExchangeKind::Approval(kind) => {
                self.approval_answer(kind, body, out);
                return;
            }
            ExchangeKind::Authorize => {
                self.authorized(body, out);
                return;
            }
            ExchangeKind::Attempt { .. } => {}
            ExchangeKind::WatchOpen { name } | ExchangeKind::WatchClose { name } => {
                self.watch_answer(attempt, name, body, out);
                return;
            }
            ExchangeKind::Read { .. } => {
                self.read_answer(attempt, body, out);
                return;
            }
        }
        let Ok(record) = w::KeyedAnswer::decode(self.limits.wire(), &mut Reader::new(body)) else {
            out.push(Request::Fact { fact: Fact::UndecodableAnswer });
            out.push(Request::Answer {
                attempt: attempt.token,
                envelope: RequestEnvelope::Lost,
                answer: None,
                why: Some(Retry::Undecodable),
            });
            return;
        };
        if let w::KeyedAnswer::NotServed(value) = &record {
            self.not_served(&value.owner, out);
            out.push(Request::Answer {
                attempt: attempt.token,
                envelope: RequestEnvelope::Again,
                answer: None,
                why: None,
            });
            return;
        }
        let why = match &record {
            w::KeyedAnswer::Busy => Some(Retry::Busy),
            w::KeyedAnswer::TableFull(value) => {
                Some(Retry::TableFull(crate::generated::client::table_full_to_domain(value.clone())))
            }
            w::KeyedAnswer::AnswersFull(value) => {
                Some(Retry::Full { held: value.held, room_at: Wall::from_nanos(value.room_at) })
            }
            w::KeyedAnswer::NotReady => Some(Retry::NotReady),
            w::KeyedAnswer::SignedOut | w::KeyedAnswer::NotServed(_) => None,
            w::KeyedAnswer::FinalAnswer(_) => Some(Retry::Undecodable),
        };
        let envelope = match record {
            w::KeyedAnswer::NotServed(_) => unreachable!("version refusal returned"),
            w::KeyedAnswer::Busy
            | w::KeyedAnswer::NotReady
            | w::KeyedAnswer::AnswersFull(_)
            | w::KeyedAnswer::TableFull(_) => RequestEnvelope::Again,
            w::KeyedAnswer::SignedOut => RequestEnvelope::SignedOut,
            w::KeyedAnswer::FinalAnswer(record) => {
                let credential = translate::answers::credential(&record, &self.limits);
                let answer = self.final_answer(&attempt, record);
                match answer {
                    Ok(answer) => {
                        if let Some((party, credential)) = credential {
                            out.push(Request::ServiceCredential { party, credential });
                        }
                        out.push(Request::Answer {
                            attempt: attempt.token,
                            envelope: RequestEnvelope::Final,
                            answer: Some(answer),
                            why: None,
                        });
                        return;
                    }
                    Err(_) => {
                        out.push(Request::Fact { fact: Fact::UndecodableAnswer });
                        RequestEnvelope::Lost
                    }
                }
            }
        };
        if envelope == RequestEnvelope::SignedOut {
            self.end_sign_in(out);
            out.push(Request::Signing { signing: crate::Signing::SignedOut });
        }
        out.push(Request::Answer { attempt: attempt.token, envelope, answer: None, why });
    }
    fn final_answer(&self, attempt: &Attempt, record: w::Owned) -> Result<Answered, Undecodable> {
        if record.owner == attempt.owner && record.version == attempt.version {
            return match &record.owner {
                w::Owner::Jig => match translate::answers::answer(w::KeyedAnswer::FinalAnswer(record), &self.limits) {
                    Ok(answer) => Ok(Answered::Jig(answer)),
                    Err(problem) => Err(problem),
                },
                w::Owner::Family(owner) => Ok(Answered::Family(Family {
                    family: owner.number,
                    version: record.version,
                    bytes: skein_lib::bytes::copy_of(&record.record),
                })),
            };
        }
        if record.owner == w::Owner::Jig && record.version == w::VERSION && attempt.owner != w::Owner::Jig {
            let answer = translate::answers::answer(w::KeyedAnswer::FinalAnswer(record), &self.limits)?;
            return match answer {
                answer @ jig_client_domain::contract::Answer::Refused { .. } => Ok(Answered::Jig(answer)),
                jig_client_domain::contract::Answer::Done(_) => Err(Undecodable::Version),
            };
        }
        Err(Undecodable::Version)
    }
    fn read_answer(&mut self, attempt: Attempt, body: &[u8], out: &mut Queue<Request>) {
        if let ExchangeKind::Read { turn: Some(identity), .. } = attempt.kind {
            match translate::turn::inspect(body, identity, &self.limits) {
                Ok(None) => {}
                Ok(Some(why)) => {
                    read_none(attempt.token, &attempt.owner, why, out);
                    return;
                }
                Err(_) => {
                    read_none(attempt.token, &attempt.owner, jig_client_domain::contract::ReadNone::Malformed, out);
                    return;
                }
            }
        }
        let result = match w::ReadAnswer::decode(self.limits.wire(), &mut Reader::new(body)) {
            Ok(w::ReadAnswer::NotServed(value)) => {
                self.not_served(&value.owner, out);
                out.push(Request::Read {
                    read: attempt.token,
                    result: Readout::NotServed { family: translate::envelope::family(&value.owner) },
                });
                return;
            }
            Ok(w::ReadAnswer::None(record)) => {
                if record.value == w::ReadNone::SignedOut {
                    self.end_sign_in(out);
                    out.push(Request::Signing { signing: crate::Signing::SignedOut });
                }
                read_none(attempt.token, &attempt.owner, translate::reads::none(&record.value), out);
                return;
            }
            Ok(w::ReadAnswer::Value(record)) => read_value(&attempt, record, &self.limits),
            Err(_) => Err(Undecodable::Malformed),
        };
        match result {
            Ok(result) => out.push(Request::Read { read: attempt.token, result }),
            Err(_) => {
                out.push(Request::Fact { fact: Fact::UndecodableDocument });
                match attempt.kind {
                    ExchangeKind::Read { .. } => {
                        read_none(attempt.token, &attempt.owner, jig_client_domain::contract::ReadNone::Malformed, out);
                    }
                    ExchangeKind::LinkAsk
                    | ExchangeKind::Approval(_)
                    | ExchangeKind::SignInApproval
                    | ExchangeKind::Authorize
                    | ExchangeKind::Attempt { .. }
                    | ExchangeKind::SignIn
                    | ExchangeKind::SignOut { .. }
                    | ExchangeKind::WatchOpen { .. }
                    | ExchangeKind::WatchClose { .. } => failed(attempt, out),
                }
            }
        }
    }
}
fn read_value(attempt: &Attempt, record: w::Owned, limits: &Limits) -> Result<Readout, Undecodable> {
    if record.owner != attempt.owner || record.version != attempt.version {
        return Err(Undecodable::Version);
    }
    match &record.owner {
        w::Owner::Jig => {
            let thinking = if let ExchangeKind::Read { thinking, .. } = &attempt.kind { *thinking } else { false };
            let value = translate::reads::value_selected(&record.record, limits, thinking)?;
            if let jig_client_domain::contract::ReadValue::Tasks(page) = &value {
                translate::queries::check_rows(&page.live, &attempt.parts)?;
                match &page.ended {
                    jig_client_domain::contract::EndedGroup::Rows { rows, .. } => {
                        translate::queries::check_rows(rows, &attempt.parts)?;
                    }
                    jig_client_domain::contract::EndedGroup::None => (),
                }
            }
            Ok(Readout::Jig(jig_client_domain::contract::ReadResult::Value(value)))
        }
        w::Owner::Family(owner) => {
            let family = owner.number;
            Ok(Readout::Family { family, record: Some(record.record) })
        }
    }
}
fn read_none(read: Token, owner: &w::Owner, why: jig_client_domain::contract::ReadNone, out: &mut Queue<Request>) {
    use jig_client_domain::contract::ReadNone;
    // Busy and loss belong to the exchange, not the family's document: callers can retry them
    // (protocol/client/wire.md, 2.3; protocol/client/testing.md, 1).
    let transient = match why {
        ReadNone::Busy | ReadNone::Unreachable => true,
        ReadNone::TooLarge { .. }
        | ReadNone::TooLinked { .. }
        | ReadNone::Malformed
        | ReadNone::Unknown
        | ReadNone::Refused
        | ReadNone::Gone
        | ReadNone::SignedOut => false,
    };
    let result = match owner {
        w::Owner::Family(owner) if !transient => Readout::Family { family: owner.number, record: None },
        w::Owner::Jig | w::Owner::Family(_) => Readout::Jig(jig_client_domain::contract::ReadResult::None(why)),
    };
    out.push(Request::Read { read, result });
}
fn failed(attempt: Attempt, out: &mut Queue<Request>) {
    match attempt.kind {
        ExchangeKind::LinkAsk => {
            out.push(Request::AskedLink(crate::AskedLink::NotAsked(crate::NotAsked::Lost)));
        }
        ExchangeKind::Approval(kind) => out.push(Request::Approval(kind.lost())),
        ExchangeKind::Authorize => out.push(Request::Authorized(crate::Authorized::Lost)),
        ExchangeKind::Attempt { .. } => lost(attempt.token, out),
        ExchangeKind::SignIn | ExchangeKind::SignInApproval | ExchangeKind::SignOut { .. } => {
            out.push(Request::Signing { signing: crate::Signing::Lost });
        }
        ExchangeKind::WatchOpen { .. } | ExchangeKind::WatchClose { .. } => {
            unreachable!("watch failure belongs to its map")
        }
        ExchangeKind::Read { .. } => {
            read_none(attempt.token, &attempt.owner, jig_client_domain::contract::ReadNone::Unreachable, out);
        }
    }
}
fn lost(attempt: Token, out: &mut Queue<Request>) {
    out.push(Request::Answer { attempt, envelope: RequestEnvelope::Lost, answer: None, why: Some(Retry::Lost) });
}
pub(super) fn unsent(attempt: Token, out: &mut Queue<Request>) {
    out.push(Request::Answer { attempt, envelope: RequestEnvelope::Again, answer: None, why: None });
}
fn keyed(key: RequestKey, ask: Ask, value: Option<Secret>, limits: &w::Limits) -> Result<w::Keyed, w::Problem> {
    let (owner, version, request) = match ask {
        Ask::Jig(ask) => {
            let record = translate::asks::ask(&ask, limits)?;
            let mut writer = Writer::new(skein_lib::length::usize_of(record.measure(limits)?));
            record.write(limits, &mut writer).expect("measured ask");
            (w::Owner::Jig, w::VERSION, writer.finish())
        }
        Ask::Family { scope, record } => {
            let owner = w::Family { number: record.family };
            (w::Owner::Family(owner), record.version, translate::envelope::request(scope, &record, limits)?)
        }
    };
    Ok(w::Keyed { key, owner, version, request, value })
}

impl Link {
    pub(super) fn token(&mut self) -> Option<Token> {
        let next = self.next.checked_add(1)?;
        let token = Token::new(self.next);
        self.next = next;
        Some(token)
    }
    fn open(&mut self, watch: Token, subject: Watchable, holds: Option<[u8; 32]>, out: &mut Queue<Request>) {
        if self.watches.0.contains_key(&watch) {
            return;
        }
        let reserved = u32::from(!self.watches.0.contains_key(&Token::new(0)));
        if self.watches.0.len() >= self.watches.0.capacity().saturating_sub(reserved) {
            out.push(Request::Ended { watch, end: jig_client_domain::contract::WatchEnd::Busy });
            return;
        }
        let parts = match &subject {
            Watchable::Jig(jig_client_domain::contract::Subject::Tasks { query, .. }) => query.parts.clone(),
            Watchable::Jig(jig_client_domain::contract::Subject::Inbox { parts, .. }) => parts.clone(),
            Watchable::Jig(_) | Watchable::Family { .. } => List::with_capacity(0),
        };
        let Ok(subject) = translate::watches::owned(subject, self.limits.wire()) else {
            out.push(Request::Ended { watch, end: jig_client_domain::contract::WatchEnd::Dropped });
            return;
        };
        if subject.measure(self.limits.wire()).is_err() {
            out.push(Request::Ended { watch, end: jig_client_domain::contract::WatchEnd::Dropped });
            return;
        }
        let Some(name) = self.token() else {
            out.push(Request::Ended { watch, end: jig_client_domain::contract::WatchEnd::Dropped });
            return;
        };
        let opening = crate::watches::Opening {
            parts,
            name: name.raw(),
            owner: subject.owner.clone(),
            version: subject.version,
            subject: Some(subject),
            holds,
            live: false,
            admitted: false,
            closing: false,
            held: None,
        };
        self.watches.0.insert(watch, opening).expect("checked watch capacity");
        if let Some(stream) = &self.stream
            && stream.name.is_some()
        {
            self.send_open(watch, out);
        }
    }
    fn open_stream(&mut self, now: Time, _out: &mut Queue<Request>) {
        if self.stream.is_some() || self.resting || self.refusal(&w::Owner::Jig).is_some() {
            return;
        }
        self.begin_stream(now);
    }
    fn begin_stream(&mut self, now: Time) {
        self.watches
            .0
            .insert(
                Token::new(0),
                crate::watches::Opening {
                    parts: List::with_capacity(0),
                    name: 0,
                    owner: w::Owner::Jig,
                    version: wire::VERSION,
                    subject: None,
                    holds: None,
                    live: false,
                    admitted: true,
                    closing: false,
                    held: None,
                },
            )
            .expect("room reserved for stream me");
        self.stream = Some(crate::silence::Silence::new(self.limits.client().heartbeat, now));
        self.gathered.push(Gathered::OpenStream { credential: self.credential.clone() });
    }
    fn has_watch_room(&self) -> bool {
        let mut sent = self.retired.len();
        for (_, opening) in &self.watches.0 {
            if opening.subject.is_none() {
                sent = sent.saturating_add(1);
            }
        }
        sent < self.limits.client().watches
    }
    fn send_open(&mut self, watch: Token, out: &mut Queue<Request>) {
        let Some(stream) = self.stream_name() else { return };
        let opening = self.watches.0.get(&watch).expect("pending opening");
        if self.refusal(&opening.owner).is_some() {
            self.watches.end(watch, jig_client_domain::contract::WatchEnd::NotServed, out);
            return;
        }
        if !self.has_watch_room() {
            let opening = self.watches.0.get_mut(&watch).expect("pending opening");
            opening.held = Some(Token::new(opening.name));
            return;
        }
        let Some(exchange) = self.token() else {
            self.watches.end(watch, jig_client_domain::contract::WatchEnd::Dropped, out);
            return;
        };
        let opening = self.watches.0.get_mut(&watch).expect("pending opening");
        let Some(subject) = opening.subject.take() else { return };
        opening.held = None;
        let holds = match opening.holds {
            Some(bytes) => Some(w::Digest { bytes }),
            None => None,
        };
        let record = w::Open { stream, watch: opening.name, subject, holds };
        let attempt = Attempt {
            parts: List::with_capacity(0),
            held: None,
            token: watch,
            owner: opening.owner.clone(),
            version: opening.version,
            kind: ExchangeKind::WatchOpen { name: opening.name },
        };
        self.attempts.insert(exchange, attempt).expect("checked opening exchange capacity");
        let mut writer = Writer::new(skein_lib::length::usize_of(
            record.measure(self.limits.wire()).expect("bounded client record"),
        ));
        record.write(self.limits.wire(), &mut writer).expect("measured opening");
        self.exchange(exchange, Message::Watch(writer.finish()), out);
    }
    fn close(&mut self, watch: Token, out: &mut Queue<Request>) {
        let Some(opening) = self.watches.0.get(&watch) else { return };
        if opening.closing {
            return;
        }
        let name = opening.name;
        let unsent = opening.subject.is_some() || self.unsent_open(watch, name);
        if unsent {
            self.cancel_open(watch, name);
            self.watches.end(watch, jig_client_domain::contract::WatchEnd::Closed, out);
            return;
        }
        let Some(order) = self.token() else { return self.drop_stream(out) };
        let opening = self.watches.0.get_mut(&watch).expect("closing watch");
        opening.closing = true;
        opening.held = Some(order);
    }
    fn unsent_open(&self, watch: Token, name: u64) -> bool {
        for pending in &self.gathered {
            match pending {
                Gathered::Exchange { exchange, .. } => {
                    if let Some(attempt) = self.attempts.get(exchange) {
                        match attempt.kind {
                            ExchangeKind::WatchOpen { name: pending } => {
                                if pending == name && attempt.token == watch {
                                    return true;
                                }
                            }
                            ExchangeKind::LinkAsk
                            | ExchangeKind::Authorize
                            | ExchangeKind::Approval(_)
                            | ExchangeKind::SignInApproval
                            | ExchangeKind::SignIn
                            | ExchangeKind::SignOut { .. }
                            | ExchangeKind::Attempt { .. }
                            | ExchangeKind::Read { .. }
                            | ExchangeKind::WatchClose { .. } => {}
                        }
                    }
                }
                Gathered::OpenStream { .. } | Gathered::CloseStream => {}
            }
        }
        false
    }
    fn send_close(&mut self, watch: Token, out: &mut Queue<Request>) {
        let Some(stream) = &self.stream else { return };
        let stream = stream.name.expect("sent opening has hello");
        let Some(exchange) = self.token() else { return self.drop_stream(out) };
        let opening = self.watches.0.get_mut(&watch).expect("held closing");
        let name = opening.name;
        opening.held = None;
        let attempt = Attempt {
            parts: List::with_capacity(0),
            held: None,
            token: watch,
            owner: opening.owner.clone(),
            version: opening.version,
            kind: ExchangeKind::WatchClose { name },
        };
        self.attempts.insert(exchange, attempt).expect("checked closing exchange capacity");
        self.unwatch(exchange, stream, name, out);
    }
    fn resume_watches(&mut self, out: &mut Queue<Request>) {
        for _ in 0..self.watches.0.len() {
            let mut first: Option<(Token, Token)> = None;
            for (watch, opening) in &self.watches.0 {
                if let Some(order) = opening.held {
                    if !opening.closing && !self.has_watch_room() {
                        continue;
                    }
                    if opening.closing && !opening.admitted {
                        continue;
                    }
                    if let Some((_, previous)) = first
                        && previous < order
                    {
                        continue;
                    }
                    first = Some((*watch, order));
                }
            }
            let Some((watch, _)) = first else { return };
            if self.watches.0.get(&watch).expect("held watch").closing {
                self.send_close(watch, out);
            } else {
                self.send_open(watch, out);
                if let Some(opening) = self.watches.0.get(&watch)
                    && opening.held.is_some()
                {
                    return;
                }
            }
        }
    }
    pub(super) fn cancel_open(&mut self, watch: Token, name: u64) {
        let mut tokens = List::with_capacity(self.attempts.len());
        for (exchange, attempt) in &self.attempts {
            match attempt.kind {
                ExchangeKind::WatchOpen { name: old } | ExchangeKind::WatchClose { name: old } => {
                    if attempt.token == watch && old == name {
                        tokens.push(*exchange).expect("bounded exchanges");
                    }
                }
                ExchangeKind::LinkAsk
                | ExchangeKind::Approval(_)
                | ExchangeKind::SignInApproval
                | ExchangeKind::Authorize
                | ExchangeKind::Attempt { .. }
                | ExchangeKind::Read { .. }
                | ExchangeKind::SignIn
                | ExchangeKind::SignOut { .. } => {}
            }
        }
        for exchange in &tokens {
            assert!(self.attempts.remove(exchange).is_some(), "collected live watch exchange");
        }
    }
    fn forget(&mut self, watch: Token, out: &mut Queue<Request>) {
        if let Some(opening) = self.watches.0.remove(&watch) {
            if opening.subject.is_some() || self.unsent_open(watch, opening.name) {
                self.cancel_open(watch, opening.name);
                return;
            }
            self.retired.insert(opening.name, watch).expect("retired watches keep their engine room");
            if opening.admitted {
                self.cancel_open(watch, opening.name);
                self.retired_close(watch, opening.name, out);
            }
        }
    }
    pub(super) fn unwatch(&mut self, exchange: Token, stream: [u8; 16], watch: u64, out: &mut Queue<Request>) {
        let record = w::WatchClose { stream, watch };
        let mut writer = Writer::new(skein_lib::length::usize_of(
            record.measure(self.limits.wire()).expect("bounded client record"),
        ));
        record.write(self.limits.wire(), &mut writer).expect("measured closing");
        self.exchange(exchange, Message::Unwatch(writer.finish()), out);
    }
    fn watch_answer(&mut self, attempt: Attempt, name: u64, body: &[u8], out: &mut Queue<Request>) {
        if self.watches.named(name) != Some(attempt.token) {
            self.retired_answer(attempt, name, body, out);
            return;
        }
        match attempt.kind {
            ExchangeKind::WatchOpen { .. } => match w::OpenAnswer::decode(self.limits.wire(), &mut Reader::new(body)) {
                Ok(w::OpenAnswer::NotServed(value)) => {
                    self.not_served(&value.owner, out);
                    self.watches.end(attempt.token, jig_client_domain::contract::WatchEnd::NotServed, out);
                }
                Ok(w::OpenAnswer::Admitted) => {
                    self.watches.0.get_mut(&attempt.token).expect("named opening").admitted = true;
                    self.watches.opened(attempt.token, out);
                }
                Ok(w::OpenAnswer::Refused(why)) => {
                    let end = translate::watches::refused(&why.why);
                    self.watches.end(attempt.token, end, out);
                    if end == jig_client_domain::contract::WatchEnd::SignedOut {
                        self.end_sign_in(out);
                        out.push(Request::Signing { signing: crate::Signing::SignedOut });
                    }
                }
                Err(_) => {
                    out.push(Request::Fact { fact: Fact::UndecodableWatchAnswer });
                    self.failure(attempt, out);
                }
            },
            ExchangeKind::WatchClose { .. } => {
                match w::CloseAnswer::decode(self.limits.wire(), &mut Reader::new(body)) {
                    Ok(w::CloseAnswer::Closed) => {
                        self.watches.end(attempt.token, jig_client_domain::contract::WatchEnd::Closed, out);
                    }
                    Ok(w::CloseAnswer::SignedOut) => {
                        self.watches.end(attempt.token, jig_client_domain::contract::WatchEnd::SignedOut, out);
                        self.end_sign_in(out);
                        out.push(Request::Signing { signing: crate::Signing::SignedOut });
                    }
                    Err(_) => {
                        out.push(Request::Fact { fact: Fact::UndecodableWatchAnswer });
                        self.failure(attempt, out);
                    }
                }
            }
            ExchangeKind::LinkAsk
            | ExchangeKind::Approval(_)
            | ExchangeKind::SignInApproval
            | ExchangeKind::Authorize
            | ExchangeKind::Attempt { .. }
            | ExchangeKind::Read { .. }
            | ExchangeKind::SignIn
            | ExchangeKind::SignOut { .. } => {
                unreachable!("watch exchange kind")
            }
        }
    }
    pub(super) fn failure(&mut self, attempt: Attempt, out: &mut Queue<Request>) {
        match attempt.kind {
            ExchangeKind::WatchOpen { name } | ExchangeKind::WatchClose { name } => {
                if self.watches.named(name) == Some(attempt.token) || self.retired.get(&name) == Some(&attempt.token) {
                    self.drop_stream(out);
                }
            }
            ExchangeKind::SignOut { generation } if generation != self.generation => {}
            ExchangeKind::SignIn | ExchangeKind::SignInApproval | ExchangeKind::SignOut { .. } => {
                out.push(Request::Signing { signing: crate::Signing::Lost });
            }
            ExchangeKind::LinkAsk => {
                out.push(Request::AskedLink(crate::AskedLink::NotAsked(crate::NotAsked::Lost)));
            }
            ExchangeKind::Approval(kind) => out.push(Request::Approval(kind.lost())),
            ExchangeKind::Read { retry: Some(what), .. } => out.push(Request::ReadAgain { read: attempt.token, what }),
            ExchangeKind::Authorize | ExchangeKind::Attempt { .. } | ExchangeKind::Read { retry: None, .. } => {
                failed(attempt, out);
            }
        }
    }
    fn streamed(&mut self, now: Time, message: Streamed, out: &mut Queue<Request>) {
        let Some(stream) = &mut self.stream else { return };
        stream.progress(now);
        let result = match message {
            Streamed::Full(full) => {
                self.drop_stream(out);
                out.push(Request::StreamsFull { full });
                return;
            }
            Streamed::Heartbeat => {
                self.watches.alive(out);
                return;
            }
            Streamed::SignedOut => {
                self.end_sign_in(out);
                out.push(Request::Signing { signing: crate::Signing::SignedOut });
                return;
            }
            Streamed::Record(record) => self.stream_record(&record, out),
        };
        if let Err(why) = result {
            match why {
                StreamRefusal::Record(Undecodable::Malformed | Undecodable::Version) => {
                    out.push(Request::Fact { fact: Fact::UndecodableEvent });
                }
                StreamRefusal::Record(Undecodable::TooLarge | Undecodable::Bound(_)) | StreamRefusal::Order => {}
            }
            self.drop_stream(out);
        }
    }
    fn stream_record(&mut self, record: &[u8], out: &mut Queue<Request>) -> Result<(), StreamRefusal> {
        let mut reader = Reader::new(record);
        let tag = reader.u8();
        if tag == Some(hello::OPENED) {
            if self.stream_name().is_some() {
                return Err(StreamRefusal::Order);
            }
            let head = match hello::Head::read(self.limits.receiving(), &mut reader) {
                Ok(head) => head,
                Err(problem) => return Err(stream_problem(problem)),
            };
            let layouts = head.layouts.as_slice();
            let jig = hello::Judgement::at(layouts, None, w::LAYOUT);
            if !jig.served {
                return self.hello(&head.hello, layouts, jig, out);
            }
            let document = match w::Owned::read(self.limits.receiving(), &mut reader) {
                Ok(document) => document,
                Err(problem) => return Err(stream_problem(problem)),
            };
            stream_tail(&reader)?;
            self.hello(&head.hello, layouts, jig, out)?;
            if let Err(why) = self.watches.delivery(Token::new(0), document, None, &self.limits, out) {
                return Err(StreamRefusal::Record(why));
            }
            self.watches.alive(out);
            return Ok(());
        }
        if let Some(tag @ (DELIVERY | TEXT)) = tag {
            return self.watch_record(tag, reader, out);
        }
        let mut reader = Reader::new(record);
        let record = match w::StreamEvent::read(self.limits.receiving(), &mut reader) {
            Ok(record) => record,
            Err(problem) => return Err(stream_problem(problem)),
        };
        stream_tail(&reader)?;
        self.stream_event(record, out)
    }
    // A watch that has gone needs no body. A named watch's refusal is heard
    // like a delivery, except on the stream's own watch.
    fn watch_record(&mut self, tag: u8, mut body: Reader<'_>, out: &mut Queue<Request>) -> Result<(), StreamRefusal> {
        let mut head = body.clone();
        let name = head.u64().ok_or(StreamRefusal::Record(Undecodable::Malformed))?;
        if self.stream_name().is_none() {
            return Err(StreamRefusal::Order);
        }
        let Some(watch) = self.watches.named(name) else { return Ok(()) };
        let opening = self.watches.0.get(&watch).expect("named watch");
        if opening.closing {
            return Ok(());
        }
        let (result, digest, whole) = if tag == DELIVERY {
            // The digest follows the document bytes. Admit the envelope at
            // the wire ceiling before judging the document at the client bound.
            let value = match w::Delivery::read(&w::CEILINGS, &mut body) {
                Ok(value) => value,
                Err(problem) => return Err(stream_problem(problem)),
            };
            stream_tail(&body)?;
            (
                self.watches.delivery(watch, value.document, Some(value.digest), &self.limits, out),
                Some(value.digest),
                w::paths::OWNED_RECORD,
            )
        } else {
            if opening.owner != w::Owner::Jig || opening.version != w::VERSION {
                return Err(StreamRefusal::Record(Undecodable::Version));
            }
            (self.stream_text(watch, &mut head, out), None, w::paths::STREAM_TEXT_VALUE)
        };
        if let Err(why) = result {
            if name == 0 {
                return Err(StreamRefusal::Record(why));
            }
            let document_bytes = self.limits.client().document_bytes;
            let (path, bound) = match why {
                Undecodable::TooLarge => (whole, document_bytes),
                Undecodable::Bound(path) => (
                    path,
                    match self.limits.receiving().bound(path) {
                        Some(bound) => u64::from(bound),
                        None => document_bytes,
                    },
                ),
                Undecodable::Malformed | Undecodable::Version => return Err(StreamRefusal::Record(why)),
            };
            self.watches.answered(watch, out);
            out.push(Request::Watch {
                watch,
                event: WatchEvent::TooLarge { refused: TooLarge { field: path.name(), bound }, digest },
            });
        }
        self.watches.alive(out);
        Ok(())
    }
    fn stream_text(
        &mut self,
        watch: Token,
        body: &mut Reader<'_>,
        out: &mut Queue<Request>,
    ) -> Result<(), Undecodable> {
        let record = match w::RunText::read(self.limits.receiving(), body) {
            Ok(value) => value,
            Err(problem) => return Err(translate::classify(problem)),
        };
        if !body.is_empty() {
            return Err(Undecodable::Malformed);
        }
        let value = translate::live::run_text(record, &self.limits)?;
        self.watches.answered(watch, out);
        out.push(Request::Watch { watch, event: WatchEvent::Delivered(Delivery::Run(Box::new(value))) });
        Ok(())
    }
    fn stream_event(&mut self, record: w::StreamEvent, out: &mut Queue<Request>) -> Result<(), StreamRefusal> {
        let stream = self.stream.as_mut().expect("active stream");
        match record {
            w::StreamEvent::Hello(hello) => {
                if stream.name.is_some() {
                    return Err(StreamRefusal::Order);
                }
                let jig = hello::Judgement::at(&[], None, w::LAYOUT);
                return self.hello(&hello, &[], jig, out);
            }
            w::StreamEvent::Opened(_) | w::StreamEvent::Delivery(_) | w::StreamEvent::Text(_) => {
                unreachable!("Opened, Delivery and Text are read head first");
            }
            w::StreamEvent::Unchanged(value) => {
                if stream.name.is_none() {
                    return Err(StreamRefusal::Order);
                }
                if let Err(why) = self.watches.unchanged(value.watch, out) {
                    return Err(StreamRefusal::Record(why));
                }
            }
            w::StreamEvent::Ended(value) => {
                if stream.name.is_none() {
                    return Err(StreamRefusal::Order);
                }
                if value.watch == 0 {
                    if value.why == w::WatchEnd::SignedOut {
                        self.end_sign_in(out);
                        out.push(Request::Signing { signing: crate::Signing::SignedOut });
                    } else {
                        self.drop_stream(out);
                    }
                    return Ok(());
                }
                if let Some(watch) = self.retired.remove(&value.watch) {
                    self.cancel_open(watch, value.watch);
                }
                if let Some(watch) = self.watches.named(value.watch) {
                    self.cancel_open(watch, value.watch);
                    if let w::WatchEnd::NotServed(value) = &value.why {
                        self.not_served(&value.owner, out);
                    }
                    let end = translate::watches::ended(&value.why);
                    self.watches.end(watch, end, out);
                    if end == jig_client_domain::contract::WatchEnd::SignedOut {
                        self.end_sign_in(out);
                        out.push(Request::Signing { signing: crate::Signing::SignedOut });
                    }
                }
            }
        }
        self.watches.alive(out);
        Ok(())
    }
    fn hello(
        &mut self,
        hello: &w::Hello,
        layouts: &[w::Layout],
        jig: hello::Judgement,
        out: &mut Queue<Request>,
    ) -> Result<(), StreamRefusal> {
        let stream = self.stream.as_mut().expect("active stream");
        if let Err(why) = stream.hello(hello) {
            return Err(StreamRefusal::Record(why));
        }
        self.predecessor = Some(hello.stream);
        if let Err(why) = self.save_stream(hello.stream, out) {
            return Err(StreamRefusal::Record(why));
        }
        self.judgements.clear();
        self.judged(jig, out);
        for owner in self.limits.client().owners {
            self.judged(hello::Judgement::at(layouts, Some(owner.family), owner.layout), out);
        }
        let mut pending = List::with_capacity(self.limits.client().watches);
        for (watch, opening) in &self.watches.0 {
            if opening.subject.is_some() {
                pending.push(*watch).expect("bounded watches");
            }
        }
        for watch in &pending {
            let opening = self.watches.0.get(watch).expect("pending opening");
            if !jig.served || self.refusal(&opening.owner).is_some() {
                self.watches.end(*watch, jig_client_domain::contract::WatchEnd::NotServed, out);
            } else {
                let opening = self.watches.0.get_mut(watch).expect("pending opening");
                opening.held = Some(Token::new(opening.name));
            }
        }
        if !jig.served {
            self.drop_stream(out);
        }
        Ok(())
    }
    fn judged(&mut self, judgement: hello::Judgement, out: &mut Queue<Request>) {
        for index in 0..self.judgements.len() {
            let previous = self.judgements.get_mut(index).expect("held judgement");
            if previous.family == judgement.family {
                *previous = judgement;
                judgement.report(out);
                return;
            }
        }
        self.judgements.push(judgement).expect("one judgement per declared owner");
        judgement.report(out);
    }
    fn not_served(&mut self, owner: &w::Owner, out: &mut Queue<Request>) {
        let family = translate::envelope::family(owner);
        let declared = match family {
            None => true,
            Some(family) => {
                let mut declared = false;
                for owner in self.limits.client().owners {
                    declared |= owner.family == family;
                }
                declared
            }
        };
        if declared {
            self.judged(hello::Judgement { family, served: false }, out);
        }
    }
    pub(super) fn judged_hello(&self) -> bool {
        !self.judgements.is_empty()
    }
    pub(super) fn stream_name(&self) -> Option<[u8; 16]> {
        self.stream.as_ref()?.name
    }
    pub(super) fn refusal(&self, owner: &w::Owner) -> Option<Readout> {
        let family = translate::envelope::family(owner);
        for judgement in &self.judgements {
            if !judgement.served && (judgement.family.is_none() || judgement.family == family) {
                return Some(Readout::NotServed { family: judgement.family });
            }
        }
        None
    }
    pub(super) fn end_sign_in(&mut self, out: &mut Queue<Request>) {
        self.credential = None;
        self.expires = None;
        self.resting = false;
        while let Some((key, _)) = (&self.attempts).into_iter().next() {
            let key = *key;
            let attempt = self.attempts.remove(&key).expect("listed attempt");
            match attempt.kind {
                ExchangeKind::LinkAsk => {
                    out.push(Request::AskedLink(crate::AskedLink::NotAsked(crate::NotAsked::Lost)));
                }
                ExchangeKind::Approval(kind) => out.push(Request::Approval(kind.lost())),
                ExchangeKind::Authorize => out.push(Request::Authorized(crate::Authorized::Lost)),
                ExchangeKind::SignInApproval
                | ExchangeKind::SignIn
                | ExchangeKind::SignOut { .. }
                | ExchangeKind::Attempt { .. }
                | ExchangeKind::Read { .. }
                | ExchangeKind::WatchOpen { .. }
                | ExchangeKind::WatchClose { .. } => {}
            }
            // The table's attempts end with the sign-in; a carried one has no other answer.
            if attempt.carrying() {
                lost(attempt.token, out);
            }
        }
        // The sign-in's terminal ends the domain's me; it has no opening to answer.
        self.watches.0.remove(&Token::new(0));
        while let Some((watch, _)) = (&self.watches.0).into_iter().next() {
            let watch = *watch;
            self.watches.end(watch, jig_client_domain::contract::WatchEnd::SignedOut, out);
        }
        self.retired = Map::uncapped();
        self.discard_watch_messages();
        if self.stream.take().is_some() {
            self.gathered.push(Gathered::CloseStream);
        }
    }
    fn discard_watch_messages(&mut self) {
        for _ in 0..self.gathered.len() {
            let value = self.gathered.pop().expect("counted gathered transport");
            match value {
                Gathered::Exchange { message: Message::Watch(_) | Message::Unwatch(_), .. } => {}
                value @ (Gathered::Exchange { .. } | Gathered::OpenStream { .. } | Gathered::CloseStream) => {
                    self.gathered.push(value);
                }
            }
        }
    }
    fn let_go(&mut self, out: &mut Queue<Request>) {
        if self.stream.take().is_none() {
            return;
        }
        self.resting = true;
        self.detach_watches(None, out);
        out.push(Request::Fact { fact: Fact::StreamResting });
    }
    pub(super) fn drop_stream(&mut self, out: &mut Queue<Request>) {
        if self.stream.take().is_none() {
            return;
        }
        self.detach_watches(Some(jig_client_domain::contract::WatchEnd::Dropped), out);
        self.gathered.push(Gathered::CloseStream);
        out.push(Request::Fact { fact: Fact::StreamDropped });
    }
    fn detach_watches(&mut self, end: Option<jig_client_domain::contract::WatchEnd>, out: &mut Queue<Request>) {
        let retired = core::mem::replace(&mut self.retired, Map::uncapped());
        for (name, watch) in &retired {
            self.cancel_open(*watch, *name);
        }
        let mut watches = List::with_capacity(self.limits.client().watches);
        for (watch, _) in &self.watches.0 {
            watches.push(*watch).expect("bounded watches");
        }
        for watch in &watches {
            let name = self.watches.0.get(watch).expect("collected watch").name;
            self.cancel_open(*watch, name);
            if let Some(end) = end {
                self.watches.end(*watch, end, out);
            } else {
                self.watches.0.remove(watch);
            }
        }
        self.discard_watch_messages();
    }
}

fn stream_tail(reader: &Reader<'_>) -> Result<(), StreamRefusal> {
    if !reader.is_empty() {
        return Err(StreamRefusal::Record(Undecodable::Malformed));
    }
    Ok(())
}

fn stream_problem(problem: w::Problem) -> StreamRefusal {
    StreamRefusal::Record(translate::classify(problem))
}
