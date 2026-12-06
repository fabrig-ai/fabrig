//! The chat files protocol (temper/docs/design/client/forge/files.md, 5).
use super::fixtures as f;
use crate::forge::files::{self, Download, Reply, Step, Taken};
use jig_client::{Answered, Family, Outcome, Readable, contract as c};
use skein_lib::{Writer, sha256, usize_of};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

const TASK: u64 = 3;
const SENT: u64 = 7;
const HANDED: u64 = 2;
const NAME: &[u8] = b"a.txt";
const PIECE_END: u32 = 65_536; // One piece of either file (design §1).
const SEND_SIZE: u32 = 100_000;
const HANDED_SIZE: u32 = 70_000;
const ROOT_BOUND: u32 = 1_048_576;
const FIRST: Step = Step::Piece { number: SENT, offset: 0 };
const LAST: Step = Step::Piece { number: SENT, offset: PIECE_END };

fn contents(size: u32) -> Box<[u8]> {
    let mut bytes = skein_lib::bytes::zeroed(usize_of(size));
    bytes[usize_of(PIECE_END)..].fill(b'z');
    bytes
}

fn trailing(record: &[u8]) -> Box<[u8]> {
    let mut bytes = Writer::new(record.len().checked_add(1).unwrap());
    bytes.put(record).unwrap();
    bytes.put(&[0]).unwrap();
    bytes.finish()
}

#[test]
fn named_keeps_the_engine_rule() {
    const NAME_MAX: usize = 128;
    for (name, valid) in [
        (b"a".as_slice(), true),
        (b"report.pdf", true),
        ("é.txt".as_bytes(), true),
        (&[b'a'; NAME_MAX], true),
        (b"", false),
        (&[b'a'; NAME_MAX + 1], false),
        (b".hidden", false),
        (b"a/b", false),
        (b"a\0b", false),
        (b"a\x1fb", false),
        (b"a\x7fb", false),
        ("a\u{85}b".as_bytes(), false),
        (&[0xff], false),
    ] {
        assert_eq!(files::named(name), valid, "name {name:?}");
    }
}

#[test]
fn name_rule_is_the_engines_text() {
    assert_eq!(
        files::NAME_RULE,
        b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'"
    );
}

#[test]
fn piece_end_clamps_to_size_and_saturates() {
    const SHORT: u32 = 10;
    const SEVERAL_PIECES: u32 = 200_000;
    const THIRD_PIECE: u32 = 131_072;
    const TWO_AND_TAIL: u32 = 140_000;
    for (offset, size, end) in [
        (0, 0, 0),
        (0, SHORT, SHORT),
        (0, SEVERAL_PIECES, PIECE_END),
        (THIRD_PIECE, TWO_AND_TAIL, TWO_AND_TAIL),
        (u32::MAX - 1, u32::MAX, u32::MAX),
    ] {
        assert_eq!(files::piece_end(offset, size), end, "from {offset} of {size}");
    }
}

#[test]
fn send_steps_request_the_start_and_exact_piece_bytes() {
    let bytes = contents(SEND_SIZE);
    let sha256 = sha256::digest(&bytes);
    for (step, end, request) in [
        (Step::Start, 0, w::Request::SendFile(w::SendFile { task: TASK, name: NAME.into(), size: SEND_SIZE, sha256 })),
        (
            FIRST,
            PIECE_END,
            w::Request::FilePiece(w::FilePiece {
                task: TASK,
                number: SENT,
                offset: 0,
                bytes: bytes[..usize_of(PIECE_END)].into(),
            }),
        ),
        (
            LAST,
            SEND_SIZE,
            w::Request::FilePiece(w::FilePiece {
                task: TASK,
                number: SENT,
                offset: PIECE_END,
                bytes: bytes[usize_of(PIECE_END)..].into(),
            }),
        ),
    ] {
        assert!(step.request(TASK, NAME, &bytes, sha256) == request, "request at {step:?}");
        assert_eq!(step.reaches(SEND_SIZE), end);
    }
}

fn family(outcome: w::Outcome) -> Family {
    Family { family: f::FORGE, version: wire::CLIENT_VERSION, bytes: wire::answer(&w::Answer { outcome }) }
}

fn answer(outcome: w::Outcome) -> Outcome {
    Outcome::Answered(Answered::Family(family(outcome)))
}

fn ack(received: u32, admitted: bool) -> w::FileSent {
    w::FileSent { task: TASK, number: SENT, received, admitted }
}

#[test]
fn send_accepts_acknowledgements_that_fit() {
    for (step, size, ack, reply) in [
        (Step::Start, SEND_SIZE, ack(0, false), Reply::Next(FIRST)),
        (FIRST, SEND_SIZE, ack(PIECE_END, false), Reply::Next(LAST)),
        (LAST, SEND_SIZE, ack(SEND_SIZE, true), Reply::Admitted { number: SENT }),
        (Step::Start, 0, ack(0, true), Reply::Admitted { number: SENT }),
    ] {
        assert_eq!(
            step.reply(TASK, size, &answer(w::Outcome::FileSent(ack)), &w::CEILINGS),
            reply,
            "{step:?} of {size}"
        );
    }
}

#[test]
fn send_rejects_acknowledgements_that_do_not_fit() {
    const OTHER_TASK: u64 = 4;
    const OTHER_SENT: u64 = 8;
    const SECOND_FULL_END: u32 = 131_072;
    for (step, ack) in [
        (Step::Start, w::FileSent { task: OTHER_TASK, ..ack(0, false) }),
        (Step::Start, w::FileSent { number: 0, ..ack(0, false) }),
        (Step::Start, ack(1, false)),
        (LAST, w::FileSent { number: OTHER_SENT, ..ack(SEND_SIZE, true) }),
        (LAST, ack(SECOND_FULL_END, true)),
        (LAST, ack(SECOND_FULL_END, false)),
        (FIRST, ack(PIECE_END, true)),
        (LAST, ack(SEND_SIZE, false)),
    ] {
        let label = (step, ack.received, ack.admitted, ack.number, ack.task);
        assert_eq!(
            step.reply(TASK, SEND_SIZE, &answer(w::Outcome::FileSent(ack)), &w::CEILINGS),
            Reply::Unexpected,
            "{label:?}"
        );
    }
}

#[test]
fn send_keeps_the_engines_refusal_words() {
    let words = b"not allowed\xff".as_slice();
    let outcome = answer(w::Outcome::FileRefused(w::FileRefused { words: words.into() }));
    assert_eq!(Step::Start.reply(TASK, SEND_SIZE, &outcome, &w::CEILINGS), Reply::Refused { words: words.into() });
}

#[test]
fn send_reads_the_forges_unknown_answer() {
    assert_eq!(Step::Start.reply(TASK, SEND_SIZE, &answer(w::Outcome::Unknown), &w::CEILINGS), Reply::Unknown);
}

#[test]
fn send_leaves_other_outcomes_to_the_caller() {
    let valid = family(w::Outcome::FileSent(ack(0, false)));
    let limits = w::Limits { file_refused_words: 1, ..w::CEILINGS };
    for outcome in [
        answer(w::Outcome::Dismissed),
        Outcome::Answered(Answered::Family(Family { family: f::FORGE + 1, ..valid.clone() })),
        Outcome::Answered(Answered::Family(Family { version: wire::CLIENT_VERSION + 1, ..valid.clone() })),
        Outcome::Answered(Answered::Family(Family { bytes: Box::default(), ..valid.clone() })),
        Outcome::Answered(Answered::Family(Family { bytes: trailing(&valid.bytes), ..valid })),
        answer(w::Outcome::FileRefused(w::FileRefused { words: b"no".as_slice().into() })),
        Outcome::Lost,
        Outcome::Unknown,
        Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None })),
    ] {
        assert_eq!(Step::Start.reply(TASK, SEND_SIZE, &outcome, &limits), Reply::Other, "{outcome:?}");
    }
}

fn line(bytes: &[u8]) -> w::HandedFileLine {
    w::HandedFileLine {
        number: HANDED,
        name: NAME.into(),
        size: u32::try_from(bytes.len()).unwrap(),
        sha256: sha256::digest(bytes),
        run: 1,
        at: 0,
    }
}

fn piece(line: &w::HandedFileLine, from: u32, bytes: &[u8]) -> w::HandedFilePiece {
    w::HandedFilePiece { name: line.name.clone(), size: line.size, sha256: line.sha256, from, bytes: bytes.into() }
}

fn record(result: w::HandedFileResult) -> Box<[u8]> {
    w::HandedFileAnswer { result }.encode(&w::CEILINGS).unwrap()
}

fn take(download: &mut Download, piece: w::HandedFilePiece) -> Taken {
    download.take(&record(w::HandedFileResult::Piece(piece)), &w::CEILINGS)
}

fn assert_read(download: &Download, from: u32) {
    assert_eq!(download.taken(), from);
    let Readable::Family { scope, window, record } = download.read() else { panic!("a family read") };
    assert_eq!(scope, c::Scope::Deployment);
    assert_eq!(window, c::Window { rows: 1, after: None });
    assert_eq!((record.family, record.version), (f::FORGE, wire::CLIENT_VERSION));
    let expected = w::Read::HandedFile(w::HandedFileRead { task: TASK, number: HANDED, from });
    assert_eq!(wire::decode_reading(&record.bytes, &w::CEILINGS), Some(w::Reading { read: expected }));
}

#[test]
fn listed_download_reads_and_assembles_pieces_in_order() {
    let bytes = contents(HANDED_SIZE);
    let line = line(&bytes);
    let mut download = Download::listed(TASK, &line, Some(ROOT_BOUND)).unwrap();
    assert_read(&download, 0);
    let (first, last) = bytes.split_at_checked(usize_of(PIECE_END)).unwrap();
    assert_eq!(take(&mut download, piece(&line, 0, first)), Taken::More);
    assert_read(&download, PIECE_END);
    assert!(
        take(&mut download, piece(&line, PIECE_END, last)) == Taken::Whole { name: NAME.into(), bytes },
        "the entire checked file"
    );
}

#[test]
fn listed_download_checks_the_size_at_its_bound() {
    let line = line(b"z");
    for (bound, allowed) in [(1, true), (0, false)] {
        assert_eq!(Download::listed(TASK, &line, Some(bound)).is_some(), allowed, "bound {bound}");
    }
}

#[test]
fn an_empty_download_is_whole_at_its_first_piece() {
    let mut download = Download::numbered(TASK, HANDED, Some(0));
    assert_eq!(
        take(&mut download, piece(&line(b""), 0, b"")),
        Taken::Whole { name: NAME.into(), bytes: Box::default() }
    );
}

#[test]
fn numbered_download_refuses_a_first_size_past_its_bound() {
    let mut download = Download::numbered(TASK, HANDED, Some(0));
    assert_eq!(take(&mut download, piece(&line(b"z"), 0, b"z")), Taken::Past);
    assert_eq!(download.taken(), 0);
}

fn different_identity(piece: &w::HandedFilePiece, larger: &[u8]) -> [w::HandedFilePiece; 3] {
    [
        w::HandedFilePiece { name: b"b.txt".as_slice().into(), ..piece.clone() },
        w::HandedFilePiece { size: piece.size.checked_add(1).unwrap(), bytes: larger.into(), ..piece.clone() },
        w::HandedFilePiece { sha256: [0; 32], ..piece.clone() },
    ]
}

#[test]
fn numbered_download_binds_the_first_pieces_identity() {
    let bytes = contents(HANDED_SIZE);
    let line = line(&bytes);
    let (first, last) = bytes.split_at_checked(usize_of(PIECE_END)).unwrap();
    let longer = &bytes[usize_of(PIECE_END - 1)..];
    for wrong in different_identity(&piece(&line, PIECE_END, last), longer) {
        let mut download = Download::numbered(TASK, HANDED, None);
        let _first = take(&mut download, piece(&line, 0, first));
        assert_eq!(take(&mut download, wrong), Taken::Disagrees);
        assert_eq!(download.taken(), PIECE_END);
    }
}

#[test]
fn listed_download_rejects_pieces_that_disagree_with_its_line() {
    let bytes = contents(HANDED_SIZE);
    let line = line(&bytes);
    let first = &bytes[..usize_of(PIECE_END)];
    for wrong in different_identity(&piece(&line, 0, first), first) {
        let mut download = Download::listed(TASK, &line, None).unwrap();
        assert_eq!(take(&mut download, wrong), Taken::Disagrees);
        assert_eq!(download.taken(), 0);
    }
}

#[test]
fn download_requires_the_next_pieces_exact_offset_and_length() {
    let bytes = contents(HANDED_SIZE);
    let line = line(&bytes);
    let end = usize_of(PIECE_END);
    for (from, last) in [(0, &bytes[end..]), (PIECE_END, &bytes[end + 1..]), (PIECE_END, &bytes[end - 1..])] {
        let mut download = Download::listed(TASK, &line, None).unwrap();
        let _first = take(&mut download, piece(&line, 0, &bytes[..end]));
        assert_eq!(
            take(&mut download, piece(&line, from, last)),
            Taken::Disagrees,
            "from {from}, length {}",
            last.len()
        );
        assert_eq!(download.taken(), PIECE_END);
    }
}

#[test]
fn download_reads_dropped_and_unknown_records() {
    for (result, expected) in
        [(w::HandedFileResult::Dropped, Taken::Dropped), (w::HandedFileResult::Unknown, Taken::Unknown)]
    {
        let mut download = Download::numbered(TASK, HANDED, None);
        assert_eq!(download.take(&record(result), &w::CEILINGS), expected);
    }
}

#[test]
fn download_refuses_malformed_records() {
    let valid = record(w::HandedFileResult::Piece(piece(&line(b"zz"), 0, b"zz")));
    let extra = trailing(&valid);
    let limits = w::Limits { handed_file_piece_bytes: 1, ..w::CEILINGS };
    for (bytes, limits) in [(b"".as_slice(), &w::CEILINGS), (&*extra, &w::CEILINGS), (&*valid, &limits)] {
        let mut download = Download::numbered(TASK, HANDED, None);
        assert_eq!(download.take(bytes, limits), Taken::Malformed);
        assert_eq!(download.taken(), 0);
    }
}

#[test]
fn download_checks_the_digest_before_giving_any_bytes() {
    let mut bytes = contents(HANDED_SIZE);
    let line = line(&bytes);
    let mut download = Download::listed(TASK, &line, None).unwrap();
    bytes[0] = b'b';
    let (first, last) = bytes.split_at_checked(usize_of(PIECE_END)).unwrap();
    let _first = take(&mut download, piece(&line, 0, first));
    assert_eq!(take(&mut download, piece(&line, PIECE_END, last)), Taken::Sha256);
}
