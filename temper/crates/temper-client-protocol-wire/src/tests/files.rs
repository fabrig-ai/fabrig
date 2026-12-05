//! The file transfer records (temper/docs/design/domain/copies/files.md, 3.1 and 5.1).
use crate::{CLIENT_SCHEMA, v1 as w};
use skein_codec::{
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, Reader};
use w::Record;

// Ceilings from client-wire-v1.schema.
const NAME_BYTES: usize = 128;
const PIECE_BYTES: usize = 65_536;
const REFUSAL_BYTES: usize = 1_024;
const SENT_LINES: u64 = 80;
const HANDED_LINES: u64 = 64;
const SENT_HISTORY: u64 = 64; // Sent record ceiling (domain/copies/files.md, 3.5).
const FIRST_WAITING: u64 = SENT_HISTORY + 1;
const TASK: u64 = u64::MAX;
const NUMBER: u64 = u64::MAX - 1;
const SIZE: u32 = u32::MAX;
const FROM: u32 = SIZE - 65_536;
const SHA256: [u8; 32] = [7; 32];

#[test]
fn chat_file_requests_round_trip_at_their_wire_bounds() {
    let limits = &w::CEILINGS;
    for request in [
        w::Request::SendFile(w::SendFile {
            task: TASK,
            name: Box::new([0xff; NAME_BYTES]),
            size: SIZE,
            sha256: SHA256,
        }),
        w::Request::FilePiece(w::FilePiece {
            task: TASK,
            number: NUMBER,
            offset: FROM,
            bytes: skein_lib::bytes::zeroed(PIECE_BYTES),
        }),
    ] {
        let record = w::Requesting { request };
        let encoded = record.encode(limits).unwrap();
        assert_eq!(crate::decode_requesting(&encoded, limits), Some(record));
    }
}

#[test]
fn chat_file_request_fields_refuse_one_byte_over_bound() {
    let limits = &w::CEILINGS;
    for (request, path) in [
        (
            w::Request::SendFile(w::SendFile {
                task: TASK,
                name: Box::new([0xff; NAME_BYTES + 1]),
                size: SIZE,
                sha256: SHA256,
            }),
            w::paths::SEND_FILE_NAME,
        ),
        (
            w::Request::FilePiece(w::FilePiece {
                task: TASK,
                number: NUMBER,
                offset: FROM,
                bytes: skein_lib::bytes::zeroed(PIECE_BYTES + 1),
            }),
            w::paths::FILE_PIECE_BYTES,
        ),
    ] {
        let Err(problem) = (w::Requesting { request }).encode(limits) else {
            panic!("one byte over the ceiling for {} encoded", path.name());
        };
        assert_eq!(problem, path.problem(skein_codec::Reason::Bound));
    }
}

#[test]
fn chat_file_outcomes_round_trip_at_their_wire_bounds() {
    let limits = &w::CEILINGS;
    for outcome in [
        w::Outcome::FileSent(w::FileSent { task: TASK, number: NUMBER, received: SIZE, admitted: true }),
        w::Outcome::FileRefused(w::FileRefused { words: Box::new([b'r'; REFUSAL_BYTES]) }),
    ] {
        let record = w::Answer { outcome };
        let encoded = record.encode(limits).unwrap();
        let mut reader = Reader::new(&encoded);
        assert_eq!(w::Answer::decode(limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }
}

#[test]
fn handed_file_read_round_trips_with_task_number_and_offset() {
    let limits = &w::CEILINGS;
    let record = w::Reading { read: w::Read::HandedFile(w::HandedFileRead { task: TASK, number: NUMBER, from: FROM }) };
    assert_eq!(crate::decode_reading(&record.encode(limits).unwrap(), limits), Some(record));
}

#[test]
fn handed_file_results_round_trip_at_their_wire_bounds() {
    let limits = &w::CEILINGS;
    for result in [
        w::HandedFileResult::Piece(w::HandedFilePiece {
            name: Box::new([0xff; NAME_BYTES]),
            size: SIZE,
            sha256: SHA256,
            from: FROM,
            bytes: skein_lib::bytes::zeroed(PIECE_BYTES),
        }),
        w::HandedFileResult::Dropped,
        w::HandedFileResult::Unknown,
    ] {
        let record = w::HandedFileAnswer { result };
        let encoded = record.encode(limits).unwrap();
        let mut reader = Reader::new(&encoded);
        assert_eq!(w::HandedFileAnswer::decode(limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }
}

#[test]
fn copy_file_lists_round_trip_at_their_wire_bounds() {
    let limits = &w::CEILINGS;
    let mut answer = super::work::copy_answer();
    answer.sent_files = skein_lib::List::with_capacity(u32::try_from(SENT_LINES).unwrap());
    answer.handed_files = skein_lib::List::with_capacity(u32::try_from(HANDED_LINES).unwrap());
    for number in (1..=SENT_LINES).rev() {
        // The waiting and incoming rows precede the handed-to-worker record.
        let state = match number {
            SENT_LINES => w::SentFileState::Incoming(w::SentIncoming { received: FROM }),
            FIRST_WAITING..SENT_LINES => w::SentFileState::Waiting,
            _ => w::SentFileState::Sent(w::SentReached { run: u64::MAX }),
        };
        answer
            .sent_files
            .push(w::SentFileLine {
                number,
                name: Box::new([b's'; NAME_BYTES]),
                size: SIZE,
                sha256: SHA256,
                at: u64::MAX - number,
                state,
            })
            .unwrap();
    }
    for number in (1..=HANDED_LINES).rev() {
        answer
            .handed_files
            .push(w::HandedFileLine {
                number,
                name: Box::new([b'h'; NAME_BYTES]),
                size: SIZE,
                sha256: SHA256,
                run: u64::MAX,
                at: u64::MAX - number,
            })
            .unwrap();
    }
    assert_eq!(crate::decode_copy_answer(&answer.encode(limits).unwrap(), limits), Some(answer));
}

#[test]
fn copy_answers_from_the_previous_layout_default_both_lists() {
    const EMPTY_LIST_BYTES: usize = size_of::<u32>(); // client-wire-v1.schema's list length prefix.
    let (before, files) = CLIENT_SCHEMA.split_once(" sent_files:").expect("start of the copy file lists");
    let (_, after) = files.split_once('}').expect("end of the copy answer");
    let previous = skein_lib::bytes::concat(&[before.as_bytes(), b" }", after.as_bytes()]);
    let old = schema::parse(&previous).expect("layout without the file lists");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current client wire");
    let name = b"CopyAnswer";
    let old_root = old.root(name, None).unwrap();
    let current_root = current.root(name, None).unwrap();
    let to_old = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let to_current = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let answer = super::work::copy_answer();
    let encoded = answer.encode(&w::CEILINGS).unwrap();
    let mut workspace = Workspace::new();
    let mut prior = Buffer::with_capacity(u32::try_from(encoded.len()).unwrap());
    assert!(workspace.fit(&to_old));
    to_old.convert(&encoded, &mut prior, &mut workspace).unwrap();
    assert_eq!(encoded.len() - prior.as_slice().len(), 2 * EMPTY_LIST_BYTES);
    let mut received = Buffer::with_capacity(u32::try_from(encoded.len()).unwrap());
    assert!(workspace.fit(&to_current));
    to_current.convert(prior.as_slice(), &mut received, &mut workspace).unwrap();
    assert_eq!(crate::decode_copy_answer(received.as_slice(), &w::CEILINGS), Some(answer));
}
