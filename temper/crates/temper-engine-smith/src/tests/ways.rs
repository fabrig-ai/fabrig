//! `read_ways` text and pages (temper/docs/design/domain/agent/tools-ways.md, 3 and 5).
use super::{CopyWays, WaysAnswer, page, ways_answer};
use temper_engine_domain::ways::{Actor, Card, Opens, Path, Step, Stop, WayRow};
use temper_engine_domain_forge::{CopyExitKind, CopyExitView};

const CHAT: u64 = 27;
const HEAD: skein_forge::api::Commit = [0x53; 32];
const JUDGED: &[u8] = b"Judged at 5353535353535353535353535353535353535353, chat 27's copy.\n\n";
const ROOM: u32 = 4096; // Holds each fixture's whole answer and footer.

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
    let answer = ways_answer(&WaysAnswer::Copy { task: CHAT, judged: Box::new(copy) }, 0, ROOM);
    let expected = skein_lib::bytes::concat(&[JUDGED, parts]);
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
        The copy must hold these before it lands; take gives each.\nend\n",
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
        Exits of a chat\n- none\nend\n",
    );
}

#[test]
fn a_copy_without_faults_or_composed_paths_prints_no_composition() {
    assert_copy(judged_copy(), b"Ways offered\n- none\n\nOther faults\n- none\n\nExits of a chat\n- none\nend\n");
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
#[expect(clippy::disallowed_methods, reason = "the test checks UTF-8 and parses emitted offsets independently")]
fn ways_offsets_reassemble_the_original_utf8_text() {
    const TEXT: &str = "first\none:… continues on the same line\nlast\n";
    const ROOM: usize = 15; // Forces both a line cut and a mid-line cut.
    let mut rebuilt = skein_lib::Writer::new(TEXT.len());
    let mut from = 0;
    let mut reached_end = false;
    for _ in 0..TEXT.len() {
        let answer = page(TEXT.as_bytes(), from, ROOM);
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
    assert_eq!(rebuilt.finish().as_ref(), TEXT.as_bytes());
}
