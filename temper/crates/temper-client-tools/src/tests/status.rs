use super::fixtures as f;
use crate::jig::Printed;
use jig_client::{Readable, Readout, contract as c};
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as w};

const STATUS: &[&str] = &["status"];
const STATUS_JSON: &[&str] = &[STATUS[0], "--json"];
const REPOSITORY: &[u8] = b"owner/app";
const WAITING_REVISION: u64 = 2;
const COMMIT: &[u8] = b"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const RESTART_ROWS: u32 = w::CEILINGS.restart_answer_rows;
const MORE: u32 = 3;

fn call(words: &[&str], role: c::HeldRole) -> (f::Harness, u32) {
    let mut root = f::started(List::with_capacity(f::EMPTY));
    let mut me = f::me(f::PARTY);
    me.deployment_role = Some(role);
    root.deliver(c::Delivery::Me(Box::new(me)));
    let call = root.submit(words);
    (root, call)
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
    let (mut root, call) = call(words, role);
    root.serve_readout(call, page);
    root.answer(call).expect("status printed")
}

fn forge(record: Box<[u8]>) -> Readout {
    Readout::Family { family: wire::FORGE, record: Some(record) }
}

fn check_output(answer: &w::RestartAnswer, text: &str, json: &str) {
    for (words, golden) in [(STATUS, text), (STATUS_JSON, json)] {
        let printed = result(words, forge(wire::restart_answer(answer)), c::HeldRole::Owner);
        assert_eq!(printed.status, 0, "{printed:?}");
        assert!(printed.stderr.is_empty());
        f::check_golden(golden, &printed.stdout);
    }
}

#[test]
fn status_reads_restart_at_deployment_scope_without_a_key() {
    let (root, call) = call(STATUS, c::HeldRole::Owner);
    let (_, Readable::Family { scope, window, record }) = &root.family_reads[&call] else {
        panic!("expected a forge read")
    };
    assert_eq!(*scope, c::Scope::Deployment);
    assert_eq!(*window, c::Window { rows: 0, after: None });
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(wire::decode_reading(&record.bytes, &w::CEILINGS), Some(w::Reading { read: w::Read::Restart }));
    assert!(root.nothing_sent());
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
    let answer = w::RestartAnswer { rows: List::with_capacity(f::EMPTY), more: 0 };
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
