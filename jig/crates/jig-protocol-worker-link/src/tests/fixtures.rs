use crate::{Credential, Limits};
use jig_domain_link::{Bounds, EndpointBound, Hello, Hosting, Phase};
use jig_protocol_worker_wire::Record;
use skein_lib::{Duration, Secret};
pub const WORKER_A: &[u8] = b"worker-a";
pub const SECRET_A: &[u8] = b"secret-a";
pub fn application() -> List<wire::Spoken> {
    let mut wires = List::with_capacity(1);
    let text = "family test-worker-wire 3\nrecord Test { value: u32 }\n";
    let layout = skein_codec::schema::parse(text.as_bytes()).expect("test wire").fingerprints().family().digest();
    wires.push(wire::Spoken { name: "test-worker-wire", version: 3, layout, text }).expect("application wire");
    wires
}
pub const SEED_ONE: u64 = 1;
pub const SIZES: jig_protocol_worker_wire::sizes::Sizes = jig_protocol_worker_wire::sizes::Sizes {
    output_chunk: 32,
    output_room: 1_000,
    application_ask: 64,
    application_answer: 64,
    program_sources: 2,
    piece: 16,
    charter: 16,
    transcript: 16,
    turn: 16,
    message: 16,
    sender: 16,
    call_name: 16,
    tool_name: 16,
    call_input: 16,
    model_record: 437,
    model_refusal: 256,
    answer: 16,
    result: 16,
    detail: 16,
    grant: 16,
    name: 16,
    secret: 16,

    items: 16,
    left: 16,
    saved: 16,
    evidence: 16,
    resource: 16,
    slots: 1,
    calls: 1,
    turns: 1,
    inbox: 1,
    answered: 1,
    models: 1,
    workstreams: 1,
    accounts: 1,
    credentials: 1,
    facts: 390,
};

pub const LIMITS: Limits = Limits {
    sizes: SIZES,
    chunk: 64,
    room: u32::MAX,
    handshake: Duration::from_secs(1),
    ping: Duration::from_secs(5),
    silence: Duration::from_secs(15),
    stall: Duration::from_secs(30),
    backoff: Duration::from_millis(100),
    ceiling: Duration::from_millis(1600),
    proved: Duration::from_secs(2),
    grace: Duration::from_secs(10),
    busy: Duration::from_millis(200),
};
pub fn credential() -> Credential {
    Credential {
        opening: jig_protocol_worker_wire::Opening::Link,
        name: WORKER_A.into(),
        secret: Secret::new(SECRET_A.into()),
        application: jig_protocol_worker_wire::Application::opaque(application()),
    }
}

use jig_domain_host as host;
use jig_protocol_worker_wire::{self as wire, Part};
use skein_lib::{List, Token, Writer};
pub const TOKEN_ONE: &[u8] = b"access";
pub const RUN_SEVEN: Token = Token::new(7);
pub const ATTEMPT_TWO: Token = Token::new(2);
pub fn codec() -> wire::v22::Limits {
    wire::sizes::limits(&SIZES).expect("small codec limits")
}
pub fn hello() -> Hello {
    Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        jobs: Box::default(),
        slots: 1,
        stop_bound: Duration::from_secs(1),
        workstreams: Box::new([3]),
        hosting: Box::new([Hosting { run: RUN_SEVEN, attempt: ATTEMPT_TWO, phase: Phase::Active }]),
        bounds: Bounds {
            program_endpoints: Box::new([]),
            endpoints: Box::new([EndpointBound { endpoint: 1, window: 16, output: 8 }]),
            turns: 1,
            spend: 10,
            time: Duration::from_secs(60),
            waiting: Duration::from_secs(5),
            checks: Duration::from_secs(10),
            message_bytes: 16,
            inbox: 1,
            unacknowledged: 1,
            reply_bytes: None,
        },
    }
}
pub fn turn() -> host::LinkUp {
    host::LinkUp::Turn {
        run: RUN_SEVEN,
        attempt: ATTEMPT_TWO,
        turn: host::Turn {
            opens_window: true,
            refused: Box::new([host::Refused { name: Token::new(4), reason: host::MessageRefusal::Full }]),
            turn: 1,
            spent: 3,
            read: Some(Token::new(5)),
            body: b"turn".as_slice().into(),
        },
    }
}
pub fn answer() -> host::LinkUp {
    host::LinkUp::Answer {
        run: RUN_SEVEN,
        attempt: ATTEMPT_TWO,
        answer: host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: Some(Token::new(5)),
            refused: Box::new([]),
            turns: 1,
            spent: 3,
            ending: host::Ending::Ended {
                outcome: b"result".as_slice().into(),
                work: host::Work { left: Some(Token::new(10)), saved: Some(Token::new(11)) },
            },
        },
    }
}
pub fn work_parts() -> Box<[Part]> {
    Box::new([
        Part { token: Token::new(10), bytes: b"left".as_slice().into() },
        Part { token: Token::new(11), bytes: b"saved".as_slice().into() },
    ])
}
pub fn credential_value(scheme: wire::Scheme) -> wire::GrantValue {
    let parts = wire::CredentialValue { scheme, bytes: Secret::new(TOKEN_ONE.into()) };
    wire::GrantValue::Credential(parts)
}
pub fn application_value() -> wire::GrantValue {
    let parts = wire::ApplicationValue { secret: Secret::new(TOKEN_ONE.into()) };
    wire::GrantValue::Application(parts)
}
pub fn grant_record(value: wire::GrantValue) -> wire::Grant {
    wire::Grant { number: 1, generation: 3, valid: Duration::from_secs(60), value }
}
pub fn assignment_record(transcript: Box<[u8]>) -> wire::Assignment {
    let workspace = wire::Workspace { workstream: 3, items: b"items".as_slice().into() };
    let mut messages = List::with_capacity(1);
    messages
        .push(wire::Message {
            name: 5,
            sender: b"sender".as_slice().into(),
            words: b"words".as_slice().into(),
            finish_requested: false,
        })
        .expect("room");
    let mut grants = List::with_capacity(2);
    grants.push(grant_record(credential_value(wire::Scheme::Bearer))).expect("room");
    grants.push(grant_record(application_value())).expect("room");
    let mut answered = List::with_capacity(1);
    let answer = wire::HostAnswer { error: false, body: b"answer".as_slice().into() };
    answered
        .push(wire::AnsweredCall {
            name: b"call".as_slice().into(),
            tool: b"tool".as_slice().into(),
            answer: wire::SettledAnswer::Host(answer),
        })
        .expect("room");
    wire::Assignment {
        parts: Box::new([]),
        task: 7,
        attempt: 2,
        identity: [9; 16],
        workspace: Some(workspace),
        save: true,
        live: wire::LiveAsk { text: false, reasoning: false, input: false },
        charter: b"charter".as_slice().into(),
        transcript,
        answered,
        messages,
        grants,
    }
}
pub fn window() -> Box<[u8]> {
    let mut writer = Writer::new(16);
    skein_codec::piece::write(&mut writer, b"one!").expect("first turn");
    skein_codec::piece::write(&mut writer, b"two!").expect("second turn");
    writer.finish()
}

fn writer(measured: u32) -> Writer {
    Writer::new(skein_lib::length::usize_of(measured))
}

pub fn assignment_bytes(record: &wire::Assignment) -> Box<[u8]> {
    let mut bytes = writer(record.measure(&wire::CEILINGS).expect("record within limits"));
    record.write(&wire::CEILINGS, &mut bytes).expect("measured assignment");
    bytes.finish()
}

pub fn granted_bytes(record: &wire::Granted) -> Box<[u8]> {
    let mut bytes = writer(record.measure(&wire::CEILINGS).expect("record within limits"));
    record.write(&wire::CEILINGS, &mut bytes).expect("measured granted");
    bytes.finish()
}

pub fn inbound_bytes(record: &wire::Inbound) -> Box<[u8]> {
    let mut bytes = writer(record.measure(&wire::CEILINGS).expect("record within limits"));
    record.write(&wire::CEILINGS, &mut bytes).expect("measured inbound");
    bytes.finish()
}
