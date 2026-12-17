//! Both real channel components, with scripted roots and seeded stream cuts.
use jig_domain_host as host;
use jig_domain_link::Form;
use jig_protocol_engine_workers as engine;
use jig_protocol_worker_link::{Component, Credential, Event, GrantValue, Limits, Request, Scheme};
use jig_protocol_worker_wire::Part;
use jig_worker_link_world::fixtures;
use skein_channel::{Lower, LowerEvent};
use skein_lib::{Duration, Intake, Queue, Rng, Secret, Time, Token, stream};
use std::collections::{BTreeSet, VecDeque};

#[path = "layouts.rs"]
pub mod layouts;

// Kept here so the real engine stays a dev-dependency of the world.
mod net {
    use super::{Intake, Lower, LowerEvent, Rng, Token, VecDeque, layouts, stream};
    pub struct Pipe {
        ends: [End; 2],
        pub frames: [Vec<u16>; 2],
        pub assignment_bytes: Vec<u32>,
        closed: [bool; 2],
    }
    struct End {
        intake: Intake,
        bytes: VecDeque<u8>,
        read: stream::Read,
        right: Option<Token>,
        events: VecDeque<LowerEvent>,
        ended: bool,
        grants: Option<usize>,
        cap: Option<u32>,
        asked: u32,
        chunk: u32,
    }
    impl End {
        fn new(chunk: u32) -> Self {
            Self {
                intake: Intake::with_capacity(chunk),
                bytes: VecDeque::new(),
                read: stream::Read::Nothing,
                right: None,
                events: VecDeque::new(),
                ended: false,
                grants: None,
                cap: None,
                asked: 0,
                chunk,
            }
        }
        fn tick(&mut self, rng: &mut Rng) -> Option<LowerEvent> {
            if let Some(event) = self.events.pop_front() {
                return Some(event);
            }
            if self.cap.is_none_or(|cap| self.asked <= cap)
                && self.grants != Some(0)
                && let Some(right) = self.right.take()
            {
                if let Some(grants) = &mut self.grants {
                    *grants -= 1;
                }
                return Some(LowerEvent::Write(stream::OutputUp::Settled {
                    right,
                    outcome: stream::OutputOutcome::Granted,
                }));
            }
            while !self.bytes.is_empty() && self.intake.room() > 0 {
                let count = usize::try_from(rng.between(1, u64::from(self.chunk)))
                    .expect("small cut")
                    .min(self.bytes.len())
                    .min(skein_lib::length::usize_of(self.intake.room()));
                let cut: Vec<_> = self.bytes.drain(..count).collect();
                self.intake.append(&cut).expect("checked room");
            }
            if let Some(bytes) = self.intake.meet(self.read) {
                self.read = stream::Read::Nothing;
                return Some(LowerEvent::Read(stream::Up::Bytes(bytes)));
            }
            if self.ended && self.read != stream::Read::Nothing {
                self.read = stream::Read::Nothing;
                self.ended = false;
                return Some(LowerEvent::Read(stream::Up::End));
            }
            None
        }
    }
    impl Pipe {
        pub fn new(chunk: u32) -> Self {
            Self {
                ends: [End::new(chunk), End::new(chunk)],
                frames: [Vec::new(), Vec::new()],
                assignment_bytes: Vec::new(),
                closed: [false; 2],
            }
        }
        pub fn lower(&mut self, side: usize, lower: Lower, mut shim: Option<&mut layouts::Shim>) {
            let end = &mut self.ends[side];
            match lower {
                Lower::Read(stream::Down::Demand { read, room }) => {
                    assert_eq!(room, 0);
                    end.read = read;
                }
                Lower::Read(stream::Down::Finish) => self.ends[1 - side].ended = true,
                Lower::Read(stream::Down::Send(_)) | Lower::FinishWrite => panic!("independent output"),
                Lower::Write(write) => match write {
                    stream::OutputDown::Room { right, bytes } => {
                        end.asked = bytes;
                        assert!(end.right.replace(right).is_none());
                    }
                    stream::OutputDown::Cancel { right } => {
                        assert_eq!(end.right.take(), Some(right));
                        end.events.push_back(LowerEvent::Write(stream::OutputUp::Settled {
                            right,
                            outcome: stream::OutputOutcome::Cancelled,
                        }));
                    }
                    stream::OutputDown::Release { .. } => {}
                    stream::OutputDown::Send { bytes, .. } => {
                        let mut kind = skein_channel::parse_header(&bytes[..8]).expect("frame").kind;
                        if side == 0
                            && let Some(shim) = shim.as_deref_mut()
                        {
                            let frame = shim.up(kind, &bytes[8..]);
                            kind = frame.kind();
                            self.ends[1].bytes.extend(frame.bytes());
                        } else if side == 1
                            && let Some(shim) = shim
                        {
                            let frame = shim.down(kind, &bytes[8..]);
                            self.ends[0].bytes.extend(frame.bytes());
                        } else {
                            if side == 1 && kind == jig_protocol_worker_wire::Kind::Assignment.number() {
                                self.assignment_bytes.push(u32::try_from(bytes.len()).expect("frame length"));
                            }
                            self.ends[1 - side].bytes.extend(bytes);
                        }
                        self.frames[side].push(kind);
                    }
                },
            }
        }
        pub fn tick(&mut self, side: usize, rng: &mut Rng) -> Option<LowerEvent> {
            if self.closed[side] { None } else { self.ends[side].tick(rng) }
        }
        pub fn cap(&mut self, side: usize, room: u32) {
            self.ends[side].cap = Some(room);
        }
        pub fn grants(&mut self, side: usize, frames: Option<usize>) {
            self.ends[side].grants = frames;
        }
        pub fn waiting(&self, side: usize) -> bool {
            self.ends[side].right.is_some()
        }
        pub fn close(&mut self, side: usize) -> bool {
            if self.closed[side] {
                return false;
            }
            self.closed[side] = true;
            self.ends[1 - side].ended = true;
            true
        }
        pub fn gone(&self) -> bool {
            self.closed.iter().all(|closed| *closed)
        }
    }
}

pub struct Joined {
    engine: engine::Component,
    worker: Component,
    pipe: Option<net::Pipe>,
    pub engine_root: Vec<engine::Request>,
    pub engine_ended: Vec<engine::Request>,
    pub engine_openings: Vec<engine::Request>,
    pub worker_root: Vec<Request>,
    pub values: Vec<Request>,
    pub worker_order: Vec<&'static str>,
    pub frames: Vec<Vec<u16>>,
    engine_out: Queue<engine::Request>,
    worker_out: Queue<Request>,
    now: Time,
    rng: Rng,
    connection: Token,
    next: u64,
    channel: Option<Token>,
    chunk: u32,
    engine_room: Option<u32>,
    retained_turn: bool,
    acknowledge: bool,
    committed: BTreeSet<(Token, Token, u32)>,
    pub dials: Vec<Time>,
    shim: Option<layouts::Shim>,
    hello_stop_bound: Option<Duration>,
}
impl Joined {
    #[must_use]
    pub fn new(limits: &Limits, seed: u64) -> Self {
        Self::with_credential(limits, seed, fixtures::credential())
    }
    #[must_use]
    pub fn with_credential(limits: &Limits, seed: u64, credential: Credential) -> Self {
        Self::with_options(limits, seed, credential, None, None, None)
    }
    #[must_use]
    pub fn with_engine_room(limits: &Limits, seed: u64, room: u32) -> Self {
        Self::with_options(limits, seed, fixtures::credential(), Some(room), None, None)
    }
    #[must_use]
    pub fn with_limits(limits: &Limits, engine: engine::Limits, seed: u64) -> Self {
        Self::with_options(limits, seed, fixtures::credential(), Some(engine.room), Some(engine), None)
    }
    pub fn with_layouts(limits: &Limits, seed: u64, profile: layouts::Profile) -> Self {
        Self::with_options(limits, seed, fixtures::credential(), None, None, Some(profile))
    }
    pub fn next_turn_worker_only(&mut self) {
        self.shim.as_mut().expect("derived worker layout").next_turn_worker_only();
    }
    #[must_use]
    pub fn worker_records(&self) -> Vec<u16> {
        self.pipe.as_ref().expect("live pipe").frames[0].iter().copied().filter(|kind| *kind >= 0x0100).collect()
    }
    #[must_use]
    pub fn engine_records(&self) -> Vec<u16> {
        self.pipe.as_ref().expect("live pipe").frames[1].iter().copied().filter(|kind| *kind >= 0x0100).collect()
    }
    fn with_options(
        limits: &Limits,
        seed: u64,
        mut credential: Credential,
        engine_room: Option<u32>,
        engine: Option<engine::Limits>,
        profile: Option<layouts::Profile>,
    ) -> Self {
        let engine_limits = engine.unwrap_or(engine::Limits {
            sizes: limits.sizes,
            names: 1,
            workers: 1,
            opening: 1,
            chunk: limits.chunk,
            room: engine_room.unwrap_or(u32::MAX),
            handshake: limits.handshake,
            hello: limits.handshake,
            ping: limits.ping,
            silence: limits.silence,
            stall: limits.stall,
        });
        let workers = Box::new([engine::Worker {
            number: 1,
            places: 4,
            withdrawn: false,
            name: fixtures::WORKER_A.into(),
            digest: Some(skein_lib::sha256::digest(fixtures::SECRET_A)),
        }]);
        let worker_schema = fixtures::schema_for_sizes(&limits.sizes);
        let engine_schema = if engine_limits.sizes == limits.sizes {
            worker_schema.clone()
        } else {
            fixtures::schema_for_sizes(&engine_limits.sizes)
        };
        let (worker_wires, application, shim) = match profile {
            Some(layouts::Profile::Written) => {
                credential.application = layouts::written_application(false);
                (fixtures::spoken(), layouts::written_application(true), None)
            }
            Some(profile) => {
                credential.application = layouts::application(Some(profile));
                let codec = jig_protocol_worker_wire::sizes::limits(&limits.sizes).expect("worker fixture sizes");
                (layouts::worker_wires(profile), layouts::application(None), Some(layouts::Shim::new(profile, &codec)))
            }
            None => (fixtures::spoken(), jig_protocol_worker_wire::Application::opaque(fixtures::application()), None),
        };
        Self {
            engine: engine::Component::with_schema(
                &engine_limits,
                workers,
                fixtures::spoken(),
                application,
                engine_schema,
                &[],
            )
            .expect("engine limits"),
            worker: Component::with_schema(limits, worker_wires, credential, seed, worker_schema)
                .expect("worker limits"),
            pipe: None,
            engine_root: Vec::new(),
            engine_ended: Vec::new(),
            engine_openings: Vec::new(),
            worker_root: Vec::new(),
            values: Vec::new(),
            worker_order: Vec::new(),
            frames: Vec::new(),
            engine_out: Queue::uncapped(),
            worker_out: Queue::uncapped(),
            now: Time::ZERO,
            rng: Rng::new(seed),
            connection: Token::new(0),
            next: 1,
            channel: None,
            chunk: limits.chunk,
            engine_room,
            retained_turn: false,
            acknowledge: true,
            committed: BTreeSet::new(),
            dials: Vec::new(),
            shim,
            hello_stop_bound: None,
        }
    }
    pub fn run(&mut self) {
        for _ in 0..10_000 {
            if let Some(request) = self.worker_out.pop() {
                self.route_worker(request);
                continue;
            }
            if let Some(request) = self.engine_out.pop() {
                self.route_engine(request);
                continue;
            }
            if let Some(pipe) = &mut self.pipe {
                if let Some(event) = pipe.tick(0, &mut self.rng) {
                    self.worker_event(Event::Lower { connection: self.connection, event });
                    continue;
                }
                if let Some(event) = pipe.tick(1, &mut self.rng) {
                    self.engine_event(engine::Event::Lower { connection: self.connection, event });
                    continue;
                }
            }
            if self.worker.next_deadline().is_some_and(|at| at <= self.now) {
                self.worker.fire(self.now, &mut self.worker_out);
                continue;
            }
            if self.engine.next_deadline().is_some_and(|at| at <= self.now) {
                self.engine.fire(self.now, &mut self.engine_out);
                continue;
            }
            return;
        }
        panic!("joined world settles");
    }
    fn worker_event(&mut self, event: Event) {
        self.worker.down(self.now, event, &mut self.worker_out);
    }
    pub fn engine_event(&mut self, event: engine::Event) {
        self.engine.down(self.now, event, &mut self.engine_out);
    }
    pub fn set_hello_stop_bound(&mut self, bound: Duration) {
        self.hello_stop_bound = Some(bound);
    }
    pub fn figures(&mut self, figures: jig_protocol_worker_wire::Figures) {
        self.engine_event(engine::Event::Figures { figures });
    }
    pub fn worker_up(&mut self, up: host::LinkUp, parts: Box<[Part]>) {
        if let host::LinkUp::Turn { run, attempt, turn } = &up {
            assert_eq!((*run, *attempt), (fixtures::RUN_SEVEN, fixtures::ATTEMPT_TWO));
            assert!(turn.turn > 0);
            self.retained_turn = true;
        }
        self.worker_event(Event::Up { up, parts });
    }
    pub fn cancel_relay(&mut self, run: Token, attempt: Token, call: Box<[u8]>) {
        self.worker_event(Event::CancelRelay { run, attempt, call });
    }
    pub fn engine_down(&mut self, down: host::LinkDown, parts: Box<[Part]>, values: Box<[Option<engine::GrantValue>]>) {
        self.engine_event(engine::Event::Down { channel: self.channel.expect("admitted hello"), down, parts, values });
    }
    fn route_worker(&mut self, request: Request) {
        match request {
            Request::Dial => {
                assert!(self.pipe.is_none());
                self.connection = Token::new(self.next);
                self.next += 1;
                self.dials.push(self.now);
                self.pipe = Some(net::Pipe::new(self.chunk));
                if let Some(room) = self.engine_room {
                    self.pipe.as_mut().expect("new pipe").cap(0, room);
                    self.pipe.as_mut().expect("new pipe").cap(1, room);
                }
                self.engine_event(engine::Event::Accepted { connection: self.connection, in_process: false });
                self.worker_event(Event::Dialled { connection: self.connection });
            }
            Request::Lower { connection, lower } => self.lower(0, connection, lower),
            Request::Close { connection } | Request::Abort { connection } => self.close(0, connection),
            Request::Ready => {
                let mut hello = fixtures::hello();
                if let Some(bound) = self.hello_stop_bound {
                    hello.stop_bound = bound;
                }
                self.worker_event(Event::Hello { hello });
                if self.retained_turn {
                    self.worker_event(Event::Up { up: fixtures::turn(), parts: Box::new([]) });
                }
                self.worker_root.push(request);
            }
            Request::Resend { run, attempt, turn } => {
                assert_eq!((run, attempt, turn), (fixtures::RUN_SEVEN, fixtures::ATTEMPT_TWO, 1));
                if self.retained_turn {
                    self.worker_event(Event::Up { up: fixtures::turn(), parts: Box::new([]) });
                }
                self.worker_root.push(request);
            }
            Request::Down { ref down, .. } => {
                if matches!(down, host::LinkDown::TurnKept { .. } | host::LinkDown::Acknowledge { .. }) {
                    self.retained_turn = false;
                }
                self.worker_order.push("down");
                self.worker_root.push(request);
            }
            Request::Value { .. } => {
                self.worker_order.push("value");
                self.values.push(request);
            }
            Request::ResendOutput { .. }
            | Request::ResendPart { .. }
            | Request::Figures { .. }
            | Request::RelayCancelled { .. }
            | Request::Lost
            | Request::Restarting { .. }
            | Request::GracePassed
            | Request::Closed
            | Request::Refused { .. }
            | Request::Fact { .. } => {
                self.worker_root.push(request);
            }
        }
    }
    fn route_engine(&mut self, request: engine::Request) {
        match request {
            engine::Request::Convert => {
                let answer = match self.engine.converting() {
                    Some(waiting) => {
                        let mut out = skein_lib::Buffer::with_capacity(waiting.bound);
                        assert_eq!(waiting.wire, layouts::WRITTEN_WIRE);
                        jig_test_layouts::written::convert(
                            waiting.mode,
                            &waiting.from,
                            &waiting.to,
                            waiting.value,
                            &mut out,
                        )
                        .map(|()| out.to_boxed())
                    }
                    None => Ok(Box::default()),
                };
                self.engine.converted(self.now, answer, &mut self.engine_out);
            }
            engine::Request::Take { connection } => assert_eq!(connection, self.connection),
            engine::Request::Lower { connection, lower } => self.lower(1, connection, lower),
            engine::Request::Close { connection }
            | engine::Request::Abort { connection }
            | engine::Request::TurnAway { connection } => self.close(1, connection),
            engine::Request::Hello { channel, .. } => {
                self.channel = Some(channel);
                self.engine_root.push(request);
            }
            engine::Request::Up { channel, ref up, .. } => {
                let down = match up {
                    host::LinkUp::Turn { run, attempt, turn } => {
                        self.committed.insert((*run, *attempt, turn.turn));
                        Some(host::LinkDown::TurnKept { run: *run, attempt: *attempt, turn: turn.turn })
                    }
                    host::LinkUp::Call { run, attempt, call, .. } => Some(host::LinkDown::Relayed {
                        run: *run,
                        attempt: *attempt,
                        call: call.clone(),
                        answer: host::Relayed::Answer { error: false, text: b"answer".as_slice().into() },
                    }),
                    host::LinkUp::Answer { run, attempt, .. } => {
                        Some(host::LinkDown::Acknowledge { run: *run, attempt: *attempt })
                    }
                    host::LinkUp::Ask { .. }
                    | host::LinkUp::Part { .. }
                    | host::LinkUp::Output { .. }
                    | host::LinkUp::Piece { .. }
                    | host::LinkUp::Background { .. }
                    | host::LinkUp::Activity { .. }
                    | host::LinkUp::Unauthorized { .. }
                    | host::LinkUp::Usage { .. }
                    | host::LinkUp::Limited { .. }
                    | host::LinkUp::UsageRead { .. }
                    | host::LinkUp::ListRead { .. }
                    // jig/docs/design/domain/engine/fleet.md, A paused worker leaves placement too.
                    | host::LinkUp::Paused { .. }
                    | host::LinkUp::Draining
                    | host::LinkUp::Logins { .. }
                    | host::LinkUp::SignedOut { .. }
                    | host::LinkUp::JobAnswer { .. }
                    | host::LinkUp::Guides { .. }
                    | host::LinkUp::Model { .. }
                    | host::LinkUp::AccountRefused { .. } => None,
                };
                self.engine_root.push(request);
                if self.acknowledge
                    && let Some(down) = down
                {
                    self.engine_event(engine::Event::Down { channel, down, parts: Box::new([]), values: Box::new([]) });
                }
            }
            engine::Request::Ended { .. } => self.engine_ended.push(request),
            engine::Request::FiguresTaken { .. } | engine::Request::Opened { .. } | engine::Request::Refused { .. } => {
                self.engine_openings.push(request);
            }
            engine::Request::Unpaused { .. }
            | engine::Request::Told { .. }
            | engine::Request::Unsent { .. }
            | engine::Request::Unread { .. }
            | engine::Request::Lost { .. }
            | engine::Request::Closed => {
                self.engine_root.push(request);
            }
        }
    }
    fn lower(&mut self, side: usize, connection: Token, lower: Lower) {
        assert_eq!(connection, self.connection);
        if let Some(pipe) = &mut self.pipe {
            pipe.lower(side, lower, self.shim.as_mut());
        }
    }
    fn close(&mut self, side: usize, connection: Token) {
        assert_eq!(connection, self.connection);
        let Some(pipe) = &mut self.pipe else { return };
        let closed = pipe.close(side);
        if pipe.gone() {
            self.archive();
        }
        if closed {
            if side == 0 {
                self.worker_event(Event::Gone { connection });
            } else {
                self.engine_event(engine::Event::Gone { connection });
            }
        }
    }
    fn archive(&mut self) {
        let pipe = self.pipe.take().expect("live pipe");
        self.frames.push(pipe.frames[0].clone());
        self.channel = None;
    }
    pub fn cut(&mut self) {
        self.archive();
        self.worker_event(Event::Gone { connection: self.connection });
        self.engine_event(engine::Event::Gone { connection: self.connection });
        self.run();
    }
    pub fn advance(&mut self, duration: Duration) {
        let end = self.now.saturating_add(duration);
        loop {
            let next = [self.worker.next_deadline(), self.engine.next_deadline()].into_iter().flatten().min();
            let Some(at) = next.filter(|at| *at <= end) else { break };
            self.now = self.now.max(at);
            self.run();
        }
        self.now = end;
    }
    /// Limit each side's next write grants, one grant per frame.
    pub fn grants(&mut self, worker: Option<usize>, engine: Option<usize>) {
        let pipe = self.pipe.as_mut().expect("live pipe");
        pipe.grants(0, worker);
        pipe.grants(1, engine);
    }
    #[must_use]
    pub fn waiting(&self) -> [bool; 2] {
        let pipe = self.pipe.as_ref().expect("live pipe");
        [pipe.waiting(0), pipe.waiting(1)]
    }
    #[must_use]
    pub fn ping_counts(&self) -> [usize; 2] {
        let pipe = self.pipe.as_ref().expect("live pipe");
        pipe.frames.each_ref().map(|frames| frames.iter().filter(|kind| **kind == 5).count())
    }
    #[must_use]
    pub fn assignment_bytes(&self) -> &[u32] {
        &self.pipe.as_ref().expect("live pipe").assignment_bytes
    }
    pub fn acknowledge(&mut self, enabled: bool) {
        self.acknowledge = enabled;
    }
    #[must_use]
    pub fn engine_turns(&self) -> Vec<u32> {
        self.committed.iter().map(|(_, _, turn)| *turn).collect()
    }
    pub fn channel(&self) -> Token {
        self.channel.expect("admitted hello")
    }
    #[must_use]
    pub fn engine_channels(&self) -> Vec<Token> {
        self.engine_root
            .iter()
            .filter_map(|request| match request {
                engine::Request::Hello { channel, .. } => Some(*channel),
                engine::Request::Convert
                | engine::Request::Take { .. }
                | engine::Request::TurnAway { .. }
                | engine::Request::Lower { .. }
                | engine::Request::Close { .. }
                | engine::Request::Abort { .. }
                | engine::Request::Up { .. }
                | engine::Request::FiguresTaken { .. }
                | engine::Request::Unpaused { .. }
                | engine::Request::Told { .. }
                | engine::Request::Opened { .. }
                | engine::Request::Refused { .. }
                | engine::Request::Unsent { .. }
                | engine::Request::Unread { .. }
                | engine::Request::Ended { .. }
                | engine::Request::Lost { .. }
                | engine::Request::Closed => None,
            })
            .collect()
    }
    #[must_use]
    pub fn frames(&self) -> Vec<Vec<u16>> {
        self.frames.iter().cloned().chain(self.pipe.iter().map(|pipe| pipe.frames[0].clone())).collect()
    }
    pub fn finish(&mut self) {
        self.worker_event(Event::Stop);
        self.engine_event(engine::Event::Close);
        self.run();
        assert!(self.pipe.is_none());
        assert_eq!(self.worker.next_deadline(), None);
        assert_eq!(self.engine.next_deadline(), None);
        assert!(self.worker_root.iter().any(|r| matches!(r, Request::Closed)));
        assert!(self.engine_root.iter().any(|r| matches!(r, engine::Request::Closed)));
    }
}
#[must_use]
pub fn credential(scheme: engine::Scheme) -> engine::GrantValue {
    engine::GrantValue::Credential { scheme, token: Secret::new(fixtures::TOKEN_ONE.into()) }
}
#[must_use]
pub fn application() -> engine::GrantValue {
    engine::GrantValue::Application { secret: Secret::new(fixtures::TOKEN_TWO.into()) }
}
#[must_use]
pub fn values() -> Box<[Option<engine::GrantValue>]> {
    Box::new([Some(credential(engine::Scheme::Bearer)), Some(application())])
}
/// The form a value is lent as.
#[must_use]
pub fn form(value: &engine::GrantValue) -> Form {
    match value {
        engine::GrantValue::Credential { scheme, .. } => Form::Credential(match scheme {
            engine::Scheme::Bearer => jig_domain_link::Scheme::Bearer,
            engine::Scheme::Key => jig_domain_link::Scheme::Key,
        }),
        engine::GrantValue::Application { .. } => Form::Application,
        engine::GrantValue::Program { name } => Form::Program(*name),
    }
}
/// A value's arm and its bytes, so the engine's value and the layer's
/// compare across their vocabularies.
#[must_use]
pub fn sent(value: &engine::GrantValue) -> (&'static str, Vec<u8>, Vec<u8>) {
    match value {
        engine::GrantValue::Credential { scheme: engine::Scheme::Bearer, token } => {
            ("bearer", token.expose().into(), vec![])
        }
        engine::GrantValue::Credential { scheme: engine::Scheme::Key, token } => ("key", token.expose().into(), vec![]),
        engine::GrantValue::Application { secret } => ("application", secret.expose().into(), vec![]),
        engine::GrantValue::Program { name } => ("program", name.as_bytes().into(), vec![]),
    }
}
#[must_use]
pub fn received(value: &GrantValue) -> (&'static str, Vec<u8>, Vec<u8>) {
    match value {
        GrantValue::Credential { scheme: Scheme::Bearer, token } => ("bearer", token.expose().into(), vec![]),
        GrantValue::Credential { scheme: Scheme::Key, token } => ("key", token.expose().into(), vec![]),
        GrantValue::Application { secret } => ("application", secret.expose().into(), vec![]),
    }
}
