use crate::{
    Notice, limits,
    paste::{Pastes, marker},
};

#[test]
fn placeholder_words_count_one_line_and_many() {
    assert_eq!(&*marker(1, 1), b"[Pasted text #1 +1 line]");
    assert_eq!(&*marker(3, 25), b"[Pasted text #3 +25 lines]");
}

#[test]
fn paste_and_send_notices_say_how_far_over() {
    let words = super::fixtures::words();
    for (notice, expected) in [
        (Notice::NotPasted { over: 1 }, "Not pasted: that's 1 character over what one message holds."),
        (Notice::NotPasted { over: 3200 }, "Not pasted: that's 3,200 characters over what one message holds."),
        (Notice::PasteTooLong, "Not pasted: that's more than one message holds."),
        (Notice::NotSent { over: 1 }, "Not sent: that's 1 character over what one message holds."),
        (Notice::NotSent { over: 3200 }, "Not sent: that's 3,200 characters over what one message holds."),
    ] {
        assert_eq!(&*words.notice(&notice), expected.as_bytes());
    }
}

#[test]
fn the_threshold_is_in_characters_and_keeps_a_long_pastes_trailing_breaks() {
    const BOUND: u32 = 4096;
    let pastes = Pastes::empty();
    let short = "λ".repeat(800);
    let mut long = short.clone();
    long.push_str("λ\r\n\r");
    let inline = pastes.edit(b"", 0, short.as_bytes(), BOUND).unwrap().unwrap();
    assert_eq!(&*inline.words, short.as_bytes());
    assert!(inline.paste.is_none());
    let block = pastes.edit(b"", 0, long.as_bytes(), BOUND).unwrap().unwrap();
    assert_eq!(&*block.words, b"[Pasted text #1 +2 lines]");
    let mut pastes = pastes;
    pastes.insert(block.paste.unwrap());
    assert_eq!(&*pastes.expand(&block.words, BOUND).unwrap(), (short + "λ\n\n").as_bytes());
}

#[test]
fn a_hundred_kb_placeholder_expands_whole_within_one_box_message() {
    const BOUND: u32 = 106_462;
    let mut pastes = Pastes::empty();
    let mut body = skein_lib::bytes::zeroed(100_000);
    body.fill(b'x');
    let edit = pastes.edit(b"", 0, &body, BOUND).unwrap().unwrap();
    assert_eq!(&*edit.words, b"[Pasted text #1 +1 line]");
    pastes.insert(edit.paste.unwrap());
    assert_eq!(pastes.expand(&edit.words, BOUND).unwrap(), body);
    let mut over = skein_lib::bytes::zeroed(skein_lib::usize_of(BOUND) + 1);
    over.fill(b'x');
    let Err(past) = pastes.edit(b"", 0, &over, BOUND) else { panic!("a paste past the bound is refused") };
    assert_eq!(past, 1);
}

#[test]
fn live_markers_expand_by_occurrence_and_reuse_slots_after_edits() {
    const BOUND: u32 = 1024;
    const TEXT: &[u8] = b"one\ntwo";
    let mut pastes = Pastes::empty();
    let mut words = Box::<[u8]>::default();
    for number in 1..=limits::PASTES {
        let edit = pastes.edit(&words, words.len(), TEXT, BOUND).unwrap().unwrap();
        assert!(edit.words.ends_with(&marker(u64::from(number), 2)));
        pastes.insert(edit.paste.unwrap());
        words = edit.words;
    }
    let inline = pastes.edit(&words, words.len(), TEXT, BOUND).unwrap().unwrap();
    assert!(inline.paste.is_none());
    assert!(inline.words.ends_with(TEXT));

    let repeated = b"[Pasted text #2 +2 lines] [Pasted text #2 +2 lines] [Pasted text #1 +3 lines]";
    pastes.retain(repeated);
    let expired = b"[Pasted text #1 +2 lines]";
    assert_eq!(&*pastes.expand(expired, BOUND).unwrap(), expired);
    assert_eq!(&*pastes.expand(repeated, BOUND).unwrap(), b"one\ntwo one\ntwo [Pasted text #1 +3 lines]");
    assert_eq!(pastes.expand(repeated, 16).unwrap_err(), 25);
    let edit = pastes.edit(repeated, repeated.len(), TEXT, BOUND).unwrap().unwrap();
    assert!(edit.words.ends_with(b"[Pasted text #3 +2 lines]"));
}
