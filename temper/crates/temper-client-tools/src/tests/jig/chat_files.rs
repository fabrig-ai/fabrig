use crate::tests::fixtures as f;
use jig_client::{Ask, Readable, Readout, contract as c};
use skein_lib::{Duration, List};
use temper_client_domain_forge::forge::files;
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

// A full two pieces and a short tail. SHA-256 of SIZE bytes of 0xa5.
const SIZE: usize = 150_000;
const FILE: &[u8] = &[0xa5; SIZE];
const SHA: [u8; 32] = [
    0x7e, 0xea, 0x1c, 0x7d, 0x66, 0xde, 0xec, 0xa3, 0xee, 0xd8, 0xc1, 0x37, 0x82, 0xbf, 0x00, 0x69, 0xbd, 0x82, 0x2e,
    0xc7, 0x22, 0x8d, 0xd5, 0x09, 0x3f, 0x5b, 0xe6, 0x74, 0xa6, 0xe4, 0xb6, 0x47,
];
const PIECE: usize = 65_536; // copies/files.md, 3.1 and 5.1
const START: usize = 0;
const TAIL: usize = 131_072;
const ENDS: [(usize, usize); 3] = [(START, PIECE), (PIECE, TAIL), (TAIL, SIZE)];
const NAME: &[u8] = b"shot.png";
const FIRST: u64 = 1;
const SECOND: u64 = 2;
const FIRST_MESSAGE: u64 = 1;
const FILE_OUT: &[&str] = &["task", "file", "41", "1", "--out", "output.png"];
const FILE_READ: &[&str] = &["task", "file", "41", "1"];
const FILES_ONLY: &[&str] = &["task", "message", "41", "--file", "one/a.txt", "--file", "two/b.txt", "--key", "files"];

fn file_ask(root: &f::Harness, call: u32) -> w::Request {
    let Ask::Family { scope: c::Scope::Deployment, record } = &root.sends[&call].2 else {
        panic!("a forge file request")
    };
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    wire::decode_requesting(&record.bytes, &w::CEILINGS).expect("decodable file request").request
}

fn sent(root: &mut f::Harness, call: u32, number: u64, received: usize, admitted: bool) {
    root.answer_file_request(
        call,
        w::Outcome::FileSent(w::FileSent {
            task: f::TASK,
            number,
            received: u32::try_from(received).expect("fixture file size"),
            admitted,
        }),
    );
}

#[test]
fn a_message_sends_file_pieces_before_its_words() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit_message_files(
        &["task", "message", "41", "Use this", "--file", "pics/shot.png", "--key", "shot"],
        Box::new([FILE.into()]),
    );
    assert_eq!(
        file_ask(&root, call),
        w::Request::SendFile(w::SendFile {
            task: f::TASK,
            name: NAME.into(),
            size: u32::try_from(SIZE).unwrap(),
            sha256: SHA,
        })
    );
    let mut last_key = root.sent_name(call);
    sent(&mut root, call, FIRST, START, false);
    for (from, end) in ENDS {
        assert_eq!(
            file_ask(&root, call),
            w::Request::FilePiece(w::FilePiece {
                task: f::TASK,
                number: FIRST,
                offset: u32::try_from(from).unwrap(),
                bytes: FILE[from..end].into(),
            })
        );
        assert!(!root.reads.contains_key(&call), "words wait for admission");
        assert_ne!(root.sent_name(call), last_key, "each piece has its own request key");
        last_key = root.sent_name(call);
        sent(&mut root, call, FIRST, end, end == SIZE);
    }
    root.serve(call, f::task_result(f::offered(&[c::ActKind::Message])));
    let Ask::Jig(ask) = &root.sends[&call].2 else { panic!("message after admission") };
    let c::Ask::Message { task, words, .. } = ask.as_ref() else { panic!("message after admission") };
    assert_eq!((*task, words.bytes()), (f::TASK, b"Use this".as_slice()));
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Said { task: f::TASK, message: FIRST_MESSAGE }));
    let printed = root.answer(call).expect("message answer");
    assert_eq!(
        (printed.status, printed.stdout.as_ref()),
        (0, b"sent file 1: shot.png, 150000 bytes\ndone: task 41, message\n".as_slice())
    );
}

#[test]
fn files_without_words_are_sent_in_argument_order() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit_message_files(FILES_ONLY, Box::new([Box::new([]), Box::new([])]));
    for (number, name) in [(FIRST, b"a.txt"), (SECOND, b"b.txt")] {
        let w::Request::SendFile(file) = file_ask(&root, call) else { panic!("an empty file starts admitted") };
        assert_eq!((file.name.as_ref(), file.size), (name.as_slice(), 0));
        sent(&mut root, call, number, START, true);
    }
    let printed = root.answer(call).expect("file-only answer");
    assert_eq!(
        (printed.status, printed.stdout.as_ref()),
        (0, b"sent file 1: a.txt, 0 bytes\nsent file 2: b.txt, 0 bytes\n".as_slice())
    );
    assert!(!root.reads.contains_key(&call) && !root.sends.contains_key(&call), "no words at all");
}

#[test]
fn a_refused_file_keeps_prior_receipts_and_stops_words() {
    let argv = ["task", "message", "41", "Use these", "--file", "one/a.txt", "--file", "two/b.txt", "--key", "files"];
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit_message_files(&argv, Box::new([Box::new([]), b"too many".as_slice().into()]));
    sent(&mut root, call, FIRST, START, true);
    root.answer_file_request(
        call,
        w::Outcome::FileRefused(w::FileRefused { words: b"the chat's waiting files are full".as_slice().into() }),
    );
    let printed = root.answer(call).expect("file refusal ends the call");
    assert_eq!(printed.status, 2);
    assert_eq!(printed.stdout.as_ref(), b"sent file 1: a.txt, 0 bytes\n");
    assert_eq!(printed.stderr.as_ref(), b"b.txt: the chat's waiting files are full\n");
    assert!(!root.reads.contains_key(&call) && !root.sends.contains_key(&call), "no subsequent act");
}

#[test]
fn invalid_names_refuse_before_sending_even_the_first_file() {
    const TASK: &str = "5";
    const HIDDEN: &str = "dir/.hidden";
    const CONTROL: &str = "dir/a\u{85}b";
    const OVER_NAME_BYTES: usize = 129; // One past the engine's 128-byte name limit.
    let long = "a".repeat(OVER_NAME_BYTES);
    for paths in [&[HIDDEN][..], &["one/a.txt", HIDDEN], &["one/a.txt", &long], &["one/a.txt", CONTROL]] {
        let mut root = f::signed_in(f::PARTY);
        let mut argv = List::uncapped();
        for word in ["task", "message", TASK, "--key", "files"] {
            argv.push(word).expect("message arguments");
        }
        let mut data = List::uncapped();
        for &path in paths {
            argv.push("--file").expect("file flag");
            argv.push(path).expect("file path");
            data.push(b"file data".as_slice().into()).expect("file data");
        }
        let call = root.submit_message_files(argv.as_slice(), data.into_boxed());
        assert!(root.nothing_sent() && root.reads.is_empty() && root.family_reads.is_empty(), "{paths:?}");
        let printed = root.answer(call).expect("invalid name ends the call");
        assert_eq!(printed.status, 1, "{paths:?}");
        assert!(printed.stdout.is_empty(), "{paths:?}");
        assert_eq!(printed.stderr.strip_suffix(b"\n"), Some(files::NAME_RULE), "{paths:?}");
    }
}

fn read_piece(root: &mut f::Harness, call: u32, from: usize, result: w::HandedFileResult) {
    let (_, Readable::Family { record, scope: c::Scope::Deployment, .. }) = &root.family_reads[&call] else {
        panic!("a handed file read")
    };
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(
        wire::decode_reading(&record.bytes, &w::CEILINGS),
        Some(w::Reading {
            read: w::Read::HandedFile(w::HandedFileRead {
                task: f::TASK,
                number: FIRST,
                from: u32::try_from(from).unwrap()
            }),
        })
    );
    let record = w::HandedFileAnswer { result }.encode(&w::CEILINGS).expect("fixture answer");
    root.serve_readout(call, Readout::Family { family: wire::FORGE, record: Some(record) });
}

fn piece(from: usize, bytes: &[u8]) -> w::HandedFilePiece {
    w::HandedFilePiece {
        name: NAME.into(),
        size: u32::try_from(SIZE).unwrap(),
        sha256: SHA,
        from: u32::try_from(from).unwrap(),
        bytes: bytes.into(),
    }
}

#[test]
fn a_handed_file_is_read_whole_to_raw_stdout() {
    let (mut root, call) = f::read_call(FILE_READ);
    for (from, end) in ENDS {
        read_piece(&mut root, call, from, w::HandedFileResult::Piece(piece(from, &FILE[from..end])));
    }
    let printed = root.answer(call).expect("whole file");
    assert_eq!((printed.status, printed.stdout.as_ref()), (0, FILE));
}

#[test]
fn a_missing_handed_file_explains_why_with_no_bytes() {
    for (result, words) in [
        (w::HandedFileResult::Dropped, b"handed file 1 of task 41 is no longer kept\n".as_slice()),
        (w::HandedFileResult::Unknown, b"task 41 handed no file 1\n".as_slice()),
    ] {
        let (mut root, call) = f::read_call(FILE_READ);
        read_piece(&mut root, call, START, result);
        let printed = root.answer(call).expect("the read refuses");
        assert_eq!((printed.status, printed.stdout.as_ref(), printed.stderr.as_ref()), (2, b"".as_slice(), words));
    }
}

#[test]
fn a_file_with_a_wrong_digest_writes_nothing() {
    const WRONG_SHA: [u8; 32] = [0; 32];
    let (mut root, call) = f::read_call(FILE_OUT);
    for (from, end) in ENDS {
        let wrong = w::HandedFilePiece { sha256: WRONG_SHA, ..piece(from, &FILE[from..end]) };
        read_piece(&mut root, call, from, w::HandedFileResult::Piece(wrong));
    }
    let printed = root.answer(call).expect("a digest refusal");
    assert_eq!(printed.file, crate::jig::FileEnd::Keep);
    assert_eq!(
        (printed.status, printed.stdout.as_ref(), printed.stderr.as_ref()),
        (2, b"".as_slice(), b"handed file 1's bytes don't match its SHA-256\n".as_slice())
    );
}

// One full piece and a short tail. SHA-256 of TWO_PIECE_SIZE bytes of 0xa5.
const TWO_PIECE_SIZE: usize = 70_000;
const TWO_PIECE_FILE: &[u8] = &[0xa5; TWO_PIECE_SIZE];
const TWO_PIECE_SHA: [u8; 32] = [
    0x13, 0x94, 0x98, 0x76, 0x02, 0x95, 0x49, 0xcf, 0x4a, 0x1e, 0x23, 0x73, 0xdd, 0xb9, 0xe4, 0x07, 0xb8, 0x34, 0xf1,
    0x50, 0xb1, 0x8a, 0x90, 0xfc, 0xe6, 0x43, 0x77, 0x52, 0x9d, 0x89, 0x78, 0xfb,
];
const RETRY_DELAY: Duration = Duration::from_secs(1); // copies/files.md, 5.3
const JUST_BEFORE_RETRY: Duration = Duration::from_millis(999); // 1 ms before the retry.
const SHORT_WAIT: Duration = Duration::from_millis(1_500); // Room for just one retry.
const BUSY: Readout = Readout::Jig(c::ReadResult::None(c::ReadNone::Busy));

fn two_piece_read(argv: &[&str]) -> (f::Harness, u32) {
    let mut root = f::signed_in(f::PARTY);
    root.limits.tools.wait = SHORT_WAIT;
    let call = root.submit(argv);
    read_piece(&mut root, call, START, two_piece(START, PIECE));
    (root, call)
}

fn two_piece(from: usize, end: usize) -> w::HandedFileResult {
    w::HandedFileResult::Piece(w::HandedFilePiece {
        size: u32::try_from(TWO_PIECE_SIZE).unwrap(),
        sha256: TWO_PIECE_SHA,
        ..piece(from, &TWO_PIECE_FILE[from..end])
    })
}

fn fire_at(root: &mut f::Harness, call: u32, since_start: Duration) {
    root.now = skein_lib::Time::ZERO.saturating_add(since_start);
    root.serving = Some(call);
    root.fire();
    root.serving = None;
}

fn no_read(root: &f::Harness, call: u32) -> bool {
    !root.family_reads.contains_key(&call) && !root.reads.contains_key(&call)
}

#[test]
fn a_busy_later_piece_retries_at_the_same_offset() {
    let (mut root, call) = two_piece_read(FILE_READ);
    let second_read = root.family_reads[&call].clone();
    root.serve_readout(call, BUSY);
    assert!(root.answer(call).is_none() && no_read(&root, call), "no output or read on busy");
    assert_eq!(crate::root::next_deadline(&root.root), root.now.checked_add(RETRY_DELAY));

    fire_at(&mut root, call, JUST_BEFORE_RETRY);
    assert!(root.answer(call).is_none() && no_read(&root, call), "no early output or read");
    fire_at(&mut root, call, RETRY_DELAY);
    let retry = &root.family_reads[&call];
    assert_ne!(retry.0, second_read.0, "retry has its own read token");
    assert_eq!(retry.1, second_read.1);
    assert!(root.answer(call).is_none(), "nothing printed before the final piece");

    read_piece(&mut root, call, PIECE, two_piece(PIECE, TWO_PIECE_SIZE));
    let printed = root.answer(call).expect("whole file");
    assert_eq!((printed.status, printed.stdout.as_ref()), (0, TWO_PIECE_FILE));
}

#[test]
fn a_busy_download_expires_without_writing_any_bytes() {
    for argv in [FILE_READ, FILE_OUT] {
        let (mut root, call) = two_piece_read(argv);
        let end = root.now.checked_add(root.limits.tools.wait);
        root.serve_readout(call, BUSY);
        fire_at(&mut root, call, RETRY_DELAY);
        root.serve_readout(call, BUSY);
        assert_eq!(crate::root::next_deadline(&root.root), end, "the retry is capped at the original wait");
        assert!(root.answer(call).is_none() && no_read(&root, call));

        fire_at(&mut root, call, SHORT_WAIT);
        let printed = root.answer(call).expect("busy ends the call at its deadline");
        assert_eq!(printed.file, crate::jig::FileEnd::Keep);
        assert_eq!((printed.status, printed.stdout.as_ref(), printed.stderr.as_ref()), (1, &b""[..], &b"busy\n"[..]));
        assert!(no_read(&root, call), "no retry at the deadline");
        assert_eq!(crate::root::next_deadline(&root.root), None);
    }
}

#[test]
fn a_download_read_limit_is_reported_without_waiting() {
    let (mut root, call) = f::read_call(FILE_READ);
    root.serve_readout(call, Readout::Limit);
    let printed = root.answer(call).expect("local read limit ends the call");
    assert_eq!(printed.status, 1);
    assert!(printed.stdout.is_empty());
    assert_eq!(printed.stderr.as_ref(), b"read table limit\n");
    assert_eq!(crate::root::next_deadline(&root.root), None);
}
