use crate::{Component, Limits, Worker};
use alloc::boxed::Box;
use jig_domain_link::{Form, Grant, Scheme};
use jig_protocol_worker_wire::Record;
use skein_lib::sha256::digest;
use skein_lib::{Duration, Secret, Writer};
pub const WORKER_A: &[u8] = b"worker-a";
pub const WORKER_B: &[u8] = b"worker-b";
pub const SECRET_A: &[u8] = b"secret-a";
pub const SECRET_B: &[u8] = b"secret-b";
pub const APPLICATION_VERSION: u32 = 3;
pub(super) const APPLICATION_TEXT: &str = "family test-worker-wire 3\nrecord Test { value: u32 note: u8 = 0 }\n";
pub fn application() -> skein_lib::List<jig_protocol_worker_wire::Spoken> {
    use jig_protocol_worker_wire::Spoken;
    let text = APPLICATION_TEXT;
    let layout = skein_codec::schema::parse(text.as_bytes()).expect("test wire").fingerprints().family().digest();
    skein_lib::List::from_boxed(Box::new([Spoken { name: "test-worker-wire", version: 3, layout, text }]))
}

pub fn statement(version: u32) -> skein_lib::List<jig_protocol_worker_wire::Wire> {
    use jig_protocol_worker_wire as wire;
    let mut wires = skein_lib::List::with_capacity(wire::CEILINGS.credential_wires);
    for spoken in wire::spoken(&[]).iter().chain(&application()) {
        let (layout, text) = if spoken.name == "test-worker-wire" && version != APPLICATION_VERSION {
            ([0; 32], b"not a schema".as_slice())
        } else {
            (spoken.layout, spoken.text.as_bytes())
        };
        wires.push(wire::Wire { name: spoken.name.as_bytes().into(), layout, text: text.into() }).expect("wire slot");
    }
    wires
}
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
    names: 3,
    workers: 2,
    opening: 1,
    chunk: 64,
    room: u32::MAX,
    handshake: Duration::from_secs(1),
    hello: Duration::from_secs(1),
    ping: Duration::from_secs(5),
    silence: Duration::from_secs(15),
    stall: Duration::from_secs(30),
};
pub fn workers() -> Box<[Worker]> {
    Box::new([
        Worker { number: 1, name: Box::from(WORKER_A), places: 4, digest: Some(digest(SECRET_A)), withdrawn: false },
        Worker { number: 2, name: Box::from(WORKER_B), places: 4, digest: Some(digest(SECRET_B)), withdrawn: false },
    ])
}
pub fn component() -> Component {
    Component::new(
        &LIMITS,
        workers(),
        jig_protocol_worker_wire::spoken(&[]),
        jig_protocol_worker_wire::Application::opaque(application()),
        &[],
    )
    .expect("small component")
}
pub fn credential(name: &[u8], secret: &[u8], version: u32) -> Box<[u8]> {
    credential_with(name, secret, statement(version))
}
pub fn credential_with(
    name: &[u8],
    secret: &[u8],
    wires: skein_lib::List<jig_protocol_worker_wire::Wire>,
) -> Box<[u8]> {
    let value = jig_protocol_worker_wire::Credential {
        opening: jig_protocol_worker_wire::Opening::Link,
        name: Box::from(name),
        secret: Secret::new(Box::from(secret)),
        wires,
        output: LIMITS.room,
    };
    let mut writer = Writer::new(skein_lib::length::usize_of(
        value.measure(&jig_protocol_worker_wire::CEILINGS).expect("record within limits"),
    ));
    value.write(&jig_protocol_worker_wire::CEILINGS, &mut writer).expect("measured credential");
    writer.finish()
}

pub fn hello_record() -> jig_protocol_worker_wire::Hello {
    use jig_protocol_worker_wire as wire;
    use skein_lib::List;
    let mut models = List::with_capacity(1);
    models.push(wire::EndpointBound { endpoint: 1, window: 8192, output: 1024 }).expect("one model");
    let bounds = wire::Bounds {
        program_endpoints: List::with_capacity(0),
        endpoints: models,
        turns: 8,
        spend: 100,
        time: Duration::from_secs(60),
        waiting: Duration::from_secs(10),
        checks: Duration::from_secs(2),
        message_bytes: 16,
        inbox: 1,
        unacknowledged: 1,
        reply_bytes: None,
    };
    let mut hosting = List::with_capacity(1);
    hosting.push(wire::Hosting { task: 7, attempt: 2, phase: wire::Phase::Waiting }).expect("one hosted run");
    let mut workstreams = List::with_capacity(1);
    workstreams.push(9).expect("one workstream");
    wire::Hello {
        fresh: false,
        application: Box::new([]),
        slots: 1,
        stop_bound: Duration::from_secs(20),
        workstreams,
        hosting,
        bounds,
        jobs: List::with_capacity(0),
    }
}

pub fn turn_record() -> jig_protocol_worker_wire::Turn {
    use jig_protocol_worker_wire as wire;
    let refused = refused_messages();
    wire::Turn {
        task: 7,
        attempt: 2,
        number: 3,
        spent: 29,
        read: Some(9),
        refused,
        opens_window: true,
        body: Box::from(b"opaque-turn".as_slice()),
    }
}
pub fn answer_record() -> jig_protocol_worker_wire::Answer {
    use jig_protocol_worker_wire as wire;
    let work = wire::Work { left: Some(Box::from(b"left".as_slice())), saved: Some(Box::from(b"saved".as_slice())) };
    let ended = wire::Ended { outcome: Box::from(b"opaque-result".as_slice()), work };
    let refused = refused_messages();
    wire::Answer {
        bound: None,
        cut: skein_lib::List::with_capacity(0),
        task: 7,
        attempt: 2,
        turns: 3,
        spent: 31,
        read: Some(9),
        refused,
        ending: wire::Ending::Ended(ended),
    }
}
pub fn call_record() -> jig_protocol_worker_wire::Call {
    use jig_protocol_worker_wire as wire;
    wire::Call {
        task: 7,
        attempt: 2,
        name: Box::from([0, 2, 7]),
        tool: Box::from(b"read".as_slice()),
        writes: false,
        input: Box::from(b"input".as_slice()),
        deadline: Duration::from_secs(4),
        contract: 1,
    }
}
pub fn fact_record() -> jig_protocol_worker_wire::Fact {
    use jig_protocol_worker_wire as wire;
    let count = wire::Count { kind: wire::CountKind::LlmStarted, elapsed: Duration::from_secs(2), value: 3 };
    wire::Fact { task: 7, attempt: 2, value: wire::FactValue::Count(count) }
}
pub fn unauthorized_record() -> jig_protocol_worker_wire::Unauthorized {
    use jig_protocol_worker_wire as wire;
    wire::Unauthorized { task: 7, attempt: 2, account: 1, generation: 4 }
}
pub fn limited_record(reset: Option<Duration>) -> jig_protocol_worker_wire::Limited {
    use jig_protocol_worker_wire as wire;
    wire::Limited { task: 7, attempt: 2, account: 1, reset }
}
pub fn account_refused_record() -> jig_protocol_worker_wire::AccountRefused {
    use jig_protocol_worker_wire as wire;

    wire::AccountRefused {
        task: 7,
        attempt: 2,
        account: 1,
        code: Box::from(b"forbidden".as_slice()),
        reason: Box::from(b"suspended".as_slice()),
    }
}
/// The fixture answer, failed on its run with `failure`.
pub fn answer_failed_on(failure: jig_protocol_worker_wire::RunFailure) -> jig_protocol_worker_wire::Answer {
    use jig_protocol_worker_wire as wire;
    let mut fields = answer_record();
    let wire::Ending::Ended(ended) = fields.ending else {
        panic!("the fixture ended");
    };
    let run = wire::RunFailureValue { value: failure };
    let failed = wire::Failed {
        model: None,
        failure: wire::Failure::Run(run),
        detail: Box::from(b"detail".as_slice()),
        work: ended.work,
    };
    fields.ending = wire::Ending::Failed(failed);
    fields
}
pub fn limited_account(reset: Option<Duration>) -> jig_protocol_worker_wire::RunFailure {
    use jig_protocol_worker_wire as wire;
    let limited = wire::LimitedAccount { account: 1, reset };
    wire::RunFailure::Limited(limited)
}
pub fn refused_account() -> jig_protocol_worker_wire::RunFailure {
    use jig_protocol_worker_wire as wire;
    let refused = wire::RefusedAccount { account: 1 };
    wire::RunFailure::Refused(refused)
}

fn refused_messages() -> skein_lib::List<jig_protocol_worker_wire::Refused> {
    use jig_protocol_worker_wire as wire;
    let mut refused = skein_lib::List::with_capacity(1);
    refused.push(wire::Refused { name: 8, reason: wire::MessageRefusal::Full }).expect("one refusal");
    refused
}

pub fn answer_with_resource() -> jig_protocol_worker_wire::Answer {
    use jig_protocol_worker_wire as wire;
    let mut fields = answer_record();
    let wire::Ending::Ended(ended) = fields.ending else {
        panic!("the fixture ended");
    };
    let resource = wire::Resource { resource: Some(Box::from(b"resource".as_slice())) };
    let preparation = wire::PreparationValue { value: wire::Preparation::Permanent(resource) };
    let failed = wire::Failed {
        model: None,
        failure: wire::Failure::Unprepared(preparation),
        detail: Box::from(b"detail".as_slice()),
        work: ended.work,
    };
    fields.ending = wire::Ending::Failed(failed);
    fields
}

pub const TOKEN_ONE: &[u8] = b"TOKEN_ONE";
pub const TOKEN_TWO: &[u8] = b"TOKEN_TWO";
pub const IDENTITY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
pub fn grant(form: Form) -> Grant {
    Grant { form, account: 1, generation: 4, valid: Duration::from_secs(30) }
}
pub fn values() -> Box<[Option<crate::GrantValue>]> {
    Box::new([
        Some(credential_value(crate::Scheme::Bearer)),
        Some(crate::GrantValue::Application { secret: Secret::new(Box::from(TOKEN_TWO)) }),
    ])
}
pub fn credential_value(scheme: crate::Scheme) -> crate::GrantValue {
    crate::GrantValue::Credential { scheme, token: Secret::new(Box::from(TOKEN_ONE)) }
}
pub fn parts() -> Box<[jig_protocol_worker_wire::Part]> {
    Box::new([jig_protocol_worker_wire::Part {
        token: skein_lib::Token::new(500),
        bytes: Box::from(b"items".as_slice()),
    }])
}
pub fn assignment() -> jig_domain_host::Assignment {
    use jig_domain_host as host;
    use skein_lib::Token;
    host::Assignment {
        parts: Box::new([]),
        tell_parts: false,
        assignment: host::RunAssignment {
            run: Token::new(7),
            attempt: Token::new(2),
            identity: IDENTITY,
            workspace: Some(host::Workspace { workstream: 9, items: Token::new(500) }),
            save: true,
            live: jig_domain_host::LiveAsk::NONE,
            charter: Box::from(b"charter".as_slice()),
            grants: Box::new([grant(Form::Credential(Scheme::Bearer)), grant(Form::Application)]),
        },
        turns: Box::new([Box::from([0, 127]), Box::from([255, 1, 2])]),
        answered: Box::new([host::AnsweredCall {
            name: Box::from([0, 2, 7]),
            tool: Box::from(b"read".as_slice()),
            answer: host::SettledAnswer::Host { error: true, body: Box::from(b"answer".as_slice()) },
        }]),
        messages: Box::new([host::StartMessage {
            name: Token::new(8),
            sender: Box::from(b"sender".as_slice()),
            words: Box::from(b"message".as_slice()),
            finish_requested: true,
        }]),
    }
}
pub fn assignment_down(channel: skein_lib::Token) -> crate::Event {
    crate::Event::Down {
        channel,
        down: jig_domain_host::LinkDown::Assign { assignment: assignment() },
        parts: parts(),
        values: values(),
    }
}
