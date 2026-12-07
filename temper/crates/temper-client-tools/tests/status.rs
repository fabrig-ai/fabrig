//! Deployment status through the ctl root, with the forge's answer supplied at the read port.
#![cfg(test)]
use jig_client::{self as client, Down, Readable, Readout, UnlinkedRequest, contract as c};
use skein_json::Kind;
use skein_lib::{Env, List, Queue, Set, Time, Token, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_tools::{
    jig::{Printed, call::Parsed},
    limits,
    root::{self, Event, Limits, Request, Root},
    table,
};
use temper_fixtures::tool_documents::{self, EMPTY, PARTY};

const WORD: &str = "status";
const STATUS: &[&str] = &[WORD];
const STATUS_JSON: &[&str] = &[WORD, "--json"];
const REPOSITORY: &[u8] = b"owner/app";
const WAITING_REVISION: u64 = 2;
const COMMIT: &[u8] = b"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const RESTART_ROWS: u32 = w::CEILINGS.restart_answer_rows;
const MORE: u32 = 3;

const SEED: u64 = 11;
const CALL: u32 = 1;

struct StatusCall {
    ctl: Root,
    env: Env<Limits>,
    read: Token,
    what: Readable,
    nothing_sent: bool,
    json: bool,
}

fn call(words: &[&str], role: c::HeldRole) -> StatusCall {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: Limits::new(limits::client(), limits::tools()) };
    let mut ctl = Root::unlinked(&env.limits, SEED).expect("shipped client limits");
    let mut me = tool_documents::me(PARTY, limits::TEXT + 1024);
    me.deployment_role = Some(role);
    let mut requests = Queue::uncapped();
    for event in [
        client::Event::StartUnlinked { kept: List::with_capacity(EMPTY) },
        client::Event::SignIn { with: client::With::Transport },
        client::Event::Up { up: client::Up::Served { served: true } },
        client::Event::Up {
            up: client::Up::Watched {
                watch: Token::new(0),
                event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
            },
        },
    ] {
        root::step(&mut ctl, &env, Event::Client { event }, &mut requests);
    }
    let mut argv = List::with_capacity(tool_documents::WORDS);
    for word in words {
        argv.push(word.as_bytes()).expect("bounded words");
    }
    let Parsed::Call { call, json } = table::parse(argv.as_slice()).expect("status argv") else {
        panic!("expected a call")
    };
    root::step(&mut ctl, &env, Event::Call { number: CALL, call, json, value: None }, &mut requests);
    let mut opened = None;
    let mut nothing_sent = true;
    while let Some(request) = requests.pop() {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request {
            if let Down::Read { read, what } = down {
                assert!(opened.replace((read, what)).is_none(), "one read per call");
            } else if let Down::Send { .. } | Down::Save { .. } = down {
                nothing_sent = false;
            }
        } else if let Request::Printed { .. } = request {
            panic!("printed before the restart answer: {request:?}");
        }
    }
    let (read, what) = opened.expect("the status read");
    StatusCall { ctl, env, read, what, nothing_sent, json }
}

fn row(name: &[u8]) -> w::RestartRow {
    w::RestartRow { name: name.into(), revision: w::FileRevision { number: WAITING_REVISION, commit: COMMIT.into() } }
}

fn full_answer() -> w::RestartAnswer {
    let mut rows = List::with_capacity(RESTART_ROWS);
    // Reverse name order so sorting the forge's answer changes the output.
    for number in (1..=RESTART_ROWS).rev() {
        let suffix = skein_lib::Decimal::of(u64::from(number));
        let name = skein_lib::bytes::concat(&[b"owner/app-", suffix.as_bytes()]);
        rows.push(row(&name)).expect("one restart page");
    }
    w::RestartAnswer { rows, more: MORE }
}

fn result(words: &[&str], page: Readout, role: c::HeldRole) -> Printed {
    let StatusCall { mut ctl, env, read, json, .. } = call(words, role);
    let mut requests = Queue::uncapped();
    let event = client::Event::Up { up: client::Up::ReadDone { read, result: page } };
    root::step(&mut ctl, &env, Event::Client { event }, &mut requests);
    let mut answer = None;
    while let Some(request) = requests.pop() {
        if let Request::Printed { number, printed } = request {
            assert_eq!(number, CALL);
            assert!(answer.replace(printed).is_none(), "answered exactly once");
        }
    }
    let printed = answer.expect("status printed");
    if json {
        for document in [&printed.stdout, &printed.stderr] {
            if !document.is_empty() {
                assert_unique_json_keys(document);
            }
        }
    }
    printed
}

fn forge(record: Box<[u8]>) -> Readout {
    Readout::Family { family: wire::FORGE, record: Some(record) }
}

fn check_output(answer: &w::RestartAnswer, text: &str, json: &str) {
    for (words, golden) in [(STATUS, text), (STATUS_JSON, json)] {
        let printed = result(words, forge(wire::restart_answer(answer)), c::HeldRole::Owner);
        assert_eq!(printed.status, 0, "{printed:?}");
        assert!(printed.stderr.is_empty());
        check_golden(golden, &printed.stdout);
    }
}

fn assert_unique_json_keys(bytes: &[u8]) {
    const DEPTH: u32 = 128;
    let document = temper_client_tools::jig::json::document_depth(bytes, DEPTH).expect("valid JSON");
    let mut objects = List::with_capacity(DEPTH);
    let mut keys = Set::with_capacity(document.len());
    for at in 0..document.len() {
        let token = document.token(at).expect("JSON token");
        match token.kind {
            Kind::ObjectStart => objects.push(at).expect("within JSON depth"),
            Kind::ObjectEnd => objects.truncate(objects.len().checked_sub(1).expect("open object")),
            Kind::Key => {
                let object = objects.last().expect("key belongs to an object");
                let key = document.text(token).expect("decoded key");
                assert!(keys.insert((*object, key)).expect("at most one key per token"), "duplicate key: {key:?}");
            }
            Kind::ArrayStart
            | Kind::ArrayEnd
            | Kind::String
            | Kind::Number
            | Kind::True
            | Kind::False
            | Kind::Null
            | Kind::Long => {}
        }
    }
}

fn check_golden(name: &str, bytes: &[u8]) {
    let path = skein_scratch::paths::package().join("src/tests/golden").join(name).with_extension("txt");
    if temper_test_env::rewrite() {
        std::fs::write(&path, bytes).expect("write golden");
    }
    assert_eq!(bytes, std::fs::read(path).expect("checked golden"), "{name}; regenerate with SKEIN_CODEGEN_WRITE=1");
}

#[test]
fn status_reads_restart_at_deployment_scope_without_a_key() {
    let status = call(STATUS, c::HeldRole::Owner);
    let Readable::Family { scope, window, record } = status.what else { panic!("expected a forge read") };
    assert_eq!(scope, c::Scope::Deployment);
    assert_eq!(window, c::Window { rows: 0, after: None });
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(wire::decode_reading(&record.bytes, &w::CEILINGS), Some(w::Reading { read: w::Read::Restart }));
    assert!(status.nothing_sent);
}

#[test]
fn status_names_the_waiting_repository_and_its_revision() {
    let answer = w::RestartAnswer { rows: List::from_boxed(Box::new([row(REPOSITORY)])), more: 0 };
    check_output(&answer, "status_waiting", "status_waiting_json");
}

#[test]
fn status_keeps_read_order_and_counts_the_remaining_rows() {
    check_output(&full_answer(), "status_more", "status_more_json");
}

#[test]
fn status_reports_no_restart_after_the_revision_is_taken() {
    let answer = w::RestartAnswer { rows: List::with_capacity(EMPTY), more: 0 };
    check_output(&answer, "status_clear", "status_clear_json");
}

#[test]
fn status_preserves_the_engines_refusal_for_a_nonowner() {
    for (words, stderr) in [(STATUS, b"unknown\n".as_slice()), (STATUS_JSON, br#"{"error":"unknown"}"#)] {
        let page = Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown));
        let printed = result(words, page, c::HeldRole::Observer);
        assert_eq!(printed.status, 2);
        assert!(printed.stdout.is_empty());
        assert_eq!(printed.stderr.as_ref(), stderr);
    }
}

#[test]
fn status_does_not_treat_a_malformed_answer_as_empty() {
    let printed = result(STATUS, forge(Box::default()), c::HeldRole::Owner);
    assert_eq!(printed.status, 1);
    assert!(printed.stdout.is_empty());
    assert_eq!(printed.stderr.as_ref(), b"malformed restart document\n");
}
