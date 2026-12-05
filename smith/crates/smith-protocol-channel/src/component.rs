//! Agent-side opening machine (protocol/channel.md, sections 2 and 5).
use alloc::boxed::Box;
use skein_channel::{Closed, Event, Frame, Lower, LowerEvent, Machine, Request, Role, Schema, StreamMode};
use skein_lib::{Duration, Map, Queue, Time, Token};
use smith_channel::Record;

use crate::calls;
use crate::credentials::Credentials;
use crate::facts;
use crate::generated::channel;
use crate::limits::{Error, Limits};
use smith_domain::run;
use smith_domain_session::record;
use smith_protocol_translate::{DecodedStart, Endpoints, answer_record};
use smith_protocol_translate::{encode_part, encode_turn, encode_turn_within};

mod cancellation;
mod ending;
mod notices;
mod receive;
mod state;
mod turns;

use ending::Ending;
use state::State;

use smith_channel::reason::RULES;

struct DisplayFrame {
    frame: Frame,
    bytes: u64,
}

fn turn_carrier(
    number: u32,
    read: Option<Token>,
    spent: run::Spend,
    opens_window: bool,
    body: Box<[u8]>,
) -> smith_channel::Turn {
    let last_read = match read {
        Some(name) => Some(name.raw()),
        None => None,
    };
    smith_channel::Turn { number, spent: spent.units, last_read, opens_window, body }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CallKey {
    pub(crate) activation: u64,
    pub(crate) completion: u32,
    pub(crate) position: u32,
}

impl CallKey {
    fn from_domain(name: run::CallName) -> CallKey {
        CallKey { activation: name.activation, completion: name.completion, position: name.position }
    }

    fn domain(self) -> run::CallName {
        run::CallName { activation: self.activation, completion: self.completion, position: self.position }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum CallRoute {
    Host { relay: run::RelayName, send: Token, withdrawn: bool, model: bool },
    Delivery { owner: Token, send: Token },
}

/// One channel event for the agent service.
#[derive(Debug)]
pub enum Heard {
    /// The channel is ready; `version` is this half's frozen wire version.
    Opened { version: u16 },
    /// Decoded Start whose mounts, live settings and reply right the service resolves before domain admission.
    Start { start: Box<DecodedStart> },
    /// A host-labelled message awaiting the service's admitted run name.
    Message { finish_requested: bool, name: Token, label: Box<[u8]>, text: Box<[u8]> },
    /// A translated host-tool or delivery terminal ready for the agent domain.
    Event { event: Box<smith_domain::Event> },
    /// A delivery frame never entered the stream; service settles its IO operation.
    DeliveryUnsent { owner: Token },
    /// The host kept this turn and prefix; the service supplies the admitted run name.
    Acknowledged { turn: u32 },
    /// A refreshed credential the service installs below the domain before granting its name.
    Grant { grant: smith_domain::Grant },
    /// The host asked to stop politely; the service resolves or awaits the admitted run name.
    Cancel,
    /// The host asks for the current turn to finish before cancellation.
    Drain { grace: Option<Duration> },
    /// The host kept this part and its prefix.
    PartKept { number: u32 },
    /// Independent write failure; input and terminal rights may still continue.
    WriteFailed,
    /// The channel ended before or after opening.
    Ended { why: Closed },
}

/// The responder's framed channel and checked sending terms.
#[derive(Debug)]
pub struct Component {
    machine: Machine,
    schema: Schema,
    events: Queue<Event>,
    state: State,
    ending: Ending,
    bodies: smith_channel::Limits,
    charter: smith_charter::v5::Limits,
    transcript: smith_transcript::v8::Limits,
    endpoints: Endpoints,
    calls: Map<CallKey, CallRoute>,
    withdrawn: u32,
    drained: bool,
    abandoned: bool,
    turn_capacity: u32,
    resume_turns: u32,
    search_hits: u32,
    fact_reserve_frames: u32,
    fact_reserve_bytes: u32,
    lost_facts: u64,
    lost_live_bytes: u64,
    credentials: Credentials,
}

impl Component {
    /// Build one channel with configured endpoint names and either stream shape.
    pub fn new(limits: &Limits, mode: StreamMode, endpoints: Endpoints) -> Result<Component, Error> {
        if !endpoints.fits(limits.endpoints, limits.charter.llm_endpoint) {
            return Err(Error::Endpoints);
        }
        let schema = match crate::limits::schema(limits) {
            Ok(schema) => schema,
            Err(error) => return Err(Error::Codec(error)),
        };
        let machine = match Machine::with_mode(schema.clone(), Role::Responder, limits.channel, mode) {
            Ok(machine) => machine,
            Err(error) => return Err(Error::Channel(error)),
        };
        Ok(Component {
            machine,
            schema,
            events: Queue::uncapped(),
            state: State::Opening,
            ending: Ending::Listening,
            bodies: limits.bodies,
            charter: limits.charter,
            transcript: limits.transcript,
            endpoints,
            calls: Map::with_capacity(limits.calls),
            withdrawn: 0,
            drained: false,
            abandoned: false,
            turn_capacity: limits.turns,
            resume_turns: limits.resume_turns,
            search_hits: limits.search_hits,
            fact_reserve_frames: limits.fact_reserve_frames,
            fact_reserve_bytes: limits.fact_reserve_bytes,
            lost_facts: 0,
            lost_live_bytes: 0,
            credentials: Credentials::new(limits.grants),
        })
    }

    /// The channel has reported its end to its service.
    #[must_use]
    pub const fn ended(&self) -> bool {
        self.ending.reported()
    }

    /// Whole input records and output frames handed to the pipe since the last sample.
    #[must_use]
    pub fn take_progress(&mut self) -> bool {
        let read = self.machine.take_record_read();
        let drained = core::mem::replace(&mut self.drained, false);
        read || drained
    }

    /// Whether output is queued or a withdrawn call still needs a host terminal.
    #[must_use]
    pub fn waits_for_host(&self) -> bool {
        self.machine.waiting().write == skein_channel::WriteWait::Frames
            || (self.state.admitted() && !self.ended() && self.withdrawn > 0)
    }

    fn remove_call(&mut self, key: &CallKey) -> Option<CallRoute> {
        let route = self.calls.remove(key)?;
        match route {
            CallRoute::Host { withdrawn: true, .. } => {
                self.withdrawn = self.withdrawn.checked_sub(1).expect("withdrawn route was counted");
            }
            CallRoute::Host { withdrawn: false, .. } | CallRoute::Delivery { .. } => {}
        }
        Some(route)
    }

    /// An ended channel still owes the terminals of calls it sent.
    #[must_use]
    pub fn has_work(&self) -> bool {
        self.ended() && !self.calls.is_empty()
    }

    /// Give up both streams. The service aborts their IO and the channel
    /// owes only its lost calls. Returns whether this is the first abandonment.
    pub fn abandon(&mut self, to_service: &mut Queue<Heard>, below: &mut Queue<Lower>) -> bool {
        if self.abandoned {
            return false;
        }
        self.abandoned = true;
        self.state = State::Refused;
        self.machine.down(Request::Close, &mut self.events, below);
        self.events.clear();
        self.ending.end(Closed::Owner, to_service);
        true
    }

    /// Consume one stream event and progress the opening.
    pub fn from_below(&mut self, event: LowerEvent, to_service: &mut Queue<Heard>, below: &mut Queue<Lower>) {
        if self.abandoned {
            return;
        }
        self.machine.up(event, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
    }

    /// Request the next read or write operation, including the initial Open read.
    pub fn fire(&mut self, to_service: &mut Queue<Heard>, below: &mut Queue<Lower>) {
        if !self.abandoned {
            self.machine.poll(&mut self.events, below);
            self.drain(to_service, below);
        }
        self.lost_call(to_service);
    }

    /// Send the domain's admission notice once the Start has entered it.
    pub fn send_admitted(
        &mut self,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.started() {
            return Err(Error::Order);
        }
        let record = smith_channel::Admitted {};
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::Admitted(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.state.admit();
        self.follow(below);
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Tell the host the one terminal of a refused message.
    pub fn send_message_refused(
        &mut self,
        name: Token,
        reason: run::MessageRefusal,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let reason = channel::message_refusal_to_record(&reason);
        let record = smith_channel::MessageRefused { name: name.raw(), reason };
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::MessageRefused(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Send the domain's final answer and finish the write stream after it.
    #[expect(clippy::too_many_arguments, reason = "the final answer carries its read fence and cut-short commands")]
    pub fn send_answer(
        &mut self,
        now: Time,
        answer: run::Answer,
        read: Option<Token>,
        cut_short: Box<[Box<[u8]>]>,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let permitted = match &answer {
            run::Answer::Refused(_) => self.state.started(),
            run::Answer::Parked { .. } | run::Answer::Accepted { .. } | run::Answer::Failed { .. } => {
                self.state.admitted()
            }
        };
        if !permitted {
            return Err(Error::Order);
        }
        let record = answer_record(now, answer, read, cut_short, &self.bodies, &self.charter)?;
        let frame = match smith_channel::frame(smith_channel::Body::Answer(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.state.answer();
        self.follow(below);
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.machine.down(Request::Finish, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Tell the host that main's command runs beside its turns.
    pub fn send_background(
        &mut self,
        number: u32,
        description: Option<Box<[u8]>>,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let record = smith_channel::Background { number, description };
        if let Err(problem) = record.measure(&self.bodies) {
            return Err(Error::ChannelBody(problem));
        }
        self.send_background_notice(smith_channel::Body::Background(record), token, to_service, below)
    }

    /// Tell the host that a background command ended.
    pub fn send_background_ended(
        &mut self,
        number: u32,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let record = smith_channel::BackgroundEnded { number };
        if let Err(problem) = record.measure(&self.bodies) {
            return Err(Error::ChannelBody(problem));
        }
        self.send_background_notice(smith_channel::Body::BackgroundEnded(record), token, to_service, below)
    }

    fn send_background_notice(
        &mut self,
        body: smith_channel::Body,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let frame = match smith_channel::frame(body) {
            Ok(frame) => frame,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Tell the host that the run waits after the last message it read.
    pub fn send_waiting(
        &mut self,
        read: Option<Token>,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let last_read = match read {
            Some(name) => Some(name.raw()),
            None => None,
        };
        let record = smith_channel::Waiting { last_read };
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::Waiting(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Leave a live agent's termination signal to its admitted host.
    pub fn send_signalled(
        &mut self,
        record: smith_channel::Signalled,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::Signalled(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Announce the bounded span of a check or other long operation.
    pub fn send_long(
        &mut self,
        operation: smith_domain::Operation,
        span: Duration,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let next = self.state.active()?.long_open.checked_add(1).ok_or(Error::Order)?;
        let operation = channel::operation_to_record(&operation);
        let record = smith_channel::Long { operation, span };
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::Long(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.state.active_mut()?.long_open = next;
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// End one announced operation after its observed terminal.
    pub fn send_long_done(
        &mut self,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() || self.state.active()?.long_open == 0 {
            return Err(Error::Order);
        }
        let record = smith_channel::LongDone {};
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::LongDone(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        let active = self.state.active_mut()?;
        active.long_open = active.long_open.checked_sub(1).expect("a begun operation owns this terminal");
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Tell the host one concrete transcript turn with activation-wide spend.
    #[expect(clippy::too_many_arguments, reason = "turn and its host envelope have independent names")]
    pub fn send_turn(
        &mut self,
        number: u32,
        read: Option<Token>,
        spent: run::Spend,
        opens_window: bool,
        turn: &record::Turn,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() || number == 0 {
            return Err(Error::Order);
        }
        let body = encode_turn(turn, &self.transcript, &self.endpoints)?;
        let bytes = turn.owned_bytes().ok_or(Error::Window)?;
        self.state.active()?.turns.check(number, bytes)?;
        let frame = self.turn_frame(turn_carrier(number, read, spent, opens_window, body))?;
        self.publish_turn(number, bytes, token, frame, to_service, below)
    }

    /// Tell a whole archive, falling back to the same ordinary turn if display does not fit.
    #[expect(clippy::too_many_arguments, reason = "the optional archive uses the ordinary turn's envelope and outputs")]
    pub fn send_archive_turn(
        &mut self,
        number: u32,
        read: Option<Token>,
        spent: run::Spend,
        opens_window: bool,
        turn: &mut record::Turn,
        display: Option<record::TurnDisplay>,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if self.state.admitted()
            && number != 0
            && let Some(mut display) = display
            && display.exchange(turn)
        {
            let carrier = turn_carrier(number, read, spent, opens_window, Box::default());
            let rich = self.display_frame(&carrier, turn);
            assert!(display.exchange(turn), "restore the ordinary source after the archival attempt");
            if let Some(rich) = rich {
                return self.publish_turn(number, rich.bytes, token, rich.frame, to_service, below);
            }
        }
        self.send_turn(number, read, spent, opens_window, turn, token, to_service, below)
    }

    fn publish_turn(
        &mut self,
        number: u32,
        body_bytes: u64,
        token: Token,
        frame: Frame,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        self.state.turns_mut()?.keep(number, body_bytes)?;
        self.state.active_mut()?.answered_turn = false;
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    // Only one candidate is encoded at a time. The ordinary envelopes stay in
    // the already priced handoff, not in a second turn or queued frame.
    fn display_frame(&self, carrier: &smith_channel::Turn, turn: &record::Turn) -> Option<DisplayFrame> {
        let bytes = turn.owned_bytes()?;
        self.state.active().ok()?.turns.check(carrier.number, bytes).ok()?;
        let body = encode_turn_within(turn, self.bodies.turn_body, &self.transcript, &self.endpoints)?;
        let frame = self.turn_frame(smith_channel::Turn { body, ..*carrier }).ok()?;
        if !self.machine.takes_frame(&frame) {
            return None;
        }
        Some(DisplayFrame { frame, bytes })
    }

    fn turn_frame(&self, carrier: smith_channel::Turn) -> Result<Frame, Error> {
        match carrier.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        match smith_channel::frame(smith_channel::Body::Turn(carrier)) {
            Ok(frame) => Ok(frame),
            Err(problem) => Err(Error::Frame(problem)),
        }
    }

    /// Tell the host a turn part, consuming the same credit as a turn.
    pub fn send_part(
        &mut self,
        number: u32,
        turn: u32,
        part: &record::Part,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let active = self.state.active()?;
        if !self.state.admitted()
            || !active.tell_parts
            || active.turns.next() != Some(turn)
            || (part.kind == record::PartKind::Result && !active.answered_turn)
        {
            return Err(Error::Order);
        }
        let body = encode_part(&part.body, &self.transcript, &self.endpoints)?;
        let bytes = part.body.owned_bytes().ok_or(Error::Window)?;
        let kind = channel::part_kind_to_record(&part.kind);
        let value = smith_channel::Part { number, turn, thread: part.thread, call: part.call, kind, body };
        if let Err(error) = value.measure(&self.bodies) {
            return Err(Error::ChannelBody(error));
        }
        let frame = match smith_channel::frame(smith_channel::Body::Part(value)) {
            Ok(frame) => frame,
            Err(error) => return Err(Error::Frame(error)),
        };
        let active = self.state.active_mut()?;
        active.turns.keep_part(number, bytes)?;
        if part.thread == 0 && part.kind == record::PartKind::Answer {
            active.answered_turn = true;
        }
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Whether one largest authoritative frame can enter the bounded channel.
    /// The service checks before taking a request; facts keep this same byte reserve.
    #[must_use]
    pub fn takes(&self) -> bool {
        let room = self.machine.room();
        room.frames > 0 && room.bytes >= self.fact_reserve_bytes
    }

    /// Whether this activation can tell its preparation report ahead of the next request.
    #[must_use]
    pub fn takes_guides(&self) -> bool {
        self.state.admitted() && !self.ended() && self.takes()
    }

    /// Project the preparation report using authoritative room; counts are best effort.
    pub fn send_fact(
        &mut self,
        fact: &smith_domain::Fact,
        started: Time,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<bool, Error> {
        let elapsed = fact.emitted().saturating_since(started);
        match facts::project(fact) {
            Some(facts::Projection::Count { kind, count }) => {
                self.offer_fact(kind, elapsed, count, token, to_service, below)
            }
            Some(facts::Projection::Guides(record)) => {
                if !self.takes_guides() {
                    return Ok(false);
                }
                if let Err(problem) = record.measure(&self.bodies) {
                    return Err(Error::ChannelBody(problem));
                }
                let frame = match smith_channel::frame(smith_channel::Body::Guides(record)) {
                    Ok(value) => value,
                    Err(problem) => return Err(Error::Frame(problem)),
                };
                self.machine.down(Request::Send { token, frame }, &mut self.events, below);
                self.drain(to_service, below);
                self.fire(to_service, below);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Count text observed from the LLM without putting its bytes on the host channel.
    pub fn send_text_arrived(
        &mut self,
        elapsed: Duration,
        count: u64,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<bool, Error> {
        self.offer_fact(smith_channel::FactKind::TextArrived, elapsed, count, token, to_service, below)
    }

    /// Projectable observations omitted outside admission or for lack of output room.
    #[must_use]
    pub fn lost_facts(&self) -> u64 {
        self.lost_facts
    }

    /// Whether one text piece fits without spending authoritative or fact room.
    #[must_use]
    pub fn takes_live(&self, kind: crate::PieceKind<'_>, bytes: u32) -> bool {
        if !self.state.admitted() || self.ended() {
            return false;
        }
        let Ok(active) = self.state.active() else { return false };
        let Some(ask) = &active.live else {
            return false;
        };
        let asked = match kind {
            crate::PieceKind::Text => ask.text,
            crate::PieceKind::Input { .. } => ask.input,
        };
        if !asked {
            return false;
        }
        let Some(frame) = crate::live::frame_bytes(&self.bodies, bytes) else {
            return false;
        };
        let Some(fact) = smith_channel::Fact::encoded_bound(&self.bodies) else {
            return false;
        };
        let needed = u64::from(self.fact_reserve_bytes).checked_add(fact);
        let needed = match needed {
            Some(n) => n.checked_add(8),
            None => None,
        };
        let needed = match needed {
            Some(n) => n.checked_add(u64::from(frame)),
            None => None,
        };
        let Some(needed) = needed else {
            return false;
        };
        let room = self.machine.room();
        u64::from(room.frames) > u64::from(self.fact_reserve_frames).saturating_add(1)
            && u64::from(room.bytes) >= needed
    }

    /// Send a piece, counting its bytes when admission, order or room prevents it.
    pub fn send_live(
        &mut self,
        piece: crate::Piece<'_>,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<bool, Error> {
        let length = skein_lib::len_u64(piece.bytes.len());
        if self.state.next_turn() != Some(piece.turn)
            || !self.takes_live(piece.kind, u32::try_from(length).unwrap_or(u32::MAX))
            || to_service.room() < crate::limits::EDGE_ROOM.to_domain
            || below.room() < crate::limits::EDGE_ROOM.below
        {
            self.lose_live(length);
            return Ok(false);
        }
        let frame = crate::live::frame(piece, &self.bodies)?;
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(true)
    }

    /// Count bytes dropped above the channel boundary.
    pub fn lose_live(&mut self, bytes: u64) {
        self.lost_live_bytes = self.lost_live_bytes.saturating_add(bytes);
    }

    /// Live bytes omitted from the host channel.
    #[must_use]
    pub fn lost_live_bytes(&self) -> u64 {
        self.lost_live_bytes
    }

    /// Read a retained credential only below the domain when preparing its LLM call.
    #[must_use]
    pub fn grant_value(&self, name: smith_domain::GrantName) -> Option<&crate::GrantValue> {
        self.credentials.value(name.account, name.generation)
    }

    fn offer_fact(
        &mut self,
        kind: smith_channel::FactKind,
        elapsed: Duration,
        count: u64,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<bool, Error> {
        if !self.state.admitted()
            || self.ended()
            || to_service.room() < crate::limits::EDGE_ROOM.to_domain
            || below.room() < crate::limits::EDGE_ROOM.below
        {
            self.lost_facts = self.lost_facts.saturating_add(1);
            return Ok(false);
        }
        let record = smith_channel::Fact { kind, elapsed, count };
        match record.measure(&self.bodies) {
            Ok(_) => (),
            Err(problem) => return Err(Error::ChannelBody(problem)),
        }
        let frame = match smith_channel::frame(smith_channel::Body::Fact(record)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        let room = self.machine.room();
        let reserve = match crate::live::frame_bytes(&self.bodies, self.bodies.live_bytes) {
            Some(live) => match self.fact_reserve_bytes.checked_add(live) {
                Some(n) => n.checked_add(frame.wire_len()),
                None => None,
            },
            None => None,
        };
        let bytes_fit = match reserve {
            Some(needed) => room.bytes >= needed,
            None => false,
        };
        if u64::from(room.frames) <= u64::from(self.fact_reserve_frames).saturating_add(1) || !bytes_fit {
            self.lost_facts = self.lost_facts.saturating_add(1);
            return Ok(false);
        }
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(true)
    }

    /// Relay one declared host tool under its durable name and live attempt.
    #[expect(clippy::too_many_arguments, reason = "the typed channel boundary carries each domain value")]
    pub fn send_host_call(
        &mut self,
        now: Time,
        name: run::CallName,
        relay: run::RelayName,
        tool: Box<[u8]>,
        effect: run::HostEffect,
        input: run::HostInput,
        deadline: Time,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let frame = calls::host_call(name, tool, effect, input, deadline.saturating_since(now), &self.bodies)?;
        self.send_relay(name, relay, frame, false, token, to_service, below)
    }

    /// Relay the typed read for one sub-agent model.
    #[expect(clippy::too_many_arguments, reason = "the typed channel boundary carries each domain value")]
    pub fn send_model_call(
        &mut self,
        now: Time,
        name: run::CallName,
        relay: run::RelayName,
        model: Box<[u8]>,
        deadline: Time,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let frame = calls::model_call(name, model, deadline.saturating_since(now), &self.bodies)?;
        self.send_relay(name, relay, frame, true, token, to_service, below)
    }

    #[expect(clippy::too_many_arguments, reason = "the frame, routing fields and queues belong to this send")]
    fn send_relay(
        &mut self,
        name: run::CallName,
        relay: run::RelayName,
        frame: Frame,
        model: bool,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let key = CallKey::from_domain(name);
        if self.calls.contains_key(&key) || self.calls.len() >= self.calls.capacity() {
            return Err(Error::Calls);
        }
        if self.calls.insert(key, CallRoute::Host { relay, send: token, withdrawn: false, model }).is_err() {
            return Err(Error::Calls);
        }
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Relay one checked delivery after its run and workspace effects settled.
    #[expect(clippy::too_many_arguments, reason = "the typed channel boundary carries each domain value")]
    pub fn send_delivery(
        &mut self,
        now: Time,
        name: run::CallName,
        owner: Token,
        change: run::outcome::Change,
        deadline: Time,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let frame = calls::delivery_call(name, change, deadline.saturating_since(now), &self.bodies)?;
        self.relay_delivery(name, owner, token, frame, to_service, below)
    }

    /// Relay one unchecked save after its run and workspace effects settled.
    #[expect(clippy::too_many_arguments, reason = "the typed channel boundary carries each domain value")]
    pub fn send_save(
        &mut self,
        now: Time,
        name: run::CallName,
        owner: Token,
        deadline: Time,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        let frame = calls::save_call(name, deadline.saturating_since(now), &self.bodies)?;
        self.relay_delivery(name, owner, token, frame, to_service, below)
    }

    fn relay_delivery(
        &mut self,
        name: run::CallName,
        owner: Token,
        token: Token,
        frame: Frame,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let key = CallKey::from_domain(name);
        if self.calls.contains_key(&key) || self.calls.len() >= self.calls.capacity() {
            return Err(Error::Calls);
        }
        if self.calls.insert(key, CallRoute::Delivery { owner, send: token }).is_err() {
            return Err(Error::Calls);
        }
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Ask the host to settle a live tool relay; its eventual answer remains owed.
    pub fn send_withdraw(
        &mut self,
        relay: run::RelayName,
        token: Token,
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<(), Error> {
        if !self.state.admitted() {
            return Err(Error::Order);
        }
        let mut found = None;
        for (key, route) in &self.calls {
            match route {
                CallRoute::Host { relay: held, .. } if *held == relay => found = Some(*key),
                CallRoute::Host { .. } | CallRoute::Delivery { .. } => {}
            }
        }
        let key = found.ok_or(Error::Calls)?;
        let frame = calls::withdraw(key.domain(), &self.bodies)?;
        match self.calls.get_mut(&key).expect("withdraw names a retained call") {
            CallRoute::Host { withdrawn, .. } if !*withdrawn => {
                *withdrawn = true;
                self.withdrawn = self.withdrawn.checked_add(1).expect("bounded withdrawn routes");
            }
            CallRoute::Host { .. } | CallRoute::Delivery { .. } => {}
        }
        self.machine.down(Request::Send { token, frame }, &mut self.events, below);
        self.drain(to_service, below);
        self.fire(to_service, below);
        Ok(())
    }

    /// Whether the channel can take application records.
    #[must_use]
    pub fn opened(&self) -> bool {
        self.state.opened()
    }

    fn refuse_rules(&mut self, below: &mut Queue<Lower>) {
        self.machine.down(
            Request::Refuse { reason: RULES, text: Box::from(*b"invalid Start") },
            &mut self.events,
            below,
        );
    }

    fn stash_initial_grants(&mut self, start: &smith_channel::Start) -> Result<(), Error> {
        for grant in &start.grants {
            self.credentials.keep(grant.account, grant.generation, crate::GrantValue::from_wire(&grant.value)?)?;
        }
        Ok(())
    }
}

fn invalid_answer(limits: &smith_channel::Limits, invalid: smith_channel::InvalidStart) -> Option<Frame> {
    let reason = smith_channel::InvalidStartValue { value: invalid };
    let refused = smith_channel::Refused { reason: smith_channel::StartRefusal::Invalid(reason) };
    let record = smith_channel::Answer {
        turns: 0,
        spent: 0,
        last_read: None,
        result: smith_channel::RunResult::Refused(refused),
        cut_short: skein_lib::List::with_capacity(0),
        parked_budget: None,
    };
    record.measure(limits).ok()?;
    let frame = smith_channel::frame(smith_channel::Body::Answer(record)).ok()?;
    Some(frame)
}
