use crate::{What, names, overrides};

#[test]
fn every_row_is_a_name_the_parser_takes() {
    let stock = crate::stock();
    for row in &names::NAMES {
        let mut limits = stock;
        let value = (row.value)(&stock);
        let other = value.checked_add(1).expect("stock limits leave room for a replacement");
        assert_eq!(overrides::apply(&mut limits, row.name.as_bytes(), other), Ok(()), "{}", row.name);
        assert_eq!((row.value)(&limits), other, "{}", row.name);
        assert_eq!(overrides::apply(&mut limits, row.name.as_bytes(), value), Ok(()), "{}", row.name);
        assert_eq!((row.value)(&limits), value, "{}", row.name);
        assert_eq!(limits, stock, "{}", row.name);
    }
}

#[test]
fn each_line_is_within_its_bound() {
    // C3 bounds one sentence in a reference row to 120 bytes.
    const LINE_BYTES: usize = 120;
    for row in &names::NAMES {
        assert!(!row.line.is_empty() && row.line.len() <= LINE_BYTES, "{}: {}", row.name, row.line);
        assert!(row.line.ends_with('.'), "{}: {}", row.name, row.line);
        // A dotted setting name is not a sentence break.
        assert_eq!(skein_lib::bytes::count(row.line.as_bytes(), b". ", 1), 0, "{}: {}", row.name, row.line);
        assert!(!row.line.contains(['\n', '\r']), "{}", row.name);
    }
}

#[test]
fn live_limits_are_exactly_those_read_at_each_use() {
    use names::Applies;
    let live = [
        "hub.accounts",
        "hub.event_bytes",
        "hub.turn_queue_bytes",
        "link.backoff_ms",
        "link.busy_ms",
        "link.ceiling_ms",
        "link.handshake_ms",
        "link.hello_ms",
        "link.proved_ms",
        "link.stall_ms",
    ];
    for row in &names::NAMES {
        let expected = if live.contains(&row.name) { Applies::Live } else { Applies::NextStart };
        assert_eq!(row.applies, expected, "{}", row.name);
    }
    for name in live {
        assert_eq!(names::find(name.as_bytes()).expect("live name exists").applies, Applies::Live);
    }
}

#[test]
fn an_unknown_name_is_refused() {
    let stock = crate::stock();
    for name in [
        b"".as_slice(),
        b"absent",
        b"tasks.absent",
        b"tasks.retries",
        b"accounts.token.absent",
        b"clients_http.absent",
        b"io.input",
        b"io.sends",
    ] {
        let mut limits = stock;
        assert!(names::find(name).is_none(), "{name:?}");
        assert_eq!(overrides::apply(&mut limits, name, 1), Err(What::Override), "{name:?}");
        assert_eq!(limits, stock, "{name:?}");
    }
}

const OUTPUT_ROOM: &str = "output.room_bytes";

fn room_override(value: u64) -> jig_domain_core_vocabulary::settings::Override {
    jig_domain_core_vocabulary::settings::Override {
        name: OUTPUT_ROOM.as_bytes().into(),
        value,
        reason: Box::from(&b"deployment output room"[..]),
    }
}

#[test]
fn output_room_is_a_next_start_byte_limit() {
    // jig/docs/design/protocol/channel/output.md, 4.
    const STOCK_BYTES: u64 = 1_048_576;
    const SMALLEST_ROOM: u64 = 1;
    let stock = crate::stock();
    let name = names::find(OUTPUT_ROOM.as_bytes()).expect("output room is listed");
    assert_eq!(
        (name.unit, name.applies, (name.value)(&stock)),
        (names::Unit::Bytes, names::Applies::NextStart, STOCK_BYTES)
    );
    let checked = crate::with_overrides(&stock, &[room_override(SMALLEST_ROOM)]).expect("positive room");
    assert_eq!(checked.hub.output_room_bytes, SMALLEST_ROOM);
}

#[test]
fn output_room_cannot_be_zero() {
    let problems = crate::with_overrides(&crate::stock(), &[room_override(0)]).expect_err("zero output room");
    assert_eq!(
        problems.problems.as_slice(),
        &[crate::Problem { path: crate::Path::root().member(OUTPUT_ROOM.as_bytes()), what: What::Override }]
    );
}

#[test]
fn output_chunk_bytes_is_a_positive_startup_byte_bound() {
    let name = b"output.chunk_bytes";
    let row = names::find(name).expect("output bound");
    assert_eq!((row.unit, row.applies), (names::Unit::Bytes, names::Applies::NextStart));
    let mut limits = crate::stock();
    assert_eq!((row.value)(&limits), 65_536);
    assert_eq!(overrides::apply(&mut limits, name, 0), Err(What::Override));
    assert_eq!(overrides::apply(&mut limits, name, 1_024), Ok(()));
    assert_eq!(limits.link.output_chunk_bytes, 1_024);
}
