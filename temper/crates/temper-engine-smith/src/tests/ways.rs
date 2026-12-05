//! `read_ways` text and pages (temper/docs/design/domain/agent/tools-ways.md, 3–5).
use super::{CopyWays, WaysAnswer, page, ways_answer};
use temper_engine_domain::ways::{Actor, Card, Opens, Path, Step, Stop, WayRow};
use temper_engine_domain::{StockKind, TakenFile, TakenStock};
use temper_engine_domain_forge::{CopyExitKind, CopyExitView};

const COPY_CHAT: u64 = 27;
const HEAD: skein_forge::api::Commit = [0x53; 32];
const JUDGED: &[u8] = b"Judged at 5353535353535353535353535353535353535353, chat 27's copy.\n\n";
const COPY_ROOM: u32 = 4096; // Holds each copy fixture's whole answer and footer.
const SHOW_WAY: &[u8] = b"\nShow your person each way you add or change in a `view` block, \
    `way NAME t27`, beside `way NAME` for how it runs now.\n";
const EMPTY_COPY_PARTS: &[u8] = b"Ways offered\n- none\n\nOther faults\n- none\n\nExits of a chat\n- none\n";

fn judged_copy() -> CopyWays {
    CopyWays {
        commit: HEAD,
        read: true,
        ways: Box::default(),
        omitted: Box::default(),
        faults: Box::default(),
        past: 0,
        exits: Box::default(),
        composed: Box::default(),
    }
}

fn row(name: &[u8]) -> WayRow {
    WayRow {
        name: name.into(),
        headline: Box::default(),
        line: None,
        exit: None,
        takes: Box::default(),
        path: None,
        faults: Box::default(),
    }
}

fn exit(name: &[u8], kind: CopyExitKind) -> CopyExitView {
    CopyExitView { name: name.into(), kind, headline: Box::default(), line: None, takes: Box::default() }
}

fn assert_copy(copy: CopyWays, parts: &[u8]) {
    let answer = ways_answer(&WaysAnswer::Copy { task: COPY_CHAT, judged: Box::new(copy) }, 0, COPY_ROOM);
    let expected = skein_lib::bytes::concat(&[JUDGED, parts, SHOW_WAY, b"end\n"]);
    assert_eq!((answer.text(), answer.error()), (expected.as_ref(), false));
}

#[test]
fn a_judged_copy_prints_its_rows_faults_exits_and_composition() {
    const PAST: u32 = 3; // Three faults past the judgement's 16, including the omitted way's.
    let copy = CopyWays {
        ways: Box::new([
            WayRow {
                headline: b"Ship a change".as_slice().into(),
                line: Some(b"Land the checked patch.".as_slice().into()),
                path: Some(Path {
                    repository: None,
                    branch: b"main".as_slice().into(),
                    stops: Box::new([Stop {
                        actor: Actor::Code,
                        step: Step::Check,
                        words: b"check".as_slice().into(),
                        opens: Opens::Nothing,
                        card: Card { who: Box::default(), name: Box::default(), facts: Box::default(), line: None },
                        needed: true,
                        over: b"main".as_slice().into(),
                    }]),
                    gathered: None,
                }),
                ..row(b"ship")
            },
            WayRow {
                faults: Box::new([b".temper/ways/broken.toml:7: no start recipe".as_slice().into()]),
                ..row(b"broken")
            },
            row(b"omitted"),
        ]),
        omitted: Box::new([b"omitted".as_slice().into()]),
        faults: Box::new([b".temper/charters/build.md:1: bad front matter".as_slice().into()]),
        past: PAST,
        exits: Box::new([exit(b"ship", CopyExitKind::Landing), exit(b"send", CopyExitKind::Delegate)]),
        composed: Box::new([
            b".temper/charters/build.md".as_slice().into(),
            b".temper/ways/ship.toml".as_slice().into(),
        ]),
        ..judged_copy()
    };
    assert_copy(
        copy,
        b"\
        Ways offered\n\
        `ship`: Ship a change\nLand the checked patch.\n- check (code, when needed; main)\n\
        `broken`\n- lands nothing; it has no path\n- fault: .temper/ways/broken.toml:7: no start recipe\n\
        `omitted`\n- .temper/ways/omitted.toml: faults past the 16 the judgement names\n\n\
        Other faults\n- .temper/charters/build.md:1: bad front matter\n- and 3 more\n\n\
        Exits of a chat\n- `ship`, a landing exit\n- `send`, a delegate exit\n\n\
        Composed from the stock\n- .temper/charters/build.md\n- .temper/ways/ship.toml\n\
        The copy must hold these before it lands; take gives each.\n",
    );
}

#[test]
fn a_copy_prints_an_unread_catalogue_with_its_fault_below() {
    let copy = CopyWays {
        read: false,
        faults: Box::new([b".temper/ways.toml:1: unknown key `extra`".as_slice().into()]),
        ..judged_copy()
    };
    assert_copy(
        copy,
        b"\
        Ways offered\n- none: .temper/ways.toml doesn't read\n\n\
        Other faults\n- .temper/ways.toml:1: unknown key `extra`\n\n\
        Exits of a chat\n- none\n",
    );
}

#[test]
fn a_copy_without_faults_or_composed_paths_prints_no_composition() {
    assert_copy(judged_copy(), EMPTY_COPY_PARTS);
}

#[test]
fn a_ways_page_prefers_the_last_complete_line() {
    const SHORT: &[u8] = b"first\n";
    const LONG: &[u8] = b"first\nsecond line\nthird\n";
    const UTF8: &[u8] = "one:… continues on the same line\n".as_bytes();
    const LINE_ROOM: usize = 22; // Fits the first line and footer, not the second line and footer.
    const CHARACTER_ROOM: usize = 15; // Six text bytes and a footer, short of the end of `…`.
    for (text, room, expected) in [
        (SHORT, LINE_ROOM, b"first\nend\n".as_slice()),
        (LONG, LINE_ROOM, b"first\nnext: 6\n"),
        (UTF8, CHARACTER_ROOM, b"one:\nnext: 4\n"),
    ] {
        let answer = page(text, 0, room);
        assert_eq!((answer.text(), answer.error()), (expected, false));
    }
}

#[test]
fn a_ways_page_refuses_offsets_at_or_after_end() {
    const TEXT: &[u8] = b"ways\n";
    const END_OFFSET: u32 = 5; // TEXT has five bytes.
    const PAST_END: u32 = 9;
    const ROOM: usize = 64; // Enough for the uncut refusal.
    for (from, expected) in [
        (END_OFFSET, b"read_ways: nothing from byte 5; read from 0".as_slice()),
        (PAST_END, b"read_ways: nothing from byte 9; read from 0"),
    ] {
        let answer = page(TEXT, from, ROOM);
        assert_eq!((answer.text(), answer.error()), (expected, true));
    }
}

#[test]
fn ways_offsets_reassemble_the_original_utf8_text() {
    const TEXT: &str = "first\none:… continues on the same line\nlast\n";
    const ROOM: u32 = 15; // Forces both a line cut and a mid-line cut.
    reassemble(TEXT.as_bytes(), None, ROOM);
}

#[test]
fn copy_pages_rebuild_the_answer_with_its_closing_line() {
    const PAGE_ROOM: u32 = 96; // Fits the judgement heading and a footer, but cuts the closing line.
    let answer = WaysAnswer::Copy { task: COPY_CHAT, judged: Box::new(judged_copy()) };
    let expected = skein_lib::bytes::concat(&[JUDGED, EMPTY_COPY_PARTS, SHOW_WAY]);
    reassemble(&expected, Some(&answer), PAGE_ROOM);
}

#[expect(clippy::disallowed_methods, reason = "the tests parse emitted UTF-8 and offsets independently")]
fn reassemble(expected: &[u8], ways: Option<&WaysAnswer>, room: u32) {
    let mut rebuilt = skein_lib::Writer::new(expected.len());
    let mut from = 0;
    let mut reached_end = false;
    for _ in 0..expected.len() {
        let answer = match ways {
            Some(ways) => ways_answer(ways, from, room),
            None => page(expected, from, skein_lib::usize_of(room)),
        };
        assert!(!answer.error());
        let text = core::str::from_utf8(answer.text()).expect("whole characters");
        if let Some(part) = text.strip_suffix("end\n") {
            rebuilt.put(part.as_bytes()).expect("whole text length");
            reached_end = true;
            break;
        }
        let (_, offset) = text.rsplit_once("\nnext: ").expect("continuation line");
        let next: u32 = offset.trim_end().parse().expect("byte offset");
        let length = usize::try_from(next.checked_sub(from).expect("offset advances")).expect("page length");
        rebuilt.put(text.get(..length).expect("original page bytes").as_bytes()).expect("whole text length");
        from = next;
    }
    assert!(reached_end);
    assert_eq!(rebuilt.written(), expected.len());
    assert_eq!(rebuilt.finish().as_ref(), expected);
}

const COMMIT: [u8; 32] = [0; 32];
const CHAT: u64 = 52;
const ROOM: u32 = 512; // Fits each of the short printed answers and its footer.
const PATH: &[u8] = b".temper/charters/coder.md";
const NAME: &[u8] = b"coder";

fn take(kind: StockKind, name: &[u8], files: Box<[TakenFile]>) -> WaysAnswer {
    WaysAnswer::Take(Box::new(TakenStock { commit: COMMIT, task: CHAT, kind, name: name.into(), files }))
}

#[test]
fn take_prints_whole_files_and_only_adds_missing_newlines() {
    let files = Box::new([
        TakenFile { path: b".temper/ways/ship.toml".as_slice().into(), content: Ok(b"abc".as_slice().into()) },
        TakenFile { path: PATH.into(), content: Ok(b"xyz\n".as_slice().into()) },
    ]);
    let stock = take(StockKind::Way, b"ship", files);
    let answer = ways_answer(&stock, 0, ROOM);
    assert_eq!(
        (answer.text(), answer.error()),
        (b"At 0000000000000000000000000000000000000000, chat 52's copy lacks these files of way ship:\n--- .temper/ways/ship.toml, 3 bytes\nabc\n--- .temper/charters/coder.md, 4 bytes\nxyz\nend\n".as_slice(), false),
    );
}

#[test]
fn take_prints_why_a_named_charter_cannot_be_given() {
    let files = Box::new([TakenFile {
        path: PATH.into(),
        content: Err(b"charter coder's words can't be written as a file".as_slice().into()),
    }]);
    let stock = take(StockKind::Charter, NAME, files);
    let answer = ways_answer(&stock, 0, ROOM);
    assert_eq!(
        (answer.text(), answer.error()),
        (b"At 0000000000000000000000000000000000000000, chat 52's copy lacks these files of charter coder:\n--- .temper/charters/coder.md: charter coder's words can't be written as a file\nend\n".as_slice(), false),
    );
}

#[test]
fn take_says_when_the_copy_holds_every_file() {
    let stock = take(StockKind::Way, b"ship", Box::new([]));
    let answer = ways_answer(&stock, 0, ROOM);
    assert_eq!(
        (answer.text(), answer.error()),
        (
            b"At 0000000000000000000000000000000000000000, chat 52's copy holds every file of way ship.\nend\n"
                .as_slice(),
            false
        ),
    );
}

#[test]
fn take_pages_rebuild_a_long_file_byte_for_byte() {
    const PAGE_ROOM: u32 = 108; // Fits the opening line and a footer, but the file needs several pages.
    const LONG_LINE: usize = 1024; // Followed by five bytes in the long line and eleven in the short lines.
    let file = skein_lib::bytes::concat(&[b"first\n", &[b'x'; LONG_LINE], " …\n".as_bytes(), b"last\n"]);
    let expected = skein_lib::bytes::concat(&[
        b"At 0000000000000000000000000000000000000000, chat 52's copy lacks these files of charter coder:\n",
        b"--- .temper/charters/coder.md, 1040 bytes\n",
        &file,
    ]);
    let stock = take(StockKind::Charter, NAME, Box::new([TakenFile { path: PATH.into(), content: Ok(file) }]));
    reassemble(&expected, Some(&stock), PAGE_ROOM);
}
