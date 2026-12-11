//! Both ends of the output-page exchange, with a scripted core and secrets peer.
use super::fixtures;
use crate as engine;
use jig_client_domain::{Readable, Readout, contract as c};
use jig_client_protocol_link as link;
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core_vocabulary::{OutputProcess, OutputRecord, engine::party, reads};
use jig_domain_link as host;
use skein_lib::{Duration, Env, List, Queue, Reader, Secret, Time, Token, Wall, Writer};

const TASK: u64 = 7;
const ATTEMPT: u64 = 2;
const PROCESS: u32 = 1;
const STARTED: Wall = Wall::from_nanos(1_000_001_000_000);
const LABEL: &[u8] = b"hook `close`";

fn chunk(at: u64, bytes: &[u8], stdout: u32, stderr: u32) -> (OutputRecord, c::OutputRecord) {
    (
        OutputRecord {
            attempt: ATTEMPT,
            process: PROCESS,
            at,
            part: host::OutputPart::Chunk(host::OutputChunk {
                bytes: bytes.into(),
                runs: Box::new([
                    host::OutputRun { pipe: host::OutputPipe::Stdout, length: stdout },
                    host::OutputRun { pipe: host::OutputPipe::Stderr, length: stderr },
                ]),
            }),
        },
        c::OutputRecord {
            at,
            part: c::OutputPart::Chunk(c::OutputChunk {
                bytes: bytes.into(),
                runs: List::from_boxed(Box::new([
                    c::OutputRun { pipe: c::OutputPipe::Stdout, length: stdout },
                    c::OutputRun { pipe: c::OutputPipe::Stderr, length: stderr },
                ])),
            }),
        },
    )
}

#[test]
fn a_whole_output_page_crosses_both_translations_past_the_clients_display_rows() {
    let limits = fixtures::client_limits();
    assert!(limits.client().rows < 3);
    let mut client = link::Link::new(&limits).expect("client link");
    open_client(&mut client, limits.client().heartbeat);
    let read = Token::new(29);
    let what = c::Read::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, from: c::OutputFrom::Start };
    let mut out = Queue::uncapped();
    client.step(Time::ZERO, link::Event::Read { read, what: Readable::Jig(what) }, &mut out);
    client.settle(&mut out);
    let Some(link::Request::Exchange { exchange, message: link::Message::Read(body), .. }) = out.pop() else {
        panic!("client read exchange");
    };
    let after = reads::Cursor::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, at: 140 };
    let (first, first_expected) = chunk(0, b"a\xff!", 1, 2);
    let (second, second_expected) = chunk(3, b"b?", 1, 1);
    let answer = reads::Answer::Output(Box::new(reads::OutputPage {
        process: OutputProcess {
            attempt: ATTEMPT,
            process: PROCESS,
            label: "hook `close`".into(),
            started: 1_000_001,
            length: 5,
            gaps: 0,
            end: None,
        },
        records: List::from_boxed(Box::new([
            OutputRecord {
                attempt: ATTEMPT,
                process: PROCESS,
                at: 0,
                part: host::OutputPart::Begin(host::OutputBegin { label: LABEL.into(), started: STARTED }),
            },
            first,
            second,
        ])),
        before: None,
        after,
    }));
    let message = answer_read(body, answer);
    client.step(Time::ZERO, link::Event::Reply { exchange, message }, &mut out);
    client.settle(&mut out);
    let mut terminal = None;
    for request in &out {
        if let link::Request::Read { read: token, result } = request
            && *token == read
        {
            assert!(terminal.replace(result).is_none(), "one terminal for the read");
        }
    }
    let Some(Readout::Jig(c::ReadResult::Value(c::ReadValue::Output(page)))) = terminal else {
        panic!("expected a whole output page, got {terminal:?}");
    };
    assert_eq!(
        page.records.as_slice(),
        &[
            c::OutputRecord {
                at: 0,
                part: c::OutputPart::Begin(c::OutputBegin {
                    label: c::Text::new(LABEL.into(), 256).expect("bounded label"),
                    started: STARTED,
                })
            },
            first_expected,
            second_expected,
        ]
    );
    assert_eq!(page.before, None);
    let held =
        engine::cursor_v2::Held::decode(&engine::cursor_v2::CEILINGS, &mut Reader::new(page.after.value.bytes()))
            .expect("the link preserved the engine cursor");
    assert_eq!(held.layout, engine::cursor_v2::LAYOUT);
    assert_eq!(
        held.form,
        engine::cursor_v2::Form::Owner(engine::cursor_v2::Owner {
            cursor: engine::cursor_v2::Cursor::Output(engine::cursor_v2::OutputCursor {
                task: TASK,
                attempt: ATTEMPT,
                process: PROCESS,
                at: 140
            }),
        })
    );
}

fn open_client(client: &mut link::Link, heartbeat: Duration) {
    let hello = w::Hello {
        stream: [7; 16],
        served: List::from_boxed(Box::new([w::Served { owner: w::Owner::Jig, first: w::VERSION, last: w::VERSION }])),
        heartbeat,
    };
    let bytes = jig_client_test_records::opened(hello, jig_client_test_records::frame_record())
        .encode(&w::CEILINGS)
        .expect("opened record");
    let mut out = Queue::uncapped();
    client.step(Time::ZERO, link::Event::OpenStream, &mut out);
    client.settle(&mut out);
    client.step(Time::ZERO, link::Event::Streamed { message: link::Streamed::Record(bytes) }, &mut out);
    client.settle(&mut out);
}

fn engine_setup() -> (Env<engine::Limits>, engine::Settings) {
    let env = Env {
        now: Time::ZERO,
        wall: Wall::EPOCH,
        limits: engine::Limits {
            public: engine::PublicLimits::OFF,
            streams: 2,
            watches_per_stream: 4,
            queued_bytes: 65_536,
            identity_bytes: 64,
            families: 1,
            providers: 0,
            mints: 2,
            provider_codes: 16,
            provider_tokens: 64,
            exchanges: 4,
            exchanges_per_client: 2,
            reads_per_client: 32,
            openings_per_client: 31,
            message_bytes: 131_328,
            wire: w::Limits { owned_record: 4096, ..w::CEILINGS },
            link_span: Duration::from_secs(300),
            sign_in_lifetime: Duration::from_secs(86_400),
            sign_ins: 8,
        },
    };
    let settings = engine::Settings {
        private: engine::Private::none(),
        provider: None,
        addresses: Box::new([]),
        deployment_provider: 2,
        link: None,
        first_link: engine::FirstLink::Drawn,
        link_secret: None,
        local_secret: None,
        approval: false,
        heartbeat: Duration::from_secs(5),
        rows: 4,
        served: List::from_boxed(Box::new([engine::Served { family: None, version: w::VERSION, layout: w::LAYOUT }])),
        providers: List::with_capacity(0),
        seed: Secret::new(Box::new([7; 32])),
        stream: 31,
        models: Box::new([]),
        key_bytes: 7934,
        redirect_bytes: 4096,
        moved_bytes: 70_000,
        public: List::with_capacity(0),
        public_bounds: w::PublicIndexBounds { goals: 0, ended: 0, lines: 0, depth: 0, projects: 0 },
    };
    (env, settings)
}

fn answer_read(body: Box<[u8]>, answer: reads::Answer) -> Box<[u8]> {
    let (env, settings) = engine_setup();
    let mut out = Queue::with_capacity(8);
    let mut engine = engine::Component::new(settings, &env, &mut out).expect("engine clients component");
    let Some(engine::Request::Secrets(engine::SecretsRequest::Get { owner: engine::SecretOwner::PublicNames })) =
        out.pop()
    else {
        panic!("the component asks for its public names at startup");
    };
    let socket = Token::new(1);
    let sign_in = 1_u64;
    let mut synthetic = Writer::new(40);
    synthetic.put(&sign_in.to_be_bytes()).expect("sign-in number");
    synthetic.put(&[7; 32]).expect("fixture bytes");
    let credential = Secret::new(synthetic.finish());
    let digest = Secret::new(Box::new(skein_lib::sha256::digest(credential.expose())));
    engine.down(
        &env,
        engine::Event::Transport(engine::FromTransport::Exchange {
            exchange: socket,
            via: engine::Via::Listener,
            source: None,
            browser: false,
            credential: Some(credential),
            message: engine::Message::Read(body),
        }),
        &mut out,
    );
    let Some(engine::Request::Secrets(engine::SecretsRequest::Get { owner })) = out.pop() else {
        panic!("the read checks the sign-in");
    };
    assert_eq!(owner, engine::SecretOwner::SignIn(sign_in));
    engine.down(
        &env,
        engine::Event::Secrets(engine::SecretsAnswer::Got {
            owner,
            value: Some(engine::Kept { digest, expires: Wall::from_nanos(u64::MAX) }),
        }),
        &mut out,
    );
    assert!(engine.up(&env, &mut out));
    let Some(engine::Request::Party(request)) = out.pop() else { panic!("read reaches the core") };
    let party::In::Read { reader: reads::Reader::Party { reply, sign_in: signed }, read } = *request else {
        panic!("core read");
    };
    assert_eq!(signed, sign_in);
    assert_eq!(
        read,
        reads::Read::Output { task: TASK, attempt: ATTEMPT, process: PROCESS, from: reads::OutputFrom::Start }
    );
    engine.down(&env, engine::Event::Read { reply, answer }, &mut out);
    assert!(engine.up(&env, &mut out));
    let Some(engine::Request::Transport(engine::ToTransport::Reply { exchange, reply: engine::Reply::Record(bytes) })) =
        out.pop()
    else {
        panic!("engine encoded its read answer");
    };
    assert_eq!(exchange, socket);
    bytes
}
