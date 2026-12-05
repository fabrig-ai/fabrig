//! Page boundaries for `read_ways` (temper/docs/design/domain/agent/tools-ways.md, 5).
use super::page;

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
