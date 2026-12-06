#![expect(clippy::disallowed_methods, reason = "test expectations read literal UTF-8 characters")]
use crate::{Decoder, Key};
use skein_lib::{List, Queue, bytes};
use skein_ui_screen::Rgb;

// Each key row emits one key, so two reads need no more than its
// byte count plus the immediately emitted Escape at the special first split.
const KEY_ROOM: u32 = 64;
fn check(keys: &mut Queue<Key>, expected: &[Key], label: &[u8], split: usize) {
    for key in expected {
        assert_eq!(keys.pop(), Some(key.clone()), "{label:?}, split {split}");
    }
    assert_eq!(keys.pop(), None, "{label:?}, split {split}: trailing key");
}
#[test]
#[expect(
    clippy::too_many_lines,
    clippy::type_complexity,
    reason = "the decoder's key and answer rows share the whole-and-split table"
)]
fn decoding_table_holds_whole_and_at_every_split() {
    let rows: &[(&[u8], Key)] = &[
        (b"a", Key::Char('a')),
        (b"7", Key::Char('7')),
        (b" ", Key::Char(' ')),
        ("é".as_bytes(), Key::Char('é')),
        ("🙂".as_bytes(), Key::Char('🙂')),
        (b"\r", Key::Enter),
        (b"\n", Key::Enter),
        (b"\t", Key::Tab),
        (b"\x1b[Z", Key::BackTab),
        (b"\x7f", Key::Backspace),
        (b"\x08", Key::Backspace),
        (b"\x1b[3~", Key::Delete),
        (b"\x1b[A", Key::Up),
        (b"\x1bOA", Key::Up),
        (b"\x1b[B", Key::Down),
        (b"\x1bOB", Key::Down),
        (b"\x1b[C", Key::Right),
        (b"\x1bOC", Key::Right),
        (b"\x1b[D", Key::Left),
        (b"\x1bOD", Key::Left),
        (b"\x1b[H", Key::Home),
        (b"\x1b[1~", Key::Home),
        (b"\x1bOH", Key::Home),
        (b"\x1b[F", Key::End),
        (b"\x1b[4~", Key::End),
        (b"\x1bOF", Key::End),
        (b"\x1b[5~", Key::PageUp),
        (b"\x1b[6~", Key::PageDown),
        (b"\x01", Key::Control(b'a')),
        (b"\x03", Key::Control(b'c')),
        (b"\x1a", Key::Control(b'z')),
        (b"\x1f", Key::ControlUnderscore),
        (b"\x1bx", Key::Alt('x')),
        (b"\x1b7", Key::Alt('7')),
        (b"\x1b]", Key::Alt(']')),
        ("\x1bé".as_bytes(), Key::Alt('é')),
    ];
    for (bytes, expected) in rows {
        for split in 0..=bytes.len() {
            let mut decoder = Decoder::new(0);
            let mut keys = Queue::with_capacity(KEY_ROOM);
            decoder.read(bytes.get(..split).expect("split inside literal"), &mut keys);
            decoder.read(bytes.get(split..).expect("split inside literal"), &mut keys);
            if split == 1 && bytes.first() == Some(&0x1b) {
                assert_eq!(keys.pop(), Some(Key::Escape), "{bytes:?}");
                let tail = core::str::from_utf8(bytes.get(1..).expect("escape prefix")).expect("printable tail");
                for ch in tail.chars() {
                    assert_eq!(keys.pop(), Some(Key::Char(ch)), "{bytes:?}");
                }
                assert_eq!(keys.pop(), None, "{bytes:?}");
            } else {
                check(&mut keys, core::slice::from_ref(expected), bytes, split);
            }
        }
    }
    for control in 1_u8..=26 {
        let expected = match control {
            8 => Key::Backspace,
            9 => Key::Tab,
            10 | 13 => Key::Enter,
            1..=7 | 11..=12 | 14..=26 => Key::Control(b'a'.saturating_add(control.saturating_sub(1))),
            _ => unreachable!("range is the control letters"),
        };
        let mut decoder = Decoder::new(0);
        let mut keys = Queue::with_capacity(KEY_ROOM);
        decoder.read(&[control], &mut keys);
        check(&mut keys, &[expected], &[control], 0);
    }

    let red = Some(Some(Rgb { red: 255, green: 170, blue: 0 }));
    let rows: &[(&[u8], Option<Option<Rgb>>, &[Key])] = &[
        (b"\x1b]11;rgb:f/a/0\x07", red, &[]),
        (b"\x1b]11;rgb:F/A/0\x1b\\", red, &[]),
        (b"\x1b]11;rgb:ff/aa/00\x07", red, &[]),
        (b"\x1b]11;rgb:FF/AA/00\x1b\\", red, &[]),
        (b"\x1b]11;rgb:fff/aaa/000\x07", red, &[]),
        (b"\x1b]11;rgb:FFF/AAA/000\x1b\\", red, &[]),
        (b"\x1b]11;rgb:ffff/aaaa/0000\x07", red, &[]),
        (b"\x1b]11;rgb:FFFF/AAAA/0000\x1b\\", red, &[]),
        (b"\x1b]11;rgb:12f/34ab/5\x1b\\", Some(Some(Rgb { red: 0x12, green: 0x34, blue: 0x55 })), &[]),
        (b"\x1b]11;rgb:fffff/aa/00\x07", Some(None), &[]),
        (b"\x1b]11;rgb:ff/aaaaa/00\x07", Some(None), &[]),
        (b"\x1b]11;rgb:ff/aa/00000\x07", Some(None), &[]),
        (b"\x1b]11;rgb:/aa/00\x07", Some(None), &[]),
        (b"\x1b]11;rgb:ff//00\x07", Some(None), &[]),
        (b"\x1b]11;rgb:ff/aa/\x07", Some(None), &[]),
        (b"\x1b]11;rgba:ff/aa/00/ff\x1b\\", Some(None), &[]),
        (b"\x1b]11;rgb:gg/aa/00\x07", Some(None), &[]),
        (b"\x1b]11;rgb:ff/aa/00/11\x07", Some(None), &[]),
        (b"\x1b]11\x07", Some(None), &[]),
        (b"\x1b]0;title\x07", None, &[]),
        (b"\x1b]110;rgb:ff/aa/00\x1b\\", None, &[]),
        (b"\x1b]0;title\x1b\\\x1b]11;rgb:f/a/0\x07", red, &[]),
        (b"\x1b]11;rgb:f/a/0\x07\x1b]11;unreadable\x07", red, &[]),
        (b"\x1b]11;unreadable\x07\x1b]11;rgb:f/a/0\x07", Some(None), &[]),
        (b"x\x1b]11;rgb:f/a/0\x07q", red, &[Key::Char('x'), Key::Char('q')]),
    ];
    let mut failures = List::uncapped();
    for (source, expected, expected_keys) in rows {
        for split in 0..=source.len() {
            let mut decoder = Decoder::new(0);
            decoder.answers();
            let mut keys = Queue::with_capacity(KEY_ROOM);
            decoder.read(source.get(..split).expect("split inside answer"), &mut keys);
            decoder.read(source.get(split..).expect("split inside answer"), &mut keys);
            if decoder.background() != *expected || !keys.iter().eq(expected_keys.iter()) {
                failures.push((source, split, decoder.background(), keys.pop())).expect("test diagnostics fit");
                break;
            }
        }
    }
    assert!(failures.is_empty(), "answer rows (source, split, background, first key): {failures:?}");
    // Count the complete answer, including its introducer and terminator.
    for terminator in [b"\x07".as_slice(), b"\x1b\\"] {
        for length in [64_usize, 65] {
            let padding =
                length.checked_sub(7).expect("prefix fits").checked_sub(terminator.len()).expect("ending fits");
            let source =
                bytes::concat(&[b"\x1b]11;\x1bX", [b'x'; 60].get(..padding).expect("small padding"), terminator, b"q"]);
            for split in 0..=source.len() {
                let mut decoder = Decoder::new(0);
                decoder.answers();
                let mut keys = Queue::with_capacity(KEY_ROOM);
                decoder.read(source.get(..split).expect("split inside bounded answer"), &mut keys);
                decoder.read(source.get(split..).expect("split inside bounded answer"), &mut keys);
                assert_eq!(
                    decoder.background(),
                    if length == 64 { Some(None) } else { None },
                    "{length}, {split}, {terminator:?}"
                );
                check(&mut keys, &[Key::Char('q')], &source, split);
                decoder.read(b"\x1b]11;rgb:f/a/0\x07", &mut keys);
                assert_eq!(decoder.background(), if length == 64 { Some(None) } else { red });
                check(&mut keys, &[], &source, split);
            }
        }
    }
}
#[test]
fn shell_editing_sequences_decode_whole_and_across_reads() {
    for (bytes, expected) in [
        (b"\x1b\x7f".as_slice(), Key::AltBackspace),
        (b"\x1b\x08", Key::AltBackspace),
        (b"\x1b[1;5D", Key::ControlLeft),
        (b"\x1b[1;5C", Key::ControlRight),
        (b"\x1b[1;3D", Key::AltLeft),
        (b"\x1b[1;3C", Key::AltRight),
    ] {
        let mut keys = Queue::with_capacity(KEY_ROOM);
        for split in 0..=bytes.len() {
            let mut decoder = Decoder::new(0);
            if split == 1 {
                decoder.answers();
            }
            let (prefix, suffix) = bytes.split_at(split);
            decoder.read(prefix, &mut keys);
            if !suffix.is_empty() {
                assert!(keys.is_empty(), "{bytes:?}, split {split}: partial key");
            }
            decoder.read(suffix, &mut keys);
            check(&mut keys, core::slice::from_ref(&expected), bytes, split);
        }
    }
    let mut decoder = Decoder::new(0);
    let mut keys = Queue::with_capacity(KEY_ROOM);
    decoder.read(b"\x1b", &mut keys);
    check(&mut keys, &[Key::Escape], b"\x1b", 1);
    decoder.read(b"\x7f\x1bb", &mut keys);
    check(&mut keys, &[Key::Backspace, Key::Alt('b')], b"\x7f\x1bb", 1);
}

#[test]
fn other_window_keys_decode_whole_and_across_reads() {
    for (bytes, expected) in [(b"\x1b[5;3~".as_slice(), Key::AltPageUp), (b"\x1b[6;3~", Key::AltPageDown)] {
        other_window_sequence(bytes, Some(expected));
    }
    for byte in 0_u8..=0x1f {
        let expected = match byte {
            0x08 => Some(Key::AltBackspace),
            0x00 | b'\t' | b'\r' | b'\n' | 0x1b..=0x1f => None,
            _ => Some(Key::ControlAlt(b'a'.saturating_add(byte.saturating_sub(1)))),
        };
        other_window_sequence(&[0x1b, byte], expected);
    }
    other_window_sequence(b"\x1b\x7f", Some(Key::AltBackspace));
}

fn other_window_sequence(bytes: &[u8], expected: Option<Key>) {
    let source = bytes::concat(&[bytes, b"a"]);
    for split in 0..=bytes.len() {
        let mut decoder = Decoder::new(0);
        if split == 1 {
            decoder.answers(); // Only during the background wait can a lone ESC be held.
        }
        let mut keys = Queue::with_capacity(KEY_ROOM);
        let (prefix, suffix) = source.split_at(split);
        decoder.read(prefix, &mut keys);
        decoder.read(suffix, &mut keys);
        if let Some(key) = &expected {
            assert_eq!(keys.pop().as_ref(), Some(key), "{bytes:?}, split {split}");
        }
        check(&mut keys, &[Key::Char('a')], bytes, split);
    }
}

#[test]
fn a_read_ending_in_escape_delivers_it_immediately() {
    for (first, next, expected) in [
        (b"\x1b".as_slice(), b"".as_slice(), &[Key::Escape][..]),
        (b"\x1b", b"[A", &[Key::Escape, Key::Char('['), Key::Char('A')]),
        (b"x\x1b", b"z", &[Key::Char('x'), Key::Escape, Key::Char('z')]),
    ] {
        let mut decoder = Decoder::new(0);
        let mut keys = Queue::with_capacity(KEY_ROOM);
        decoder.read(first, &mut keys);
        // The first read itself must deliver Escape, before a further read.
        let mut prior = Queue::with_capacity(KEY_ROOM);
        for _ in 0..keys.len() {
            prior.push(keys.pop().expect("queued key"));
        }
        assert_eq!(prior.iter().last(), Some(&Key::Escape));
        decoder.read(next, &mut prior);
        check(&mut prior, expected, first, first.len());
    }
}
#[test]
fn escape_is_held_only_until_the_background_wait_ends() {
    for (first, expected) in [(b"\x1b".as_slice(), &[][..]), (b"x\x1b", &[Key::Char('x')][..])] {
        let mut decoder = Decoder::new(0);
        decoder.answers();
        let mut keys = Queue::with_capacity(KEY_ROOM);
        decoder.read(first, &mut keys);
        check(&mut keys, expected, first, 0);
        decoder.end_background_wait(&mut keys);
        check(&mut keys, &[Key::Escape], first, 0);
        decoder.read(b"\x1b", &mut keys);
        check(&mut keys, &[Key::Escape], first, 0);
        decoder.read(b"\x1b]11;rgb:f/a/0\x07", &mut keys);
        check(&mut keys, &[], first, 0);
    }
}
#[test]
fn unknown_and_overlong_sequences_are_dropped_whole() {
    for sequence in [b"\x1b[99~".as_slice(), b"\x1b[12345678901234~", b"\x1bOQ"] {
        for split in 2..=sequence.len() {
            let mut decoder = Decoder::new(0);
            let mut keys = Queue::with_capacity(KEY_ROOM);
            decoder.read(sequence.get(..split).expect("split in sequence"), &mut keys);
            decoder.read(sequence.get(split..).expect("split in sequence"), &mut keys);
            decoder.read(b"q", &mut keys);
            check(&mut keys, &[Key::Char('q')], sequence, split);
        }
    }
}
// Eight payload bytes, for both the ASCII and mixed UTF-8 fixtures.
const PASTE_BOUND: u32 = 8;
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

fn check_paste_splits(payload: &[u8], after: &[u8], bound: u32, expected: &[Key]) {
    let source = [PASTE_START, payload, PASTE_END, after].concat();
    // As with other sequences, a read containing only ESC is Escape.
    for split in 2..=source.len() {
        let mut decoder = Decoder::new(bound);
        let mut keys = Queue::with_capacity(KEY_ROOM);
        decoder.read(source.get(..split).expect("split in paste input"), &mut keys);
        decoder.read(source.get(split..).expect("split in paste input"), &mut keys);
        check(&mut keys, expected, payload, split);
    }
}

#[test]
fn pastes_at_the_bound_keep_every_byte() {
    const EMPTY_BOUND: u32 = 0;
    for (bound, payload) in [(PASTE_BOUND, "aé🙂z".as_bytes()), (PASTE_BOUND, b"1234567\xc3"), (EMPTY_BOUND, b"")] {
        check_paste_splits(payload, b"", bound, &[Key::Paste(bytes::copy_of(payload))]);
    }
}

#[test]
fn pastes_one_byte_past_the_bound_are_refused_whole() {
    const EMPTY_BOUND: u32 = 0;
    for (bound, payload) in [(PASTE_BOUND, b"123456789".as_slice()), (EMPTY_BOUND, b"x")] {
        check_paste_splits(payload, b"", bound, &[Key::PasteTooLong]);
    }
}

#[test]
fn a_thousand_byte_paste_keeps_breaks_and_multibyte_text() {
    const READ_BOUND: u32 = 4_096;
    // Each copy is ten bytes, making the payload 1,000 bytes.
    const COPIES: usize = 100;
    let payload = "a\r\né🙂z".as_bytes().repeat(COPIES);
    check_paste_splits(&payload, b"", READ_BOUND, &[Key::Paste(bytes::copy_of(&payload))]);
}

#[test]
fn keys_after_a_refused_paste_decode_as_usual() {
    check_paste_splits(b"123456789", b"a", PASTE_BOUND, &[Key::PasteTooLong, Key::Char('a')]);
}

#[test]
fn a_false_paste_end_is_kept_as_payload() {
    let payload = b"a\x1b[201x\x1b";
    check_paste_splits(payload, b"", PASTE_BOUND, &[Key::Paste(bytes::copy_of(payload))]);
}

#[test]
fn a_false_paste_end_can_take_a_paste_past_its_bound() {
    // Only the two printable bytes would fit if the false marker did not count.
    const PRINTABLE_BYTES: u32 = 2;
    check_paste_splits(b"a\x1b[201x", b"", PRINTABLE_BYTES, &[Key::PasteTooLong]);
}
