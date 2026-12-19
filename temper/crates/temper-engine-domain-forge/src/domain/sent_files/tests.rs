//! A chat's sent files: what a start and a piece answer, what the waiting rows keep, and what a tell records.
#![expect(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::type_complexity,
    clippy::wildcard_enum_match_arm,
    reason = "ordinary test files are built in vectors and the requests a story raises are searched by shape"
)]
use super::*;
use crate::tests::{self, adopted, env};
use crate::{CopyTurn, Event};
use jig_domain_contract::{Up, topics::Up as TopicUp};

const TASK: u64 = 8;
const PERSON: u64 = 1;
const PIECE: usize = 65_536;
/// Three pieces, the last partial.
const SHOT: usize = 150_000;
const FILE_BYTES: u32 = 196_608;
const WAITING_BYTES: u32 = 327_680;
const INCOMING: Duration = Duration::from_secs(30);
const A: &[u8] = b"a.txt";
const B: &[u8] = b"b.txt";
const PNG: &[u8] = b"shot.png";
const NAME_WORDS: &[u8] =
    b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'";

fn shot() -> Vec<u8> {
    [vec![0x11; PIECE], vec![0x22; PIECE], vec![0x33; SHOT - 2 * PIECE]].concat()
}

fn size(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).expect("test sizes fit")
}

fn sent(number: u64, received: usize, admitted: bool) -> FileAnswer {
    FileAnswer::Sent { task: TASK, number, received: u32::try_from(received).expect("test sizes fit"), admitted }
}

fn refused(words: &[u8]) -> FileAnswer {
    FileAnswer::Refused(words.into())
}

fn waiting_words() -> Vec<u8> {
    format!("chat {TASK}'s waiting files would pass 2 files and 327680 bytes").into_bytes()
}

/// A domain keeping one chat's copy, and the chat's person sending to it.
struct Sending {
    d: Domain,
    env: Env<Limits>,
    chat: FileChat,
    key: u64,
    requests: Vec<Request>,
}

impl Sending {
    fn new() -> Self {
        let mut d = tests::domain();
        let repository = adopted();
        let copy =
            CopyRecord::new(TASK, crate::tag(repository.provider.forge, repository.provider.repository), [1; 32]);
        tests::outputs(&mut d, Event::Restore { record: Stored::Copy(Box::new(copy)) });
        let chat =
            FileChat { requester: PERSON, closed: false, during_turn: false, received: b"received".as_slice().into() };
        Self { d, env: env(), chat, key: 1, requests: Vec::new() }
    }

    fn upload_as(&mut self, person: Option<u64>, chat: Option<&FileChat>, upload: FileUpload) -> FileAnswer {
        let token = Token::new(self.key);
        self.key += 1;
        let mut out = Queue::uncapped();
        application(&mut self.d, &self.env, token, token, Duration::from_secs(60), person, upload, chat, &mut out);
        let requests = tests::collected(out);
        let answer = requests
            .iter()
            .find_map(|request| match request {
                Request::Save {
                    record: Stored::Application { outcome: ApplicationOutcome::File(answer), .. }, ..
                } => Some(answer.clone()),
                _ => None,
            })
            .expect("every upload is answered");
        self.requests.extend(requests.into_vec());
        answer
    }

    fn upload(&mut self, upload: FileUpload) -> FileAnswer {
        let chat = self.chat.clone();
        self.upload_as(Some(PERSON), Some(&chat), upload)
    }

    fn header(&mut self, name: &[u8], size: u32, sha256: [u8; 32]) -> FileAnswer {
        self.upload(FileUpload::Start(crate::SendFile { task: TASK, name: name.into(), size, sha256 }))
    }

    fn start(&mut self, name: &[u8], bytes: &[u8]) -> FileAnswer {
        self.header(name, size(bytes), sha256::digest(bytes))
    }

    fn piece(&mut self, number: u64, offset: usize, bytes: &[u8]) -> FileAnswer {
        self.upload(FileUpload::Piece(FilePiece {
            task: TASK,
            number,
            offset: u32::try_from(offset).expect("test offsets fit"),
            bytes: bytes.into(),
        }))
    }

    /// The whole file, sent as the wire would: one piece to a bound.
    fn whole(&mut self, name: &[u8], bytes: &[u8]) -> u64 {
        let FileAnswer::Sent { number, .. } = self.start(name, bytes) else { panic!("{name:?} was refused") };
        for (index, piece) in bytes.chunks(PIECE).enumerate() {
            self.piece(number, index * PIECE, piece);
        }
        number
    }

    fn later(&mut self, span: Duration) {
        self.env.wall = Wall::from_nanos(self.env.wall.as_nanos() + span.as_nanos());
    }

    fn numbers(&self) -> Vec<u64> {
        self.d.waiting_files.iter().map(|(&(_, number), _)| number).collect()
    }

    fn pieces(&self, number: u64) -> Vec<Vec<u8>> {
        let rows = self.d.waiting_pieces.iter().filter(|&(&(_, file, _), _)| file == number);
        rows.map(|(_, piece)| piece.bytes.to_vec()).collect()
    }

    fn erased(&self) -> Vec<Key> {
        self.requests
            .iter()
            .filter_map(|request| match request {
                Request::Erase { key } => Some(key.clone()),
                _ => None,
            })
            .collect()
    }

    fn settled(&self, number: u64) -> bool {
        let subject = CopyHoldingKind::SentFile(number).subject();
        self.requests.iter().any(|request| {
            matches!(request, Request::Up(Up::Topics(TopicUp::Settle { task: TASK, subject: held, .. })) if *held == subject)
        })
    }

    fn sent_record(&self) -> Vec<u64> {
        self.d.copy(TASK).expect("the chat's copy").sent.iter().map(|row| row.number).collect()
    }
}

#[test]
fn starts_refuse_names_before_sizes_and_waiting_bounds() {
    let long = [b'x'; 129]; // One past the bound.
    let over_waiting = WAITING_BYTES - FILE_BYTES + 1;
    // Each row is one start, after the rows before it.
    let rows: [(&str, &[u8], u32, FileAnswer); 9] = [
        ("a leading dot", b".x", FILE_BYTES + 1, refused(NAME_WORDS)),
        ("a slash", b"a/b", FILE_BYTES + 1, refused(NAME_WORDS)),
        ("a name too long", &long, FILE_BYTES + 1, refused(NAME_WORDS)),
        ("a control character", b"a\x1fb", FILE_BYTES + 1, refused(NAME_WORDS)),
        ("a file past the bound", A, FILE_BYTES + 1, refused(b"a.txt is 196609 bytes, past a file's 196608")),
        ("a file at the bound", A, FILE_BYTES, sent(1, 0, false)),
        ("waiting bytes past the bound", B, over_waiting, refused(&waiting_words())),
        ("waiting bytes at the bound", B, WAITING_BYTES - FILE_BYTES, sent(2, 0, false)),
        ("a third waiting file", b"c.txt", 0, refused(&waiting_words())),
    ];
    let mut story = Sending::new();
    for (label, name, size, answer) in rows {
        let sha256 = if size == 0 { sha256::digest(b"") } else { [0; 32] };
        assert_eq!(story.header(name, size, sha256), answer, "{label}");
    }
    assert_eq!(story.d.copy(TASK).expect("the chat's copy").sent_files, 2, "a refusal takes no number");
}

#[test]
fn pieces_refuse_offset_before_length_and_a_bad_digest_drops_the_file() {
    let bytes = shot();
    let tail = &bytes[2 * PIECE..];
    // Each row is one piece, after the rows before it: its offset, its bytes, and the answer.
    let rows: [(&str, usize, Vec<u8>, FileAnswer); 6] = [
        ("the first piece", 0, bytes[..PIECE].to_vec(), sent(1, PIECE, false)),
        (
            "an offset not where the file stands",
            0,
            Vec::new(),
            refused(b"sent file 1 holds 65536 bytes, so its next piece starts there"),
        ),
        (
            "a short piece before the last",
            PIECE,
            Vec::new(),
            refused(b"a piece holds 65,536 bytes, or the file's last bytes"),
        ),
        ("the second piece", PIECE, bytes[PIECE..2 * PIECE].to_vec(), sent(1, 2 * PIECE, false)),
        (
            "a last piece that fails the digest",
            2 * PIECE,
            vec![0; tail.len()],
            refused(b"sent file 1's bytes don't match its SHA-256"),
        ),
        ("a piece for the dropped file", 2 * PIECE, tail.to_vec(), refused(b"sent file 1 takes no more pieces")),
    ];
    let mut story = Sending::new();
    story.start(PNG, &bytes);
    for (label, offset, piece, answer) in rows {
        assert_eq!(story.piece(1, offset, &piece), answer, "{label}");
    }
    assert_eq!(story.numbers(), Vec::<u64>::new(), "the digest drops the file");
    assert_eq!(story.pieces(1), Vec::<Vec<u8>>::new(), "and its pieces");
    for key in [
        Key::WaitingFile { task: TASK, number: 1 },
        Key::WaitingPiece { task: TASK, number: 1, index: 0 },
        Key::WaitingPiece { task: TASK, number: 1, index: 1 },
    ] {
        assert!(story.erased().contains(&key), "{key:?} is erased from the store");
    }
}

#[test]
fn the_first_piece_at_the_incoming_bound_drops_the_upload_and_its_bytes() {
    let bytes = shot();
    // Each row is how long after its start the second piece comes.
    let rows = [
        ("a nanosecond before the bound", Duration::from_nanos(INCOMING.as_nanos() - 1), sent(1, 2 * PIECE, false), 1),
        ("at the bound", INCOMING, refused(b"sent file 1 was dropped an hour after its start"), 0),
    ];
    for (label, wait, answer, kept) in rows {
        let mut story = Sending::new();
        story.start(PNG, &bytes);
        story.piece(1, 0, &bytes[..PIECE]);
        story.later(wait);
        assert_eq!(story.piece(1, PIECE, &bytes[PIECE..2 * PIECE]), answer, "{label}");
        assert_eq!(story.numbers().len(), kept, "{label}: files kept");
        assert_eq!(story.pieces(1).len(), if kept == 0 { 0 } else { 2 }, "{label}: pieces kept");
    }
}

#[test]
fn a_whole_upload_keeps_its_pieces_and_holds_the_chat_with_its_line() {
    let bytes = shot();
    let item = WaitingFile { number: 1, name: PNG.into(), size: size(&bytes), sha256: sha256::digest(&bytes) };
    // Each row is a chat's state when the file is sent, and the words its agent is told.
    let rows: [(&str, bool, &[u8], &[u8]); 3] = [
        ("between turns", false, b"received", b"Your person sent shot.png, 150000 bytes: it is received/shot.png."),
        (
            "during a turn",
            true,
            b"received",
            b"Your person sent shot.png, 150000 bytes: it reaches received/shot.png at your next turn.",
        ),
        (
            "past a repository named received",
            false,
            b"received-2",
            b"Your person sent shot.png, 150000 bytes: it is received-2/shot.png.",
        ),
    ];
    for (label, during_turn, received, line) in rows {
        let mut story = Sending::new();
        story.chat.during_turn = during_turn;
        story.chat.received = received.into();
        assert_eq!(story.start(PNG, &bytes), sent(1, 0, false), "{label}");
        assert!(story.d.waiting_file_items(TASK).is_empty(), "{label}: an incoming file is not offered");
        for (index, piece) in bytes.chunks(PIECE).enumerate() {
            let end = index * PIECE + piece.len();
            assert_eq!(story.piece(1, index * PIECE, piece), sent(1, end, end == SHOT), "{label}: piece {index}");
        }
        assert_eq!(story.pieces(1), bytes.chunks(PIECE).map(<[u8]>::to_vec).collect::<Vec<_>>(), "{label}");
        let row = story.d.waiting_files.get(&(TASK, 1)).expect("the file waits");
        assert_eq!((row.received, row.sha256, row.admitted.is_some()), (size(&bytes), item.sha256, true), "{label}");
        let holding = row.holding.as_ref().expect("the waiting file has a holding");
        assert_eq!((holding.line.as_ref(), holding.holding.generation), (line, 1), "{label}");
        assert!(
            story.requests.contains(&Request::Up(Up::Topics(TopicUp::Hold {
                task: TASK,
                subject: CopyHoldingKind::SentFile(1).subject(),
                generation: 1,
                line: line.into(),
                wakes: true,
            }))),
            "{label}: jig is offered the holding"
        );
        assert_eq!(story.d.waiting_file_items(TASK).as_ref(), core::slice::from_ref(&item), "{label}: the files item");
    }
}

#[test]
fn only_admission_replaces_a_whole_file_of_the_same_name() {
    let bytes = shot();
    let mut story = Sending::new();
    let first = story.whole(A, b"old");
    assert_eq!(story.numbers(), [first]);
    // A start drops an incoming upload of its name, not a whole file: that waits for the new file's admission.
    assert_eq!(story.start(A, &bytes), sent(2, 0, false));
    story.piece(2, 0, &bytes[..PIECE]);
    assert_eq!(story.numbers(), [1, 2]);
    assert!(!story.settled(1));
    assert_eq!(story.start(A, b""), sent(3, 0, true));
    assert_eq!(story.numbers(), [3], "the incoming upload went at the start, the whole file at the admission");
    assert_eq!(story.pieces(1), Vec::<Vec<u8>>::new());
    assert_eq!(story.pieces(2), Vec::<Vec<u8>>::new());
    assert!(story.settled(1), "the replaced file's holding is settled");
    assert!(!story.settled(3), "the new file keeps its holding");
    assert!(matches!(story.d.waiting_piece(TASK, 1, 0, true), WaitingPiece::NotWaiting));
    assert_eq!(story.sent_record(), Vec::<u64>::new(), "nothing reached a workspace");
}

#[test]
fn a_waiting_piece_is_read_only_by_the_attempt_the_file_was_assigned_to() {
    let bytes = shot();
    let mut story = Sending::new();
    story.whole(PNG, &bytes);
    assert_eq!(story.start(A, &bytes), sent(2, 0, false));
    // Each row is a fetch: the file, its offset, whether the attempt was assigned it, and the answer.
    let rows: [(&str, u64, u32, bool, Option<&[u8]>); 7] = [
        ("the first piece", 1, 0, true, Some(&bytes[..PIECE])),
        ("the second piece", 1, 65_536, true, Some(&bytes[PIECE..2 * PIECE])),
        ("the last piece", 1, 131_072, true, Some(&bytes[2 * PIECE..])),
        ("into a piece", 1, 65_540, true, Some(&bytes[PIECE + 4..2 * PIECE])),
        ("a file the attempt was not assigned", 1, 0, false, None),
        ("past the file's size", 1, 150_000, true, None),
        ("a file still arriving", 2, 0, true, None),
    ];
    for (label, number, offset, assigned, expected) in rows {
        match (story.d.waiting_piece(TASK, number, offset, assigned), expected) {
            (WaitingPiece::Piece(found), Some(expected)) => assert_eq!(found.as_ref(), expected, "{label}"),
            (WaitingPiece::Unadmitted, None) => {}
            (found, expected) => panic!("{label}: {found:?}, expected {expected:?}"),
        }
    }
    assert!(matches!(story.d.waiting_piece(TASK, 9, 0, true), WaitingPiece::NotWaiting), "no such file");
}

/// A chat with these files whole in its waiting rows, these already recorded as sent, and an attempt assigned
/// the `assigned` files.
fn told(held: &[u64], sent: &[u64], assigned: &[u64]) -> Sending {
    let mut story = Sending::new();
    let record = story.d.copies.get_mut(&TASK).expect("the chat's copy");
    record.turn = Some(CopyTurn { attempt: 5, start: None });
    record.turn_files = Some(assigned.into());
    record.sent_files = held.iter().chain(sent).copied().max().unwrap_or_default();
    record.sent = sent
        .iter()
        .map(|&number| SentFile { number, name: A.into(), size: 0, sha256: sha256::digest(b""), at: 1, attempt: 1 })
        .collect();
    for &number in held {
        let row = WaitingFileRecord {
            task: TASK,
            number,
            name: format!("{number}.txt").into_bytes().into(),
            size: 0,
            sha256: sha256::digest(b""),
            started: 7,
            received: 0,
            admitted: Some(9),
            holding: None,
        };
        restore_file(&mut story.d, row);
    }
    story
}

#[test]
fn a_tell_settles_and_records_only_the_files_its_attempt_was_assigned() {
    // Each row is a tell: the attempt, the numbers it names, and the files left waiting and the files recorded.
    let rows: [(&str, u64, &[u64], &[u64], &[u64]); 5] = [
        ("an attempt no longer live", 4, &[1], &[1, 2], &[]),
        ("an assigned file", 5, &[1], &[2], &[1]),
        ("a file the attempt was not assigned, and a number twice", 5, &[2, 1, 1], &[2], &[1]),
        ("a number no file waits under", 5, &[7], &[1, 2], &[]),
        ("no number", 5, &[], &[1, 2], &[]),
    ];
    for (label, attempt, numbers, waiting, recorded) in rows {
        let mut story = told(&[1, 2], &[], &[1]);
        let mut out = Queue::uncapped();
        story.d.received_files(TASK, attempt, numbers, &mut out);
        story.requests.extend(tests::collected(out).into_vec());
        assert_eq!(story.numbers(), waiting, "{label}: files waiting");
        assert_eq!(story.sent_record(), recorded, "{label}: files recorded");
        for &number in recorded {
            let row = &story.d.copy(TASK).expect("the chat's copy").sent[0];
            assert_eq!((row.at, row.attempt, row.size), (9, 5, 0), "{label}: file {number} reached attempt 5");
        }
    }
}

#[test]
fn the_sent_record_keeps_the_newest_sixty_four_receipts() {
    // Each row is the receipts already kept, the files this tell sends, and the receipts kept after it.
    let rows: [(&str, Vec<u64>, Vec<u64>, Vec<u64>); 6] = [
        ("the first receipt", vec![], vec![1], vec![1]),
        ("room for the sixty-fourth", (1..=63).collect(), vec![64], (1..=64).collect()),
        ("the oldest goes at the sixty-fifth", (1..=64).collect(), vec![65], (2..=65).collect()),
        ("two at once push two out", (1..=64).collect(), vec![66, 65], (3..=66).collect()),
        ("newest last, by number", vec![10, 20], vec![15], vec![10, 15, 20]),
        ("a tell of sixty-five keeps the newest sixty-four", vec![], (1..=65).collect(), (2..=65).collect()),
    ];
    for (label, before, sending, kept) in rows {
        let mut story = told(&sending, &before, &sending);
        let mut out = Queue::uncapped();
        story.d.received_files(TASK, 5, &sending, &mut out);
        assert_eq!(story.sent_record(), kept, "{label}");
    }
}

#[test]
fn a_chat_takes_files_only_from_its_requester_while_it_is_open() {
    let closed = FileChat { closed: true, ..Sending::new().chat };
    // Each row is a start: whether the task holds a copy, the chat the root joined, the sender, and the refusal.
    let rows: [(&str, bool, Option<FileChat>, Option<u64>, String); 5] = [
        ("a task that is no chat", true, None, Some(PERSON), format!("task {TASK} holds no copy, so it takes no file")),
        (
            "a chat the forge keeps no copy of",
            false,
            Some(Sending::new().chat),
            Some(PERSON),
            format!("task {TASK} holds no copy, so it takes no file"),
        ),
        (
            "another person",
            true,
            Some(Sending::new().chat),
            Some(PERSON + 1),
            format!("only person {PERSON} sends chat {TASK} files"),
        ),
        (
            "a party that is no person",
            true,
            Some(Sending::new().chat),
            None,
            format!("only person {PERSON} sends chat {TASK} files"),
        ),
        ("a closed chat", true, Some(closed), Some(PERSON), format!("chat {TASK} is closed")),
    ];
    for (label, copy, chat, person, words) in rows {
        let mut story = Sending::new();
        if !copy {
            story.d.copies = Map::with_capacity(1);
        }
        let upload =
            FileUpload::Start(crate::SendFile { task: TASK, name: A.into(), size: 0, sha256: sha256::digest(b"") });
        assert_eq!(story.upload_as(person, chat.as_ref(), upload), refused(words.as_bytes()), "{label}");
        assert_eq!(story.numbers(), Vec::<u64>::new(), "{label}");
    }
}

#[test]
fn a_task_the_reader_cannot_read_answers_the_ordinary_core_refusal() {
    let mut d = tests::domain();
    let mut out = Queue::uncapped();
    d.file_task_unread(&env(), Token::new(1), Token::new(1), Duration::from_secs(60), &mut out);
    let outcome = tests::collected(out).into_vec().into_iter().find_map(|request| match request {
        Request::Save { record: Stored::Application { outcome, .. }, .. } => Some(outcome),
        _ => None,
    });
    assert_eq!(outcome, Some(ApplicationOutcome::CoreRefused(jig_domain_core_vocabulary::people::Refusal::Unknown)));
}

#[test]
fn closing_a_chat_erases_its_waiting_files_and_their_pieces() {
    let bytes = shot();
    let mut story = Sending::new();
    story.start(A, b"");
    story.start(PNG, &bytes);
    story.piece(2, 0, &bytes[..PIECE]);
    assert_eq!(story.numbers(), [1, 2]);
    let mut out = Queue::uncapped();
    close(&mut story.d, TASK, &mut out);
    story.requests.extend(tests::collected(out).into_vec());
    assert_eq!(story.numbers(), Vec::<u64>::new());
    assert_eq!(story.pieces(2), Vec::<Vec<u8>>::new());
    for key in [
        Key::WaitingFile { task: TASK, number: 1 },
        Key::WaitingFile { task: TASK, number: 2 },
        Key::WaitingPiece { task: TASK, number: 2, index: 0 },
    ] {
        assert!(story.erased().contains(&key), "{key:?} is erased from the store");
    }
    assert!(story.settled(1), "the sent file's holding is settled");
}

/// What a store restores of a chat's sent files: the rows saved, in the order they were saved.
fn saved(requests: &[Request]) -> Vec<Stored> {
    let mut rows = Vec::new();
    for request in requests {
        if let Request::Save {
            record: record @ (Stored::WaitingFile(_) | Stored::WaitingPiece { .. } | Stored::Copy(_)),
            ..
        } = request
        {
            rows.push(record.clone());
        }
    }
    rows
}

#[test]
fn a_restart_restores_both_whole_and_partly_sent_files() {
    let bytes = shot();
    let mut story = Sending::new();
    story.start(A, b"");
    story.start(PNG, &bytes);
    story.piece(2, 0, &bytes[..PIECE]);
    let before = story.d.waiting_files.iter().map(|(&key, row)| (key, row.clone())).collect::<Vec<_>>();
    assert_eq!(before.len(), 2);
    let mut restarted = Sending::new();
    for record in saved(&story.requests) {
        tests::outputs(&mut restarted.d, Event::Restore { record });
    }
    let after = restarted.d.waiting_files.iter().map(|(&key, row)| (key, row.clone())).collect::<Vec<_>>();
    assert_eq!(after, before);
    assert_eq!(restarted.pieces(2), [bytes[..PIECE].to_vec()]);
    assert_eq!(restarted.d.copy(TASK).expect("the chat's copy").sent_files, 2);
    assert_eq!(restarted.piece(2, PIECE, &bytes[PIECE..2 * PIECE]), sent(2, 2 * PIECE, false));
    assert_eq!(restarted.piece(2, 2 * PIECE, &bytes[2 * PIECE..]), sent(2, SHOT, true));
}

#[test]
fn the_copy_watch_puts_unsent_rows_before_the_sent_record() {
    // Two files reached a workspace: the record lists the newer first.
    let mut story = told(&[], &[1, 2], &[]);
    let lines = |story: &Sending| {
        let copy = story.d.copy(TASK).expect("the chat's copy").clone();
        view(&story.d, &copy).iter().map(|line| (line.number, line.state)).collect::<Vec<_>>()
    };
    let (first, second) = (SentFileState::Sent { run: 1 }, SentFileState::Sent { run: 1 });
    assert_eq!(lines(&story), [(2, second), (1, first)]);
    assert_eq!(story.start(A, b"small"), sent(3, 0, false));
    assert_eq!(
        lines(&story),
        [(3, SentFileState::Incoming { received: 0 }), (2, second), (1, first)],
        "the new file comes first, still incoming"
    );
    assert_eq!(story.start(B, b"other"), sent(4, 0, false));
    assert_eq!(
        lines(&story)[..2],
        [(4, SentFileState::Incoming { received: 0 }), (3, SentFileState::Incoming { received: 0 })],
        "the newest unsent file comes first"
    );
    story.piece(3, 0, b"small");
    assert_eq!(
        lines(&story),
        [(4, SentFileState::Incoming { received: 0 }), (3, SentFileState::Waiting), (2, second), (1, first)]
    );
}
