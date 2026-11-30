use crate::{
    adapter::{self, Asked, Heard},
    look, sign_in,
};
use skein_lib::{Duration, Wall};
use skein_ui_web::{fetch, restart::Action, transport};
mod fixtures;
use fixtures::{BOUND, ID};

#[test]
fn a_step_s_writes_leave_before_its_exchanges() {
    let requests = adapter::requests(vec![fixtures::exchange(ID, b"\x01"), fixtures::save(b"k", b"v")]);
    assert_eq!(
        requests.writes,
        [skein_ui_web::store::Record { key: b"k".as_slice().into(), value: b"v".as_slice().into() }]
    );
    assert_eq!(requests.exchanges.len(), 1);
    assert_eq!(
        requests.exchanges[0].headers,
        [
            ("Jig-Client".to_owned(), "browser".to_owned()),
            ("Content-Type".to_owned(), "application/octet-stream".to_owned())
        ]
    );
    assert_eq!(requests.exchanges[0].path.as_ref(), b"/jig/v1/read");
    assert_eq!(requests.exchanges[0].method, "POST");
    assert_eq!(requests.exchanges[0].bound, BOUND);
    let mut platform = fixtures::Platform::default();
    let mut store = skein_ui_web::store::Store::new(b"jig.", None);
    transport::carry(requests, &mut store, &mut platform, &mut Vec::new());
    assert_eq!(platform.calls, ["write", "send"]);
}
#[test]
fn an_answer_past_the_bound_is_an_exchange_failed() {
    let requests = adapter::requests(vec![fixtures::exchange(ID, b"\x01")]);
    let exchange = &requests.exchanges[0];
    let mut fetch = fetch::Fetch::new(1);
    let ticket = fetch.begin(exchange.id, exchange.bound, exchange.keep).expect("one flight");
    let too_long = [0; BOUND as usize + 1];
    assert_eq!(
        adapter::fetched(fetch.piece(ticket, &too_long).expect("over bound fails")),
        Heard::Failed { exchange: ID }
    );
    assert_eq!(fetch.finish(ticket, 200, &[]), None);
}
#[test]
fn a_refused_write_is_heard_as_not_stored() {
    assert_eq!(
        adapter::carried(transport::Carried::Refused { key: b"k".as_slice().into() }),
        Heard::NotStored { key: b"k".as_slice().into() }
    );
}
#[test]
fn the_link_route_s_secret_is_taken_and_the_address_is_the_home() {
    let mut path = b"/jig/v1/sign-in/link?secret=".to_vec();
    path.extend_from_slice(fixtures::SECRET);
    assert_eq!(
        sign_in::take(&fixtures::route(), &path),
        Some(sign_in::Taken { secret: Box::new([7; 32]), address: b"/".as_slice().into() })
    );
}
#[test]
fn the_link_page_s_secret_is_taken_and_the_address_is_the_home() {
    let route = sign_in::Route { page: Some(b"/sign-in"), ..fixtures::route() };
    let mut path = b"/sign-in?secret=".to_vec();
    path.extend_from_slice(fixtures::SECRET);
    assert_eq!(
        sign_in::take(&route, &path),
        Some(sign_in::Taken { secret: Box::new([7; 32]), address: b"/".as_slice().into() })
    );
}
const OTHER: &[&[u8]] = &[
    b"/inbox?secret=foo",
    b"/jig/v1/sign-in/link",
    b"/jig/v1/sign-in/link?other=x",
    b"/sign-in",
    b"/sign-in?other=1",
    b"/sign-in/?secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc",
    b"/sign-inx?secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc",
];
#[test]
fn a_malformed_link_secret_is_taken_empty_and_the_address_is_the_home() {
    let route = sign_in::Route { page: Some(b"/sign-in"), ..fixtures::route() };
    for path in ["/jig/v1/sign-in/link", "/sign-in"] {
        for value in ["bad", "", "!", "_w", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"] {
            let address = format!("{path}?secret={value}");
            assert_eq!(
                sign_in::take(&route, address.as_bytes()),
                Some(sign_in::Taken { secret: Box::new([]), address: b"/".as_slice().into() }),
                "{address:?}",
            );
        }
    }
}
#[test]
fn another_path_takes_no_secret() {
    for page in [None, Some(b"/sign-in".as_slice())] {
        let route = sign_in::Route { page, ..fixtures::route() };
        for path in OTHER {
            assert_eq!(sign_in::take(&route, path), None, "{path:?}");
        }
    }
    let mut path = b"/sign-in?secret=".to_vec();
    path.extend_from_slice(fixtures::SECRET);
    assert_eq!(sign_in::take(&fixtures::route(), &path), None);
}
#[test]
fn the_credential_dialog_s_words_are_jig_s() {
    assert_eq!(
        look::phrases(),
        look::Phrases {
            failed: "The application failed.",
            credential: "Service credential",
            keep: "Copy this credential now. It will not be shown again.",
            close: "Close"
        }
    );
}
#[test]
fn the_restart_part_uses_jig_s_key_and_failure_words() {
    let restart = look::restart();
    assert_eq!((restart.key(), restart.words()), ("jig-restarts", look::phrases().failed));
}

#[test]
fn a_fourth_panic_in_a_minute_stops_jig_reloading() {
    const PANIC_SECONDS: [u64; 4] = [1, 2, 3, 4]; // The three retries and one more panic.
    let restart = look::restart();
    let mut dates = Vec::new();
    let actions = PANIC_SECONDS
        .map(|seconds| restart.panicked(Wall::from_nanos(Duration::from_secs(seconds).as_nanos()), &mut dates));
    assert_eq!(actions, [Action::Reload, Action::Reload, Action::Reload, Action::Failed]);
}

#[test]
fn jig_s_restart_window_ends_after_one_minute() {
    const MINUTE: u64 = Duration::from_secs(60).as_nanos(); // The reference shell's one-minute window.
    const KEPT_DATES: usize = 4; // The three reloads and the panic that stopped them.
    let restart = look::restart();
    for (nanos, action) in [(MINUTE - 1, Action::Failed), (MINUTE, Action::Reload), (MINUTE + 1, Action::Reload)] {
        let mut dates = vec![Wall::EPOCH; KEPT_DATES];
        assert_eq!(restart.panicked(Wall::from_nanos(nanos), &mut dates), action, "{nanos} ns");
    }
}

#[test]
fn the_stream_s_pieces_are_cut_to_the_client_s_piece() {
    const PIECE: u32 = 16;
    const BYTES: usize = 40;
    let requests = adapter::requests(vec![fixtures::stream(PIECE)]);
    assert_eq!(
        requests.stream,
        Some(transport::StreamDuty::Open {
            path: b"/jig/v1/stream?version=28".as_slice().into(),
            headers: vec![(b"Jig-Client".as_slice().into(), b"browser".as_slice().into())],
            bound: PIECE
        })
    );
    let mut fetch = fetch::Fetch::new(1);
    let ticket = fetch.open_stream(PIECE);
    assert_eq!(
        adapter::fetched(fetch.stream_piece(ticket, Box::new([0; BYTES])).expect("first piece")),
        Heard::Piece { bytes: Box::new([0; 16]) }
    );
    assert_eq!(adapter::fetched(fetch.read_on().expect("second piece")), Heard::Piece { bytes: Box::new([0; 16]) });
    assert_eq!(adapter::fetched(fetch.read_on().expect("last piece")), Heard::Piece { bytes: Box::new([0; 8]) });
    assert_eq!(fetch.read_on(), None);
}
#[test]
fn the_look_names_the_view_s_styles_and_regions() {
    use jig_client_view_words::{regions::JigRegion, styles::JigStyle};
    assert_eq!(skein_ui::look::check(&[look::NAMES]), None);
    assert_eq!(look::NAMES.style(JigStyle::Card.token()), Some(b"jig-card".as_slice()));
    for number in 0..48 {
        let region = JigRegion::of(number).expect("region");
        assert_eq!(look::NAMES.region(region.region()), Some(region.name()));
    }
}
#[test]
fn closing_the_stream_is_carried() {
    let requests = adapter::requests(vec![Asked::CloseStream]);
    assert_eq!(requests.stream, Some(transport::StreamDuty::Close));
}
#[test]
fn erasing_a_record_is_carried() {
    let requests = adapter::requests(vec![Asked::Erase { key: b"k".as_slice().into() }]);
    assert_eq!(requests.removes, [Box::from(b"k".as_slice())]);
}
#[test]
fn a_stream_let_go_is_not_an_end_or_an_exchange_read() {
    assert_eq!(adapter::fetched(fetch::Report::StreamLetGo), Heard::StreamLetGo);
    assert_eq!(adapter::read_on_exchange(&fetch::Report::StreamLetGo), None);
}
#[test]
fn platform_reports_keep_their_contents() {
    assert_eq!(
        adapter::fetched(fetch::Report::Answered {
            exchange: ID,
            status: 200,
            body: b"ok".as_slice().into(),
            headers: Vec::new(),
        }),
        Heard::Answered { exchange: ID, status: 200, body: b"ok".as_slice().into(), headers: Vec::new() }
    );
    assert_eq!(adapter::fetched(fetch::Report::StreamOpened), Heard::StreamOpened);
    assert_eq!(adapter::fetched(fetch::Report::StreamRefused { status: 401 }), Heard::StreamRefused { status: 401 });
    assert_eq!(adapter::fetched(fetch::Report::StreamEnded), Heard::StreamEnded);
    assert_eq!(
        adapter::carried(transport::Carried::Written { key: b"k".as_slice().into() }),
        Heard::Stored { key: b"k".as_slice().into() }
    );
    assert_eq!(adapter::carried(transport::Carried::Failed { exchange: ID }), Heard::Failed { exchange: ID });
}

#[test]
fn an_exchange_carries_its_cache_and_kept_names() {
    const KEEP: &[&str] = &["cache-control", "age", "retry-after"];
    for cache in [fetch::Cache::Browser, fetch::Cache::NoStore] {
        let mut ask = fixtures::exchange(ID, b"body");
        if let Asked::Exchange { cache: asked_cache, keep, .. } = &mut ask {
            *asked_cache = cache.clone();
            *keep = KEEP;
        }
        let requests = adapter::requests(vec![ask]);
        assert_eq!(requests.exchanges[0].cache, cache);
        assert_eq!(requests.exchanges[0].keep, KEEP);
    }
}
#[test]
fn an_answer_carries_its_kept_headers() {
    let headers = vec![("cache-control".into(), "max-age=60".into()), ("age".into(), "12".into())];
    assert_eq!(
        adapter::fetched(fetch::Report::Answered {
            exchange: ID,
            status: 200,
            body: b"ok".as_slice().into(),
            headers: headers.clone(),
        }),
        Heard::Answered { exchange: ID, status: 200, body: b"ok".as_slice().into(), headers }
    );
}

mod batches;

#[test]
fn debug_of_a_taken_link_shows_the_secrets_length_never_its_bytes() {
    const CANARY: &[u8; 32] = b"canary-jig-web-taken-6d94b7e2xyz";
    let taken = sign_in::Taken { secret: CANARY.as_slice().into(), address: b"/".as_slice().into() };
    let debug = std::format!("{taken:?}");
    let canary_bytes = std::format!("{CANARY:?}");
    assert!(!debug.contains(std::str::from_utf8(CANARY).expect("canary is ASCII")));
    assert!(!debug.contains(canary_bytes.as_str()));
    assert_eq!(debug, "Taken { secret_len: 32, address: [47] }");
}
