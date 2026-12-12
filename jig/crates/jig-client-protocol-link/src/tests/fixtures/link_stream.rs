use super::*;
use skein_lib::List;
pub const WATCH: Token = Token::new(41);
pub const HEARTBEAT: Duration = Duration::from_nanos(100);
pub const STREAM: [u8; 16] = [7; 16];
pub fn application_subject() -> Watchable {
    Watchable::Jig(c::Subject::Task { task: 7 })
}
pub fn family_subject() -> Watchable {
    Watchable::Family {
        scope: jig_client_domain::contract::Scope::Project(1),
        window: jig_client_domain::contract::Window { rows: 3, after: None },
        record: family_read(),
    }
}
pub fn hello_event(heartbeat: Duration) -> Box<[u8]> {
    event_bytes(&w::StreamEvent::Opened(opened(heartbeat)))
}
pub fn opened(heartbeat: Duration) -> w::Opened {
    let mut served = List::with_capacity(2);
    served
        .push(w::Served {
            owner: w::Owner::Jig,
            first: jig_client_protocol_wire::VERSION,
            last: jig_client_protocol_wire::VERSION,
        })
        .unwrap();
    served.push(w::Served { owner: w::Owner::Family(w::Family { number: 19 }), first: 23, last: 23 }).unwrap();
    let hello = w::Hello { stream: STREAM, served, heartbeat };
    let w::StreamEvent::Opened(opened) = jig_client_test_records::opened_with_layouts(
        hello,
        frame_record(),
        &[jig_client_test_records::family_layout(OWNER.family, OWNER.layout)],
    ) else {
        unreachable!("Opened fixture");
    };
    opened
}
pub fn event_bytes(value: &w::StreamEvent) -> Box<[u8]> {
    let mut binary = Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut binary).unwrap();
    binary.finish()
}
pub fn family_delivery(name: u64) -> Box<[u8]> {
    let family = family_read();
    let owner = w::Owner::Family(w::Family { number: family.family });
    let document = w::Owned { owner, version: family.version, record: family.bytes };
    event_bytes(&w::StreamEvent::Delivery(w::Delivery { watch: name, document, digest: [0; 32] }))
}
pub fn ending(name: u64, why: w::WatchEnd) -> Box<[u8]> {
    event_bytes(&w::StreamEvent::Ended(w::WatchEnded { watch: name, why }))
}
pub fn open_answer(value: &w::OpenAnswer) -> Box<[u8]> {
    let mut writer = Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    writer.finish()
}
pub fn close_answer() -> Box<[u8]> {
    let value = w::CloseAnswer::Closed;
    let mut writer = Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    writer.finish()
}
pub fn past_two_heartbeats() -> Time {
    Time::from_nanos(201)
}
impl Harness {
    pub fn with_hello(limits: &Limits) -> Self {
        let mut harness = Self::new(limits);
        harness.open_with_hello();
        harness
    }
    pub fn open_with_hello(&mut self) {
        self.link.step(Time::ZERO, Event::OpenStream, &mut self.out);
        self.link.settle(&mut self.out);
        self.stream_record(&hello_event(HEARTBEAT));
        self.clear();
    }
    pub fn clear(&mut self) {
        self.out = Queue::uncapped();
    }
    pub fn open(&mut self, watch: Token, subject: Watchable) -> Token {
        self.link.step(Time::ZERO, Event::OpenStream, &mut self.out);
        self.link.step(Time::ZERO, Event::Open { watch, subject, holds: None }, &mut self.out);
        self.link.settle(&mut self.out);
        watch
    }
    pub fn streaming(subject: Watchable) -> Self {
        let mut harness = Self::new(&limits());
        harness.open(WATCH, subject);
        harness.stream_record(&hello_event(HEARTBEAT));
        harness
    }
    pub fn stream_at(&mut self, now: Time, bytes: &[u8]) {
        self.link.step(now, Event::Streamed { message: Streamed::Record(Box::from(bytes)) }, &mut self.out);
        self.link.settle(&mut self.out);
    }
    pub fn stream_record(&mut self, bytes: &[u8]) {
        self.stream_at(Time::ZERO, bytes);
    }
    pub fn advance(&mut self, now: Time) {
        self.link.fire(now, &mut self.out);
        self.link.settle(&mut self.out);
    }
    pub fn opening(&self) -> (Token, u64) {
        for request in &self.out {
            match request {
                Request::Exchange { exchange, message: Message::Watch(body), .. } => {
                    let record = w::Open::decode(limits().wire(), &mut Reader::new(body)).unwrap();
                    return (*exchange, record.watch);
                }
                Request::Exchange { .. }
                | Request::Answer { .. }
                | Request::NotWritten { .. }
                | Request::NotKept { .. }
                | Request::ReadAgain { .. }
                | Request::Read { .. }
                | Request::OpenStream { .. }
                | Request::CloseStream
                | Request::Watch { .. }
                | Request::FamilyDelivery { .. }
                | Request::Ended { .. }
                | Request::Hello { .. }
                | Request::Save { .. }
                | Request::Erase { .. }
                | Request::Kept { .. }
                | Request::Dropped
                | Request::Signing { .. }
                | Request::ServiceCredential { .. }
                | Request::AskedLink(_)
                | Request::Approval(_)
                | Request::Authorized(_)
                | Request::StreamsFull { .. }
                | Request::Fact { .. } => {}
            }
        }
        panic!("no opening")
    }
    pub fn ended(&self, watch: Token) -> Option<c::WatchEnd> {
        for request in &self.out {
            match request {
                Request::Ended { watch: token, end } if *token == watch => return Some(*end),
                Request::Exchange { .. }
                | Request::Answer { .. }
                | Request::NotWritten { .. }
                | Request::NotKept { .. }
                | Request::ReadAgain { .. }
                | Request::Read { .. }
                | Request::OpenStream { .. }
                | Request::CloseStream
                | Request::Watch { .. }
                | Request::FamilyDelivery { .. }
                | Request::Ended { .. }
                | Request::Hello { .. }
                | Request::Save { .. }
                | Request::Erase { .. }
                | Request::Kept { .. }
                | Request::Dropped
                | Request::Signing { .. }
                | Request::ServiceCredential { .. }
                | Request::AskedLink(_)
                | Request::Approval(_)
                | Request::Authorized(_)
                | Request::StreamsFull { .. }
                | Request::Fact { .. } => {}
            }
        }
        None
    }
    pub fn closed_count(&self) -> u32 {
        let mut count = 0_u32;
        for request in &self.out {
            match request {
                Request::Ended { watch, .. } if *watch != Token::new(0) => count = count.checked_add(1).unwrap(),
                Request::Ended { .. }
                | Request::Exchange { .. }
                | Request::Answer { .. }
                | Request::NotWritten { .. }
                | Request::NotKept { .. }
                | Request::ReadAgain { .. }
                | Request::Read { .. }
                | Request::OpenStream { .. }
                | Request::CloseStream
                | Request::Watch { .. }
                | Request::FamilyDelivery { .. }
                | Request::Hello { .. }
                | Request::Save { .. }
                | Request::Erase { .. }
                | Request::Kept { .. }
                | Request::Dropped
                | Request::Signing { .. }
                | Request::ServiceCredential { .. }
                | Request::AskedLink(_)
                | Request::Approval(_)
                | Request::Authorized(_)
                | Request::StreamsFull { .. }
                | Request::Fact { .. } => {}
            }
        }
        count
    }
    pub fn close(&mut self) -> Token {
        self.link.step(Time::ZERO, Event::Close { watch: WATCH }, &mut self.out);
        self.link.settle(&mut self.out);
        match self.out.iter().last().unwrap() {
            Request::Exchange { exchange, message: Message::Unwatch(_), .. } => *exchange,
            other @ (Request::Exchange { .. }
            | Request::Answer { .. }
            | Request::NotWritten { .. }
            | Request::NotKept { .. }
            | Request::ReadAgain { .. }
            | Request::Read { .. }
            | Request::OpenStream { .. }
            | Request::CloseStream
            | Request::Watch { .. }
            | Request::FamilyDelivery { .. }
            | Request::Ended { .. }
            | Request::Hello { .. }
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::Kept { .. }
            | Request::Dropped
            | Request::Signing { .. }
            | Request::ServiceCredential { .. }
            | Request::AskedLink(_)
            | Request::Approval(_)
            | Request::Authorized(_)
            | Request::StreamsFull { .. }
            | Request::Fact { .. }) => panic!("no close: {other:?}"),
        }
    }
    pub fn expected_family(&self) {
        assert!(self.has(&Request::FamilyDelivery { watch: WATCH, record: family_read(), digest: [0; 32] }));
    }
}
pub fn assert_run_subject(open: &w::Open) {
    let lim = *limits().wire();
    let subject = w::Subject::decode(&lim, &mut Reader::new(open.subject.record.as_ref())).unwrap();
    let turn = w::ProvisionalTurnName { attempt: 9, number: 2, retry: 3 };
    assert_eq!(subject, w::Subject::Run(w::SubjectRun { task: 7, turn: Some(turn), offset: 123 }));
}

pub const EXCHANGE_ROOM: u32 = 8;
pub const ORDINARY_ROOM: u32 = EXCHANGE_ROOM - 1; // One transport credit is reserved for an act.
impl Harness {
    pub fn admitted_stream() -> Self {
        let limits =
            Limits::new(jig_client_domain::Limits { reads: EXCHANGE_ROOM, ..*limits().client() }, EXCHANGE_ROOM)
                .unwrap();
        let mut harness = Self::new(&limits);
        harness.open(WATCH, application_subject());
        harness.stream_record(&hello_event(HEARTBEAT));
        let (exchange, _) = harness.opening();
        harness.answer(exchange, &open_answer(&w::OpenAnswer::Admitted));
        harness.clear();
        harness
    }
    pub fn fill_ordinary_credit(&mut self) -> Queue<Token> {
        let mut exchanges = Queue::uncapped();
        for _ in 0..ORDINARY_ROOM {
            self.link.step(
                Time::ZERO,
                Event::Read { read: Token::new(100), what: Readable::Jig(history_read()) },
                &mut self.out,
            );
            self.link.settle(&mut self.out);
            let Some(Request::Exchange { exchange, message: Message::Read(_), .. }) = self.out.pop() else {
                panic!("one read fills one exchange");
            };
            exchanges.push(exchange);
        }
        exchanges
    }
    pub fn assert_no_watch_exchange(&self) {
        for request in &self.out {
            if let Request::Exchange { message: Message::Watch(_) | Message::Unwatch(_), .. } = request {
                panic!("no watch exchange: {request:?}");
            }
        }
    }
    pub fn unwatching(&self) -> (Token, u64) {
        let mut found = None;
        for request in &self.out {
            if let Request::Exchange { exchange, message: Message::Unwatch(bytes), .. } = request {
                assert!(found.is_none(), "one closing exchange");
                let close = w::WatchClose::decode(limits().wire(), &mut Reader::new(bytes)).unwrap();
                assert_eq!((&close.stream), &STREAM);
                found = Some((*exchange, close.watch));
            }
        }
        found.expect("closing exchange")
    }
}

pub fn not_served() -> w::NotServed {
    let owner = w::Owner::Family(w::Family { number: OWNER.family });
    let mut served = List::with_capacity(1);
    // Even a range containing the client's version cannot override the refusal.
    served.push(w::Served { owner: owner.clone(), first: OWNER.version, last: OWNER.version }).unwrap();
    w::NotServed { owner, served }
}
