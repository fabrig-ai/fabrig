use jig_client::{
    Asker, Client, Event, Handle, Link, Message, Readable, Readout, Request, Streamed, Told, With, contract as c,
};
use jig_client_protocol_link::{Limits, translate};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core::{reads, settings as s};
use jig_protocol_config::{Directories, DocumentLimits, Engine};
use jig_protocol_engine_clients::translate as engine;
use skein_lib::{Duration, List, Queue, Reader, Secret, Time, Wall};
use temper_client_world::fixtures;

// A revision resetting 24 of stock's 48 charters, each with a retained 64 KiB
// of instructions. Each replaced value fits under 128 KiB; together they do not fit 1 MiB.
const CHARTERS: u32 = 24;
const INSTRUCTIONS: usize = 65_536;
const VALUE_BYTES: u64 = 131_072;
const REVISION: u32 = 25;
const MIB: usize = 1_048_576;

fn stock() -> Engine {
    const DOCUMENT: DocumentLimits = DocumentLimits { bytes: 1_048_576, tokens: 65_536, depth: 32 };
    let bytes = temper_config_shell::init_document(true);
    let document = jig_protocol_config::document(&bytes, &DOCUMENT).expect("init document");
    temper_service::startup::engine_with(
        &document,
        document.member(0, b"engine").expect("engine"),
        &Directories::working(),
        &temper_service::stock::Given::Stock,
    )
    .expect("stock engine")
}

fn letter(number: u32) -> u8 {
    b'a' + u8::try_from(number - 1).expect("24 charter letters")
}

fn encode_revision(stock: &Engine) -> Box<[u8]> {
    let items = (1..=CHARTERS)
        .map(|number| {
            let mut charter = stock.charters.first().expect("stock charter").clone();
            charter.number = number;
            charter.policy.instructions = vec![letter(number); INSTRUCTIONS].into_boxed_slice();
            s::RevisionItem {
                setting: s::Setting::Charter(number),
                edit: s::Edit::Reset,
                replaced: s::Replaced::Value(s::Value::Charter(Box::new(charter))),
            }
        })
        .collect();
    let source = reads::RevisionAnswer::Revision {
        revision: s::Revision {
            head: s::Head {
                number: REVISION,
                against: REVISION - 1,
                at: Wall::EPOCH,
                by: s::Decider::Party(fixtures::PARTY),
                proposal: None,
                moved: false,
            },
            items,
            applications: Box::new([]),
        },
        value_bytes: VALUE_BYTES,
    };
    let wire = &stock.limits.clients.wire;
    let value = engine::settings::revision(&source, &[], wire).expect("engine projects the revision");
    let bytes = w::ReadValue::Revision(w::ReadRevisionAnswer { value }).encode(wire).expect("engine encodes revision");
    assert!((3 * MIB / 2..3 * MIB / 2 + INSTRUCTIONS).contains(&bytes.len()), "document: {} bytes", bytes.len());
    bytes
}

fn check_revision(value: c::ReadValue) {
    let c::ReadValue::Revision(value) = value else { panic!("expected a revision") };
    let c::RevisionAnswer::Revision(revision) = *value else { panic!("revision was not retained") };
    assert_eq!(revision.head.number, REVISION);
    assert_eq!(revision.items.len(), CHARTERS);
    for (number, item) in (1..=CHARTERS).zip(&revision.items) {
        assert_eq!(item.setting, c::Setting::Charter(c::SettingNumber { number }));
        assert_eq!(item.edit, c::RevisionEdit::Reset);
        let c::RevisionReplaced::Value(value) = &item.replaced else {
            panic!("no replaced value for charter {number}")
        };
        let c::SettingValue::Charter(charter) = &value.value else { panic!("expected replaced charter {number}") };
        assert_eq!(charter.number, number);
        assert_eq!(charter.instructions.bytes().len(), INSTRUCTIONS);
        assert!(charter.instructions.bytes().iter().all(|&byte| byte == letter(number)));
    }
}

fn owned(record: Box<[u8]>) -> w::Owned {
    w::Owned { owner: w::Owner::Jig, version: w::VERSION, record }
}

#[test]
fn a_large_settings_revision_round_trips_at_each_shell_bound() {
    let stock = stock();
    let bytes = encode_revision(&stock);
    let size = bytes.len();
    let envelope = w::ReadAnswer::Value(owned(bytes)).encode(&stock.limits.clients.wire).expect("engine read answer");
    let mut failures = Vec::new();
    for (shell, preset) in [
        ("terminal", fixtures::terminal::limits().client),
        ("web", temper_client_shell_web::limits::client_for(false).client),
        ("web (small window)", temper_client_shell_web::limits::client_for(true).client),
        ("tools", temper_client_tools::limits::client().client),
    ] {
        let limits = Limits::new(preset.domain, preset.exchanges).expect("shell limits");
        match w::ReadAnswer::decode(limits.receiving(), &mut Reader::new(&envelope)) {
            Ok(w::ReadAnswer::Value(record)) => match translate::reads::value(&record.record, &limits) {
                Ok(value) => check_revision(value),
                Err(problem) => failures.push(format!("{shell}: revision conversion: {problem:?}")),
            },
            Ok(_) => panic!("{shell}: expected a read value"),
            Err(problem) => failures.push(format!("{shell}: read envelope: {problem:?}")),
        }
    }
    assert!(failures.is_empty(), "{size}-byte revision:\n{}", failures.join("\n"));
}

fn step(client: &mut Client, event: Event, out: &mut Queue<Request>) {
    client.step(Time::ZERO, Wall::EPOCH, event, out);
    client.settle(Time::ZERO, Wall::EPOCH, out);
}

#[test]
fn the_terminal_client_finishes_a_large_settings_revision_read_whole() {
    // There is no temper page issuing Read::Revision. Run the linked Client,
    // from Event::Read to Told::Page, with the terminal fixture's preset.
    let stock = stock();
    let wire = &stock.limits.clients.wire;
    let mut client = Client::new(&fixtures::terminal::limits().client, fixtures::SEED).expect("terminal client");
    let mut out = Queue::uncapped();
    step(&mut client, Event::Start { kept: List::with_capacity(0) }, &mut out);
    step(&mut client, Event::SignIn { with: With::Held(Secret::new(Box::new([7; 40]))) }, &mut out);
    let mut frame = jig_client_test_records::frame_record();
    frame.retention = Duration::from_secs(60);
    let opened = w::StreamEvent::Opened(w::Opened {
        hello: w::Hello {
            stream: [7; 16],
            served: List::from_boxed(Box::new([w::Served {
                owner: w::Owner::Jig,
                first: w::VERSION,
                last: w::VERSION,
            }])),
            heartbeat: Duration::from_millis(100),
        },
        layouts: jig_client_test_records::layouts(&[]),
        me: owned(w::DeliveryValue::Me(frame).encode(wire).expect("Me delivery")),
    });
    let message = Streamed::Record(opened.encode(wire).expect("stream opening"));
    step(&mut client, Event::Streamed { message }, &mut out);
    step(&mut client, Event::Stored, &mut out);
    assert_eq!(client.link().state, Link::Live);
    while out.pop().is_some() {}

    let handle = Handle { asker: Asker::JIG, number: 1 };
    let read = Readable::Jig(c::Read::Revision(c::ReadRevision { number: REVISION }));
    step(&mut client, Event::Read { handle, read }, &mut out);
    let Some(Request::Exchange { exchange, message: Message::Read(query), .. }) = out.pop() else {
        panic!("expected a revision read exchange")
    };
    let query = w::Owned::decode(wire, &mut Reader::new(&query)).expect("read envelope");
    assert_eq!(
        w::Read::decode(wire, &mut Reader::new(&query.record)),
        Ok(w::Read::Revision(w::ReadRevision { number: REVISION }))
    );
    let answer = w::ReadAnswer::Value(owned(encode_revision(&stock))).encode(wire).expect("engine read answer");
    step(&mut client, Event::Reply { exchange, message: answer }, &mut out);
    let page = out.pop().expect("the read ended");
    let Request::Told { told: Told::Page { handle: found, page: Readout::Jig(c::ReadResult::Value(value)) } } = page
    else {
        panic!("expected the whole revision, got {page:?}")
    };
    assert_eq!(found, handle);
    check_revision(value);
    assert!(out.pop().is_none());
    assert_eq!(client.link().state, Link::Live);
    assert!(!client.link().unreadable);
}

#[test]
fn chat_windows_keep_their_draw_bounds() {
    use temper_client_domain::pages::chat::thread_limits;
    let terminal = thread_limits(&fixtures::terminal::limits());
    assert_eq!((terminal.bytes, terminal.lines), (1_048_576, 16_384));
    let small = thread_limits(&temper_client_shell_web::limits::client_for(true));
    assert_eq!((small.bytes, small.lines), (32_768, 512));
}
