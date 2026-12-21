use super::*;
use crate::tests::{collected, env, fixtures, outputs};
use crate::{CopyRecord, CopyTurn, Event, Subscriber, Unhand, Unhanded};
use sha2::{Digest, Sha256};

const TASK: u64 = 11;
const ATTEMPT: u64 = 3;
const PIECE: usize = 65_536;
const SIZE: usize = 65_539;
const NAME: &[u8] = b"a.bin";
const TURN: &[u8] = b"past this turn's 2 files and 12 bytes";
const DIGEST: &[u8] = b"its bytes don't match its SHA-256";
const ATTEMPT_REFUSAL: &[u8] = b"only the chat's live attempt may hand files";
const ORDER_REFUSAL: &[u8] = b"a piece out of order";
const FILE_BOUND: &[u8] = b"larger than 196608 bytes";
/// The file bound `tests::LIMITS` has, one past it, and the bounds `small` has.
const FILE_BYTES: u32 = 196_608;
const SMALL_FILE: usize = 8;
const SMALL_TURN: usize = 12;

const _: () = assert!(PIECE_BYTES == 65_536);

/// One ask of the worker: a file of `length` bytes of `byte` under `name`, at `offset`.
#[derive(Clone, Copy)]
struct Hand {
    /// The attempt the chat is in, and the one that asks.
    turn: u64,
    attempt: u64,
    name: &'static [u8],
    length: usize,
    byte: u8,
    offset: usize,
    tamper: Tamper,
}

#[derive(Clone, Copy, PartialEq)]
enum Tamper {
    None,
    /// The first byte of the piece is not the file's.
    Byte,
    /// The file claims more bytes than the file bound.
    Size,
}

/// What an ask is answered.
#[derive(Clone, Copy, Debug)]
enum Expect {
    Pending,
    Kept(u64),
    Refused(&'static [u8]),
}

impl Hand {
    const fn of(name: &'static [u8], length: usize, byte: u8) -> Self {
        Self { turn: ATTEMPT, attempt: ATTEMPT, name, length, byte, offset: 0, tamper: Tamper::None }
    }

    const fn at(self, offset: usize) -> Self {
        Self { offset, ..self }
    }

    /// The chat's next turn, which asks.
    const fn turn(self, attempt: u64) -> Self {
        Self { turn: attempt, attempt, ..self }
    }

    /// An ask of another attempt than the chat's live one.
    const fn stale(self) -> Self {
        Self { attempt: self.turn.saturating_add(1), ..self }
    }

    const fn with(self, tamper: Tamper) -> Self {
        Self { tamper, ..self }
    }

    fn piece(self) -> HandPiece {
        let length = u32::try_from(self.length).expect("test length");
        let mut whole = List::with_capacity(length);
        for _ in 0..self.length {
            whole.push(self.byte).expect("room for the file");
        }
        let sha256: [u8; 32] = Sha256::digest(whole.as_slice()).into();
        let end = self.length.min(self.offset.saturating_add(PIECE));
        let mut bytes = List::with_capacity(length);
        for position in self.offset..end {
            let first = self.tamper == Tamper::Byte && position == self.offset;
            bytes.push(if first { self.byte ^ 1 } else { self.byte }).expect("room for the piece");
        }
        let size = if self.tamper == Tamper::Size { FILE_BYTES.saturating_add(1) } else { length };
        HandPiece {
            name: self.name.into(),
            size,
            sha256,
            offset: u32::try_from(self.offset).expect("test offset"),
            bytes: bytes.into_boxed(),
        }
    }
}

const FILE: Hand = Hand::of(NAME, SIZE, 0x55);
const REPLACEMENT: Hand = Hand::of(b"new.bin", SIZE, 0x99);
const WRONG: Hand = REPLACEMENT.at(PIECE).with(Tamper::Byte);

fn judge(what: &str, answer: &Result<Option<u64>, Box<[u8]>>, expect: Expect) {
    match (answer, expect) {
        (Ok(None), Expect::Pending) => {}
        (Ok(Some(number)), Expect::Kept(wanted)) => assert_eq!(*number, wanted, "{what}"),
        (Err(words), Expect::Refused(wanted)) => assert_eq!(words.as_ref(), wanted, "{what}"),
        (Ok(None | Some(_)) | Err(_), Expect::Pending | Expect::Kept(_) | Expect::Refused(_)) => {
            panic!("{what}: {answer:?} is not {expect:?}")
        }
    }
}

fn chat() -> Domain {
    let mut d = crate::tests::domain();
    let mut row = CopyRecord::new(TASK, 1, [1; 32]);
    row.turn = Some(CopyTurn { attempt: ATTEMPT, start: None });
    d.copies.insert(TASK, row).expect("one copy");
    d
}

/// Bounds of a few bytes: two files and 12 bytes a turn, 8 bytes a file, 3 files and 20 bytes kept.
fn small() -> Env<Limits> {
    let mut env = env();
    env.limits = Limits {
        chat_file_bytes: 8,
        chat_hand_files: 2,
        chat_hand_bytes: 12,
        chat_kept_files: 3,
        chat_kept_bytes: 20,
        ..env.limits
    };
    env
}

fn hand_in(env: &Env<Limits>, d: &mut Domain, out: &mut Queue<Request>, hand: Hand) -> Result<Option<u64>, Box<[u8]>> {
    d.copies.get_mut(&TASK).expect("the chat's copy").turn = Some(CopyTurn { attempt: hand.turn, start: None });
    d.hand_piece(env, TASK, hand.attempt, hand.piece(), out)
}

/// Every piece of a file in order, stopping at the first refusal: the answer to the last.
fn hand_whole(
    env: &Env<Limits>,
    d: &mut Domain,
    out: &mut Queue<Request>,
    hand: Hand,
) -> Result<Option<u64>, Box<[u8]>> {
    let mut answer = Ok(None);
    for index in 0..hand.length.div_ceil(PIECE).max(1) {
        answer = hand_in(env, d, out, hand.at(index.checked_mul(PIECE).expect("test offset")));
        if answer.is_err() {
            break;
        }
    }
    answer
}

fn kept_files(out: &Queue<Request>) -> u64 {
    let mut count = 0_u64;
    for request in out {
        if let Request::Save { record: Stored::HandedFile(_), .. } = request {
            count = count.checked_add(1).expect("a few saves");
        }
    }
    count
}

fn kept_pieces(out: &Queue<Request>) -> u64 {
    let mut count = 0_u64;
    for request in out {
        if let Request::Save { record: Stored::HandedPiece { .. }, .. } = request {
            count = count.checked_add(1).expect("a few saves");
        }
    }
    count
}

type Steps = &'static [(Hand, Expect)];

const fn refused_name(name: &'static [u8]) -> (Hand, Expect) {
    (
        Hand::of(name, SIZE, 1),
        Expect::Refused(
            b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'",
        ),
    )
}

const ANOTHER_ATTEMPT: Steps = &[(FILE.stale(), Expect::Refused(ATTEMPT_REFUSAL))];
const EMPTY_NAME: Steps = &[refused_name(b"")];
const HIDDEN_NAME: Steps = &[refused_name(b".hidden")];
const SLASH_NAME: Steps = &[refused_name(b"p/a")];
const BAD_UTF8_NAME: Steps = &[refused_name(b"bad\xff")];
const CONTROL_NAME: Steps = &[refused_name("bad\u{85}".as_bytes())];
const LONG_NAME: Steps = &[refused_name(&[b'n'; 129])];
const PAST_BOUND: Steps = &[(FILE.with(Tamper::Size), Expect::Refused(FILE_BOUND))];
const NO_START: Steps = &[(FILE.at(PIECE), Expect::Refused(ORDER_REFUSAL))];
const INCOMING: Steps = &[(FILE, Expect::Pending)];
const REPLACED: Steps = &[
    (FILE, Expect::Pending),
    (REPLACEMENT, Expect::Pending),
    (FILE.at(PIECE), Expect::Refused(ORDER_REFUSAL)),
    (REPLACEMENT.at(PIECE), Expect::Kept(1)),
];
const WRONG_DIGEST: Steps =
    &[(REPLACEMENT, Expect::Pending), (WRONG, Expect::Refused(DIGEST)), (Hand::of(b"empty", 0, 0), Expect::Kept(1))];

#[test]
fn a_hand_checks_its_attempt_name_length_order_and_digest_before_numbering() {
    let rows: [(&str, Steps, u64); 12] = [
        ("another attempt", ANOTHER_ATTEMPT, 0),
        ("an empty name", EMPTY_NAME, 0),
        ("a hidden name", HIDDEN_NAME, 0),
        ("a name with a slash", SLASH_NAME, 0),
        ("a name that is not UTF-8", BAD_UTF8_NAME, 0),
        ("a name with a control character", CONTROL_NAME, 0),
        ("a name of 129 bytes", LONG_NAME, 0),
        ("a file past the file bound", PAST_BOUND, 0),
        ("a piece with no start", NO_START, 0),
        ("a file still incoming is kept nowhere", INCOMING, 0),
        ("a start that replaces the one before", REPLACED, 2),
        ("a wrong digest keeps nothing and takes no number", WRONG_DIGEST, 0),
    ];
    for (what, steps, written) in rows {
        let mut d = chat();
        let mut out = Queue::uncapped();
        let mut numbered = 0_u64;
        for (each, expect) in steps {
            let answer = hand_in(&env(), &mut d, &mut out, *each);
            judge(what, &answer, *expect);
            if let Ok(Some(_)) = answer {
                numbered = numbered.checked_add(1).expect("a few files");
            }
        }
        assert!(d.handed_file(TASK, numbered.saturating_add(1)).is_none(), "{what}: no file under the next number");
        assert_eq!((kept_files(&out), d.copy(TASK).expect("copy").handed_files), (numbered, numbered), "{what}");
        assert_eq!(kept_pieces(&out), written, "{what}: only a kept file writes its bytes");
    }
}

#[test]
fn releasing_the_copy_erases_its_handed_file_and_pieces() {
    const NUMBER: u64 = 1;
    let mut d = chat();
    let env = env();
    hand_whole(&env, &mut d, &mut Queue::uncapped(), FILE).expect("the file is handed");
    let mut out = Queue::uncapped();
    copy_branch::released(&mut d, &env, TASK, &mut out);
    assert!(d.handed_file(TASK, NUMBER).is_none());
    for key in [
        Key::HandedFile { task: TASK, number: NUMBER },
        Key::HandedPiece { task: TASK, number: NUMBER, index: 0 },
        Key::HandedPiece { task: TASK, number: NUMBER, index: 1 },
    ] {
        let mut erased = false;
        for request in &out {
            if let Request::Erase { key: each } = request
                && each == &key
            {
                erased = true;
                break;
            }
        }
        assert!(erased, "{key:?} is erased from the store");
    }
}

#[test]
fn a_turn_counts_both_the_new_file_and_the_files_it_already_handed() {
    const REMAINING: usize = SMALL_TURN - SMALL_FILE;
    const FIRST: Hand = Hand::of(NAME, SMALL_FILE, 7);
    const AT: Hand = Hand::of(b"at.bin", REMAINING, 8);
    const OVER: Hand = Hand::of(b"over.bin", REMAINING + 1, 8);
    const THIRD: Hand = Hand::of(b"third", 0, 0);
    const NEXT_TURN: Hand = Hand::of(b"first", 1, 4).turn(4);
    const NONE: &[Hand] = &[];
    const ONLY_FIRST: &[Hand] = &[FIRST];
    const BOTH: &[Hand] = &[FIRST, AT];
    // Each row: the whole files handed before, and the file judged.
    let rows: [(&str, &[Hand], Hand, Expect); 5] = [
        ("the first file", NONE, FIRST, Expect::Kept(1)),
        ("a second file one byte past the bytes", ONLY_FIRST, OVER, Expect::Refused(TURN)),
        ("a second file at the bytes", ONLY_FIRST, AT, Expect::Kept(2)),
        ("a third file past the files", BOTH, THIRD, Expect::Refused(TURN)),
        ("a file of the next turn", BOTH, NEXT_TURN, Expect::Kept(3)),
    ];
    let env = small();
    for (what, before, judged, expect) in rows {
        let mut d = chat();
        let mut out = Queue::uncapped();
        for each in before {
            hand_whole(&env, &mut d, &mut out, *each).expect("the files before are handed");
        }
        judge(what, &hand_whole(&env, &mut d, &mut out, judged), expect);
    }
}

#[test]
fn the_copy_watch_lists_newest_first_and_eviction_erases_the_oldest_bytes() {
    // Each row hands files, one a turn; the kept files are listed newest first and the oldest are erased, with their
    // pieces, when the count or the bytes pass their bound.
    const ONE: [Hand; 4] = [
        Hand::of(b"f.bin", 1, 1).turn(4),
        Hand::of(b"f.bin", 1, 2).turn(5),
        Hand::of(b"f.bin", 1, 3).turn(6),
        Hand::of(b"f.bin", 1, 4).turn(7),
    ];
    const FULL: [Hand; 3] = [
        Hand::of(b"f.bin", SMALL_FILE, 1).turn(4),
        Hand::of(b"f.bin", SMALL_FILE, 2).turn(5),
        Hand::of(b"f.bin", SMALL_FILE, 3).turn(6),
    ];
    const ONE_FILE: [Hand; 1] = [ONE[0]];
    const THREE_FILES: [Hand; 3] = [ONE[0], ONE[1], ONE[2]];
    const NUMBERS: &[u64] = &[];
    type Row = (&'static str, &'static [Hand], &'static [u64], &'static [u64]);
    let rows: [Row; 4] = [
        ("the count is the bound", &ONE, &[4, 3, 2], &[1]),
        ("the bytes are the bound", &FULL, &[3, 2], &[1]),
        ("one file is within both bounds", &ONE_FILE, &[1], NUMBERS),
        ("the kept files are all within both bounds", &THREE_FILES, &[3, 2, 1], NUMBERS),
    ];
    let env = small();
    for (what, files, listed, evicted) in rows {
        let mut d = chat();
        let mut out = Queue::uncapped();
        for (index, each) in files.iter().enumerate() {
            let number = u64::try_from(index).expect("a few files").checked_add(1).expect("a few files");
            let answer = hand_whole(&env, &mut d, &mut out, *each);
            assert_eq!(answer, Ok(Some(number)), "{what}");
        }
        let lines = lines(&d, TASK);
        assert_eq!(lines.len(), listed.len(), "{what}");
        for (line, number) in lines.iter().zip(listed) {
            assert_eq!(line.number, *number, "{what}: newest first");
            let handed =
                files.get(usize::try_from(*number).expect("number").checked_sub(1).expect("a number")).unwrap();
            assert_eq!(line.run, handed.attempt, "{what}: a line names the turn that handed it");
            assert!(d.handed_file(TASK, *number).is_some(), "{what}: file {number} is kept");
        }
        let mut expected = List::with_capacity(8);
        for number in evicted {
            expected.push(Key::HandedFile { task: TASK, number: *number }).expect("room");
            let file = files.get(usize::try_from(*number).expect("number").checked_sub(1).expect("a number")).unwrap();
            for index in 0..file.length.div_ceil(PIECE) {
                let index = u32::try_from(index).expect("index");
                expected.push(Key::HandedPiece { task: TASK, number: *number, index }).expect("room");
            }
            assert!(d.handed_file(TASK, *number).is_none(), "{what}: file {number} is dropped");
        }
        let mut erased = List::with_capacity(8);
        for request in &out {
            if let Request::Erase { key } = request {
                erased.push(key.clone()).expect("room");
            }
        }
        assert_eq!(
            erased.as_slice(),
            expected.as_slice(),
            "{what}: the oldest files' rows and bytes are erased, no others"
        );
    }
}

fn subscribed(task: u64) -> Subscriber {
    Subscriber {
        named: false,
        task,
        number: 9,
        topic: Topic::Copy { holder: task },
        own_change: None,
        goal_tasks: None,
        paths: Box::new([]),
    }
}

#[test]
fn the_next_turn_hears_each_unhanded_file_and_the_overflow() {
    let (mut d, _) = fixtures::opening();
    outputs(&mut d, Event::Subscribe { subscription: subscribed(TASK) });
    let mut row = CopyRecord::new(TASK, 1, [1; 32]);
    row.turn = Some(CopyTurn { attempt: ATTEMPT, start: None });
    d.copies.insert(TASK, row).expect("one copy");
    let reported: Box<[Unhanded]> = Box::new([
        Unhanded { name: b"d".as_slice().into(), why: Unhand::NotRegular },
        Unhanded { name: b"e.bin".as_slice().into(), why: Unhand::PastTurn },
        Unhanded { name: b"f.txt".as_slice().into(), why: Unhand::Refused { words: b"try again".as_slice().into() } },
        Unhanded { name: b".g".as_slice().into(), why: Unhand::Name },
        Unhanded { name: b"h".as_slice().into(), why: Unhand::TooLarge },
        Unhanded { name: b"i".as_slice().into(), why: Unhand::Unreadable },
        Unhanded { name: b"j".as_slice().into(), why: Unhand::Unanswered },
    ]);
    let mut out = Queue::uncapped();
    news(&d, &crate::tests::LIMITS, TASK, reported, 2, &mut out);
    let expected: [&[u8]; 8] = [
        b"Not handed: d: not a regular file.",
        b"Not handed: e.bin: past this turn's 2 files and 327680 bytes.",
        b"Not handed: f.txt: try again.",
        b"Not handed: .g: a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'.",
        b"Not handed: h: larger than 196608 bytes.",
        b"Not handed: i: it couldn't be read.",
        b"Not handed: j: the engine didn't answer.",
        b"And 2 more files weren't handed.",
    ];
    let told = collected(out);
    assert_eq!(told.len(), expected.len());
    for (request, words) in told.iter().zip(expected) {
        let Request::News { task: TASK, news: News::UnhandedFile { words: heard }, class: crate::Class::Kept, .. } =
            request
        else {
            panic!("the copy's watcher keeps each unhanded file: {request:?}")
        };
        assert_eq!(heard.as_ref(), words);
    }
}
