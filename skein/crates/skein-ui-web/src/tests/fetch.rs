use crate::fetch::{Fetch, Report};
#[test]
fn an_answer_past_its_bound_fails_the_exchange() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 3, &[]).expect("room");
    assert_eq!(fetch.piece(ticket, b"four"), Some(Report::Failed { exchange: 7 }));
}
#[test]
fn an_abandoned_exchange_reports_nothing() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 3, &[]).expect("room");
    fetch.abandon(7);
    assert_eq!(fetch.finish(ticket, 200, &[]), None);
}
#[test]
fn an_answer_at_its_bound_is_reported_whole() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 3, &[]).expect("room");
    fetch.piece(ticket, b"one");
    assert_eq!(
        fetch.finish(ticket, 200, &[]),
        Some(Report::Answered { exchange: 7, status: 200, body: b"one".as_slice().into(), headers: Vec::new() })
    );
}
#[test]
fn an_abandoned_tickets_answer_cannot_finish_a_reused_id() {
    let mut fetch = Fetch::new(1);
    let old = fetch.begin(7, 3, &[]).expect("room");
    fetch.abandon(7);
    fetch.begin(7, 3, &[]).expect("room");
    assert_eq!(fetch.finish(old, 200, &[]), None);
}
#[test]
fn a_piece_past_its_bound_comes_in_parts() {
    let mut fetch = crate::fetch::Fetch::new(1);
    let ticket = fetch.open_stream(2);
    let reports = vec![fetch.stream_piece(ticket, b"abcde".as_slice().into()), fetch.read_on(), fetch.read_on()];
    assert_eq!(
        reports,
        vec![
            Some(crate::fetch::Report::StreamPiece { bytes: b"ab".as_slice().into() }),
            Some(crate::fetch::Report::StreamPiece { bytes: b"cd".as_slice().into() }),
            Some(crate::fetch::Report::StreamPiece { bytes: b"e".as_slice().into() }),
        ]
    );
}

#[test]
fn an_old_streams_end_cannot_end_its_replacement() {
    let mut fetch = crate::fetch::Fetch::new(1);
    let old = fetch.open_stream(2);
    fetch.open_stream(2);
    assert_eq!(fetch.end_stream(old), None);
}

#[test]
fn letting_go_retires_the_stream_without_reporting_ended() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.open_stream(2);
    assert_eq!(fetch.let_go_stream(), Some(Report::StreamLetGo));
    assert_eq!(fetch.end_stream(ticket), None);
    assert_eq!(fetch.let_go_stream(), None);
}

#[test]
fn closing_the_stream_reports_ended_only_once() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.open_stream(2);
    assert_eq!(fetch.end_stream(ticket), Some(Report::StreamEnded));
    assert_eq!(fetch.end_stream(ticket), None);
}

#[test]
fn a_stream_refused_reports_its_status_then_reads_its_bounded_body() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.open_stream(2);
    assert_eq!(fetch.stream_response(ticket, 409, true), Some(Report::StreamRefused { status: 409 }));
    assert!(fetch.stream_readable());
    assert_eq!(fetch.stream_ticket(), Some(ticket));
    assert_eq!(fetch.stream_piece(ticket, Box::from(*b"full")), Some(Report::StreamPiece { bytes: Box::from(*b"fu") }));
    assert_eq!(fetch.read_on(), Some(Report::StreamPiece { bytes: Box::from(*b"ll") }));
    assert_eq!(fetch.end_stream(ticket), Some(Report::StreamEnded));
    assert_eq!(fetch.stream_ticket(), None);
}

#[test]
fn a_successful_stream_is_readable_when_it_reports_opened() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.open_stream(2);
    assert!(!fetch.stream_readable());
    assert_eq!(fetch.stream_response(ticket, 200, true), Some(Report::StreamOpened));
    assert!(fetch.stream_readable());
}

#[test]
fn a_bodyless_stream_reports_a_refusal_if_any_then_ends() {
    for (status, opening) in [(200, None), (409, Some(Report::StreamRefused { status: 409 }))] {
        let mut fetch = Fetch::new(1);
        let ticket = fetch.open_stream(2);
        assert_eq!(fetch.stream_response(ticket, status, false), opening);
        assert!(!fetch.stream_readable());
        assert_eq!(fetch.end_stream(ticket), Some(Report::StreamEnded));
    }
}

#[test]
fn an_old_streams_refusal_cannot_change_its_replacement() {
    let mut fetch = Fetch::new(1);
    let old = fetch.open_stream(2);
    let new = fetch.open_stream(2);
    assert_eq!(fetch.stream_response(old, 409, true), None);
    assert_eq!(fetch.stream_ticket(), Some(new));
    assert!(!fetch.stream_readable());
}

#[test]
fn an_exchange_reads_one_bounded_piece_per_read_on() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 64, &["Age", "missing", "CACHE-Control"]).expect("room");
    assert_eq!(
        fetch.open_exchange(
            ticket,
            16,
            200,
            &[("cache-control".into(), "max".into()), ("aGe".into(), "123".into()), ("ignored".into(), "value".into())]
        ),
        Some(Report::Opened {
            exchange: 7,
            status: 200,
            headers: vec![("age".into(), "123".into()), ("cache-control".into(), "max".into())]
        })
    );
    assert_eq!(
        fetch.exchange_piece(ticket, Box::from(*b"0123456789abcdefABCDEFGHIJKLMNOPabcdefgh")),
        Some(Report::Piece { exchange: 7, bytes: Box::from(*b"0123456789abcdef") })
    );
    assert_eq!(fetch.remaining(ticket), Some(24));
    assert_eq!(
        fetch.read_on_exchange(ticket),
        Some(Report::Piece { exchange: 7, bytes: Box::from(*b"ABCDEFGHIJKLMNOP") })
    );
    assert_eq!(fetch.read_on_exchange(ticket), Some(Report::Piece { exchange: 7, bytes: Box::from(*b"abcdefgh") }));
    assert_eq!(fetch.read_on_exchange(ticket), None);
    assert_eq!(fetch.end_exchange(ticket), Some(Report::Ended { exchange: 7 }));
    assert_eq!(fetch.read_on_exchange(ticket), None);
}

#[test]
fn a_pieced_answer_past_its_whole_bound_fails_once() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 32, &[]).expect("room");
    assert_eq!(
        fetch.open_exchange(ticket, 16, 200, &[]),
        Some(Report::Opened { exchange: 7, status: 200, headers: vec![] })
    );
    assert_eq!(
        fetch.exchange_piece(ticket, vec![1; 20].into()),
        Some(Report::Piece { exchange: 7, bytes: vec![1; 16].into() })
    );
    assert_eq!(fetch.read_on_exchange(ticket), Some(Report::Piece { exchange: 7, bytes: vec![1; 4].into() }));
    assert_eq!(fetch.exchange_piece(ticket, vec![2; 20].into()), Some(Report::Failed { exchange: 7 }));
    assert_eq!(fetch.read_on_exchange(ticket), None);
    assert_eq!(fetch.exchange_piece(ticket, Box::from(*b"late")), None);
    assert_eq!(fetch.end_exchange(ticket), None);
    assert_eq!(fetch.fail(ticket), None);
    assert!(fetch.begin(8, 32, &[]).is_some());
}

#[test]
fn a_connection_failure_discards_an_open_exchanges_held_read() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 64, &[]).expect("room");
    fetch.open_exchange(ticket, 16, 200, &[]);
    fetch.exchange_piece(ticket, vec![1; 40].into());
    assert_eq!(fetch.fail(ticket), Some(Report::Failed { exchange: 7 }));
    let replacement = fetch.begin(7, 64, &[]).expect("failure frees room");
    assert_ne!(ticket, replacement);
    assert_eq!(fetch.read_on_exchange(ticket), None);
    assert_eq!(fetch.open_exchange(ticket, 16, 200, &[]), None);
    assert_eq!(fetch.exchange_piece(ticket, Box::from(*b"late")), None);
    assert_eq!(fetch.end_exchange(ticket), None);
    assert_eq!(fetch.fail(ticket), None);
    assert_eq!(fetch.exchange_ticket(7), Some(replacement));
}

#[test]
fn a_pieced_exchange_holds_its_place_until_ended() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 64, &[]).expect("room");
    fetch.open_exchange(ticket, 16, 200, &[]);
    assert_eq!(fetch.begin(8, 64, &[]), None);
    fetch.exchange_piece(ticket, Box::from(*b"one"));
    assert_eq!(fetch.begin(8, 64, &[]), None);
    assert_eq!(fetch.end_exchange(ticket), Some(Report::Ended { exchange: 7 }));
    assert!(fetch.begin(8, 64, &[]).is_some());
}

#[test]
fn abandoning_a_pieced_exchange_discards_its_read_and_frees_its_place() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 64, &[]).expect("room");
    fetch.open_exchange(ticket, 16, 200, &[]);
    fetch.exchange_piece(ticket, vec![1; 40].into());
    assert_eq!(fetch.abandon(7), Some(ticket));
    let replacement = fetch.begin(7, 64, &[]).expect("abandoning frees room");
    assert_ne!(ticket, replacement);
    assert_eq!(fetch.read_on_exchange(ticket), None);
    assert_eq!(fetch.end_exchange(ticket), None);
    assert_eq!(fetch.fail(ticket), None);
    assert_eq!(fetch.exchange_ticket(7), Some(replacement));
}

#[test]
fn a_pieced_exchanges_kept_header_past_its_bound_fails_before_opening() {
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, 3, &["age"]).expect("room");
    assert_eq!(
        fetch.open_exchange(ticket, 2, 200, &[("aGe".into(), "1234".into())]),
        Some(Report::Failed { exchange: 7 })
    );
    assert_eq!(fetch.exchange_piece(ticket, Box::from(*b"one")), None);
    assert_eq!(fetch.end_exchange(ticket), None);
    assert!(fetch.begin(8, 3, &[]).is_some());
}

fn answer_headers(keep: &[&str], headers: &[(&str, &str)]) -> Option<Report> {
    // The bound is the length of the longest accepted literal, "one".
    const BOUND: u32 = 3;
    let mut fetch = Fetch::new(1);
    let ticket = fetch.begin(7, BOUND, keep).expect("room");
    fetch.piece(ticket, b"one");
    let headers: Vec<_> = headers.iter().map(|(name, value)| ((*name).into(), (*value).into())).collect();
    fetch.finish(ticket, 200, &headers)
}
fn answered(headers: &[(&str, &str)]) -> Report {
    Report::Answered {
        exchange: 7,
        status: 200,
        body: b"one".as_slice().into(),
        headers: headers.iter().map(|(name, value)| ((*name).into(), (*value).into())).collect(),
    }
}
#[test]
fn kept_headers_are_reported_by_name_in_order() {
    assert_eq!(
        answer_headers(&["Age", "CACHE-Control"], &[("Cache-Control", "max"), ("aGe", "123")]),
        Some(answered(&[("age", "123"), ("cache-control", "max")]))
    );
}
#[test]
fn an_unkept_header_is_never_reported() {
    assert_eq!(answer_headers(&[], &[("age", "past the bound")]), Some(answered(&[])));
}
#[test]
fn a_kept_header_past_the_bound_fails_the_exchange() {
    assert_eq!(answer_headers(&["age"], &[("age", "1234")]), Some(Report::Failed { exchange: 7 }));
}
#[test]
fn a_missing_kept_header_is_absent() {
    assert_eq!(answer_headers(&["missing", "age", "absent"], &[("age", "123")]), Some(answered(&[("age", "123")])));
}
