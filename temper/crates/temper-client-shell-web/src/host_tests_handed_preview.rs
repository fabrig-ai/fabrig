//! The reader's browser boundary: real addresses, jig envelopes and numbered file records.
use super::*;
use crate::internal::{self, Start};
use skein_lib::{Duration, sha256, usize_of};
use temper_client_domain::address::print_handed_preview;
use temper_client_protocol_wire::v1 as w;
use temper_client_view::sign_in::Ways;

const TASK: u64 = 74;
const NUMBER: u64 = 9;
const TITLE: &str = "<Draft & plan>.HtMl";
const HTML: &[u8] = b"<main onclick='ignore()'><h1>Snapshot &amp; notes</h1></main>";

fn open(query: &str, meta: Option<&str>) -> (Preview, Exchange) {
    let address = String::from_utf8(print_handed_preview(TASK, NUMBER).into_vec()).unwrap() + query;
    let (settings, cleaned) = internal::internal("temper.example", &address);
    let Start::Handed { task, number } = internal::start(cleaned.as_bytes(), settings, meta) else {
        panic!("the printed address selects the reader before the recording shell");
    };
    let mut preview = Preview::new(task, number);
    let request = exchange(preview.enter(), 0);
    (preview, request)
}

fn exchange(next: Next, offset: u32) -> Exchange {
    let Next::Fetch(request) = next else { panic!("one numbered read") };
    assert_eq!(request.path.as_ref(), b"/jig/v1/read");
    assert_eq!(request.method, "POST");
    assert_eq!(request.cache, fetch::Cache::NoStore);
    assert_eq!(request.pieces, None);
    assert!(request.bound < FILE_BYTES);
    assert_eq!(
        request.headers,
        [("Jig-Client".into(), "browser".into()), ("Content-Type".into(), "application/octet-stream".into())],
        "only browser transport auth, with no bearer and no URL grant"
    );
    let mut reader = Reader::new(&request.body);
    let owned = j::Owned::decode(&j::CEILINGS, &mut reader).unwrap();
    assert!(reader.is_empty());
    assert_eq!(owned.owner, j::Owner::Family(j::Family { number: wire::FORGE }));
    assert_eq!(owned.version, wire::CLIENT_VERSION);
    let record = j::FamilyRecord::decode(&j::CEILINGS, &mut Reader::new(&owned.record)).unwrap();
    assert_eq!(record.scope, j::Scope::Deployment);
    assert_eq!(record.window, j::Window { rows: 1, after: None });
    let read = wire::decode_reading(&record.record, &w::CEILINGS).unwrap();
    assert_eq!(read.read, w::Read::HandedFile(w::HandedFileRead { task: TASK, number: NUMBER, from: offset }));
    request
}

fn reply(request: &Exchange, value: &j::ReadAnswer) -> fetch::Report {
    fetch::Report::Answered {
        exchange: request.id,
        status: 200,
        body: value.encode(&j::CEILINGS).unwrap(),
        headers: Vec::new(),
    }
}

fn no_value(value: j::ReadNone) -> j::ReadAnswer {
    j::ReadAnswer::None(j::ReadAnswerNone { value })
}

fn file(result: w::HandedFileResult) -> j::ReadAnswer {
    let record = w::HandedFileAnswer { result }.encode(&w::CEILINGS).unwrap();
    j::ReadAnswer::Value(j::Owned {
        owner: j::Owner::Family(j::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record,
    })
}

fn piece(piece: w::HandedFilePiece) -> j::ReadAnswer {
    file(w::HandedFileResult::Piece(piece))
}

fn whole(name: &str, bytes: &[u8]) -> w::HandedFilePiece {
    w::HandedFilePiece {
        name: name.as_bytes().into(),
        size: u32::try_from(bytes.len()).unwrap(),
        sha256: sha256::digest(bytes),
        from: 0,
        bytes: bytes.into(),
    }
}

fn pieces(bytes: &[u8]) -> (w::HandedFilePiece, w::HandedFilePiece) {
    let (first, last) = bytes.split_at(usize_of(files::PIECE));
    let first = w::HandedFilePiece {
        bytes: first.into(),
        size: u32::try_from(bytes.len()).unwrap(),
        sha256: sha256::digest(bytes),
        name: TITLE.as_bytes().into(),
        from: 0,
    };
    let last = w::HandedFilePiece {
        from: files::PIECE,
        bytes: last.into(),
        name: first.name.clone(),
        size: first.size,
        sha256: first.sha256,
    };
    (first, last)
}

fn long_html() -> Vec<u8> {
    let mut bytes = HTML.to_vec();
    bytes.resize(usize_of(files::PIECE), b' ');
    bytes.extend_from_slice(b"<p>Last piece</p>");
    bytes
}

#[test]
fn printed_path_selects_the_reader_with_either_recording_switch_even_when_signed_out() {
    for (query, meta) in
        [("?internal-record=1", None), ("", Some("on")), ("/?internal-record=1&unrelated=1", Some("on"))]
    {
        let (settings, cleaned) = internal::internal("temper.example", &format!("/chats{query}"));
        assert!(matches!(internal::start(cleaned.as_bytes(), settings, meta), Start::Application { record: true, .. }));
        let (mut preview, read) = open(query, meta);
        assert!(matches!(preview.heard(Time::ZERO, reply(&read, &no_value(j::ReadNone::SignedOut))), Next::SignedOut));
        assert!(preview.visit.is_none());
        assert_eq!(preview.google(&Ways::NONE), None);
        let ways = Ways::parse("google", b"https://temper.example");
        assert_eq!(
            preview.google(&ways).as_deref(),
            Some("https://temper.example/sign-in/google?then=/chats/74/files/9/preview")
        );
    }
}

#[derive(Default)]
struct Slot {
    attached: Option<Vec<(String, String)>>,
    title: String,
}

impl Mount for Slot {
    type Frame = Vec<(String, String)>;

    fn clear(&mut self) {
        self.attached = None;
    }

    fn detached_iframe(&mut self) -> Self::Frame {
        assert!(self.attached.is_none());
        Vec::new()
    }

    fn attribute(&mut self, frame: &mut Self::Frame, name: &str, value: &str) {
        assert!(self.attached.is_none(), "configure only a detached child");
        if name == "srcdoc" {
            assert_eq!(frame.first().map(|(key, value)| (key.as_str(), value.as_str())), Some(("sandbox", "")));
        }
        frame.push((name.into(), value.into()));
    }

    fn attach(&mut self, frame: Self::Frame) {
        assert!(self.attached.replace(frame).is_none());
    }

    fn title_text(&mut self, title: &str) {
        self.title = title.into();
    }
}

#[test]
fn a_whole_current_snapshot_mounts_only_a_sandboxed_projection_and_a_text_title() {
    let (first, last) = pieces(&long_html());
    let (mut preview, read) = open("?internal-record=1", Some("on"));
    let last_read = exchange(preview.heard(Time::ZERO, reply(&read, &piece(first))), files::PIECE);
    let Next::Show(frame) = preview.heard(Time::ZERO, reply(&last_read, &piece(last))) else { panic!("verified HTML") };
    let mut page = Slot::default();
    frame.mount(&mut page);
    assert_eq!(page.title, TITLE, "the parent receives only a text title");
    let attributes = page.attached.as_ref().unwrap();
    let [(sandbox, empty), (class, viewport), (title, label), (srcdoc, document)] = &attributes[..] else {
        panic!("only frame attributes")
    };
    assert_eq!((sandbox.as_str(), empty.as_str()), ("sandbox", ""));
    assert_eq!((class.as_str(), viewport.as_str()), ("class", "temper-handed-preview"));
    assert_eq!((title.as_str(), label.as_str()), ("title", "Static preview"));
    assert_eq!(srcdoc, "srcdoc");
    assert!(document.starts_with("<!doctype html><html><head>"));
    assert!(document.contains("script-src 'none'"));
    assert!(document.contains("<h1>Snapshot &amp; notes</h1>"));
    assert!(document.contains("<p>Last piece</p>"));
    assert!(!document.contains("onclick"));
    assert!(!document.contains(TITLE));
    let viewport_rule = include_str!("../temper.css")
        .split_once("#app > .temper-handed-preview {")
        .unwrap()
        .1
        .split_once('}')
        .unwrap()
        .0;
    for declaration in ["position: fixed;", "inset: 0;", "width: 100%;", "height: 100%;", "border: 0;"] {
        assert!(viewport_rule.contains(declaration));
    }
    assert!(preview.visit.is_none());
    assert!(matches!(preview.leave(), Next::Clear { abandon: None }));
    clear(&mut page);
    assert!(page.attached.is_none());
    assert_eq!(page.title, "temper");
    let restored = exchange(preview.enter(), 0);
    assert_ne!(restored.id, read.id);
    assert!(matches!(preview.heard(Time::ZERO, reply(&restored, &no_value(j::ReadNone::SignedOut))), Next::SignedOut));
    assert!(page.attached.is_none(), "history restoration cannot reuse the snapshot or its title");
}

fn at(secs: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(secs))
}

#[test]
fn busy_retries_the_same_offset_with_chat_backoff_and_resets_after_a_piece() {
    let (mut preview, read) = open("", None);
    let busy = no_value(j::ReadNone::Busy);
    let mut request = read;
    let mut since = 0;
    for delay in [1, 2, 4, 8, 16, 30, 30] {
        assert!(matches!(preview.heard(at(since), reply(&request, &busy)), Next::None));
        assert_eq!(preview.deadline(), Some(at(since + delay)));
        assert!(matches!(preview.fire(at(since + delay - 1)), Next::None));
        let retry = exchange(preview.fire(at(since + delay)), 0);
        assert_ne!(retry.id, request.id);
        assert_eq!(retry.body, request.body);
        assert_eq!(preview.deadline(), None);
        request = retry;
        since += delay;
    }
    let (first, last) = pieces(&long_html());
    let next = exchange(preview.heard(at(since), reply(&request, &piece(first))), files::PIECE);
    assert!(matches!(preview.heard(at(since), reply(&next, &busy)), Next::None));
    assert_eq!(preview.deadline(), Some(at(since + 1)));
    let retry = exchange(preview.fire(at(since + 1)), files::PIECE);
    assert!(matches!(preview.heard(at(since + 1), reply(&retry, &piece(last))), Next::Show(_)));
}

fn refused(preview: &mut Preview, report: fetch::Report, expected: Why) {
    let Next::Refused(why) = preview.heard(Time::ZERO, report) else { panic!("expected a refusal") };
    assert_eq!(why, expected);
    assert!(!why.words().contains(TITLE), "neither name nor partial bytes cross the refusal boundary");
    assert!(preview.visit.is_none());
    assert_eq!(preview.deadline(), None);
}

#[test]
fn a_drop_unknown_refusal_or_loss_after_a_piece_releases_nothing() {
    let (first, _) = pieces(&long_html());
    for (answer, why) in [
        (Some(file(w::HandedFileResult::Dropped)), Why::Dropped),
        (Some(file(w::HandedFileResult::Unknown)), Why::Unknown),
        (Some(no_value(j::ReadNone::Unknown)), Why::Unknown),
        (Some(no_value(j::ReadNone::Refused)), Why::Unavailable),
        (Some(no_value(j::ReadNone::Gone)), Why::Unavailable),
        (None, Why::Lost),
    ] {
        let (mut preview, read) = open("", None);
        let next = exchange(preview.heard(Time::ZERO, reply(&read, &piece(first.clone()))), files::PIECE);
        let report = answer.map_or(fetch::Report::Failed { exchange: next.id }, |value| reply(&next, &value));
        refused(&mut preview, report, why);
    }
    assert_eq!(Why::Unknown.words(), "This file is not available.");
    assert_eq!(Why::Dropped.words(), "This file is no longer kept.");
}

#[test]
fn a_numbered_file_must_agree_at_every_piece_within_the_browser_bound_and_match_its_digest() {
    let (first, last) = pieces(&long_html());
    for changed in [
        w::HandedFilePiece { name: b"other.html".as_slice().into(), ..last.clone() },
        w::HandedFilePiece { size: last.size + 1, ..last.clone() },
        w::HandedFilePiece { sha256: [0; 32], ..last.clone() },
        w::HandedFilePiece { from: last.from - 1, ..last.clone() },
        w::HandedFilePiece { bytes: Box::new([]), ..last.clone() },
        w::HandedFilePiece { bytes: vec![b'x'; last.bytes.len()].into(), ..last.clone() },
    ] {
        let (mut preview, read) = open("", None);
        let next = exchange(preview.heard(Time::ZERO, reply(&read, &piece(first.clone()))), files::PIECE);
        refused(&mut preview, reply(&next, &piece(changed)), Why::Unchecked);
    }
    let (mut preview, read) = open("", None);
    refused(&mut preview, reply(&read, &piece(w::HandedFilePiece { size: FILE_BYTES + 1, ..first })), Why::Past);
}

#[test]
fn only_the_verified_html_name_with_supported_utf8_content_can_show() {
    for (name, bytes, why) in [
        ("demo.html.txt", HTML, Why::NotHtml),
        ("demo.htm", HTML, Why::NotHtml),
        ("demo.html", b"<p>\xff</p>".as_slice(), Why::Unsupported),
        ("demo.html", b"<main><p>Unbalanced</main>".as_slice(), Why::Unsupported),
    ] {
        let (mut preview, read) = open("", None);
        refused(&mut preview, reply(&read, &piece(whole(name, bytes))), why);
    }
    let (mut preview, read) = open("", None);
    let wrong = w::HandedFilePiece { sha256: [0; 32], ..whole("demo.txt", HTML) };
    refused(&mut preview, reply(&read, &piece(wrong)), Why::Unchecked);
}

#[test]
fn departure_discards_a_partial_read_or_busy_retry_and_restore_asks_from_zero() {
    let (first, last) = pieces(&long_html());
    for waiting in [false, true] {
        let (mut preview, read) = open("", None);
        let next = exchange(preview.heard(Time::ZERO, reply(&read, &piece(first.clone()))), files::PIECE);
        if waiting {
            assert!(matches!(preview.heard(Time::ZERO, reply(&next, &no_value(j::ReadNone::Busy))), Next::None));
            assert_eq!(preview.deadline(), Some(at(1)));
        }
        let Next::Clear { abandon } = preview.leave() else { panic!("departure clears the page") };
        assert_eq!(abandon, (!waiting).then_some(next.id));
        assert_eq!(preview.deadline(), None);
        assert!(matches!(preview.fire(at(1)), Next::None));
        assert!(matches!(preview.heard(at(1), reply(&next, &piece(last.clone()))), Next::None));
        let restored = exchange(preview.enter(), 0);
        assert!(matches!(preview.heard(at(1), reply(&next, &piece(last.clone()))), Next::None));
        assert!(matches!(preview.fire(at(1)), Next::None));
        let new = piece(whole(TITLE, HTML));
        assert!(matches!(preview.heard(at(1), reply(&restored, &new)), Next::Show(_)));
    }
}
