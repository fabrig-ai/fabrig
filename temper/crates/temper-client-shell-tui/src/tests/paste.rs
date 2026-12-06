//! The paste's path from a key to the displayed box and the root's request (client/tui/pages/paste.md, 1).
use super::*;

const BOUND: usize = 8192; // The chat fixture's Me.words_bytes.
const BOX_MESSAGE_BYTES: u32 = 106_462; // temper-box init's Me.words_bytes.
const TWO: &[u8] = b"M1\nM2";
const THREE: &[u8] = b"L1\nL2\nL3";
const MARK_TWO: &[u8] = b"[Pasted text #1 +2 lines]";

fn chat() -> Host {
    close::opened(b"Pasting into a chat").0
}

fn press(host: &mut Host, key: Key) -> Duties {
    host.frame();
    host.report(Report::Key(key))
}

fn paste(host: &mut Host, words: &[u8]) {
    empty(&press(host, Key::Paste(words.into())));
}

fn type_text(host: &mut Host, words: &str) {
    for ch in words.chars() {
        empty(&press(host, Key::Char(ch)));
    }
}

fn send(host: &mut Host) -> w::Ask {
    let duties = press(host, Key::Enter);
    let mut duties = admit(host, duties);
    if sent_ask(&duties).is_empty() {
        let due = root::next_deadline(&host.root).expect("message retry");
        host.clocks(due, host.env.wall);
        duties.asked.extend(host.report(Report::Due).asked);
    }
    let mut asks = sent_ask(&duties);
    assert_eq!(asks.len(), 1, "one composer request: {asks:?}");
    asks.pop().unwrap().1
}

fn sent(host: &mut Host, expected: &[u8]) {
    let w::Ask::Message(message) = send(host) else { panic!("one chat message") };
    assert_eq!(message.words.as_ref(), expected);
}

#[test]
fn a_hundred_kb_paste_into_a_talk_is_sent_and_drawn_whole() {
    let mut host = talk::talk_host_with_words(BOX_MESSAGE_BYTES);
    let line = vec![b'x'; 100_000];
    paste(&mut host, &line);
    assert_eq!(host.words(), b"[Pasted text #1 +1 line]");
    assert!(text(&mut host).contains("[Pasted text #1 +1 line]"));
    let w::Ask::Talk(talk) = send(&mut host) else { panic!("one talk message") };
    assert_eq!(talk.words.as_ref(), line);
    host.frame();
    assert!(host.tree().nodes().iter().any(|node| node.text.iter().any(|run| run.text.as_ref() == line.as_slice())));
}

#[test]
fn a_talk_refuses_a_paste_past_the_box_message_bound() {
    let mut host = talk::talk_host_with_words(BOX_MESSAGE_BYTES);
    let past = vec![b'x'; usize::try_from(BOX_MESSAGE_BYTES).unwrap() + 3200];
    paste(&mut host, &past);
    assert_eq!(host.words(), b"");
    assert!(text(&mut host).contains("Not pasted: that's 3,200 characters over what one message holds."));
}

#[test]
fn a_six_hundred_byte_line_stays_whole() {
    let mut host = chat();
    let line = [b'x'; 600];
    paste(&mut host, &line);
    assert_eq!(host.words(), line);
    sent(&mut host, &line);
}

#[test]
fn twenty_five_cr_lines_are_one_marker_and_send_as_lf() {
    let mut host = chat();
    let lines: Vec<_> = (1..=25).map(|n| format!("Pasted line {n:02}")).collect();
    let cr = lines.join("\r").replacen('\r', "\r\n", 1) + "\r";
    let lf = lines.join("\n") + "\n";
    empty(&host.report(Report::Resize(Size { columns: 100, rows: 40 })));
    paste(&mut host, cr.as_bytes());
    assert_eq!(host.words(), b"[Pasted text #1 +25 lines]");
    assert!(text(&mut host).contains("[Pasted text #1 +25 lines]"));
    sent(&mut host, lf.as_bytes());
    let shown = text(&mut host);
    for (n, line) in lines.iter().enumerate() {
        let prefix = if n == 0 { "❯ " } else { "  " };
        assert!(shown.lines().any(|row| row == format!("{prefix}{line}")), "missing {line}: {shown}");
    }
}

#[test]
fn pastes_expand_in_place_among_typed_words() {
    let mut host = chat();
    type_text(&mut host, "a ");
    paste(&mut host, THREE);
    type_text(&mut host, " b ");
    paste(&mut host, TWO);
    assert_eq!(host.words(), b"a [Pasted text #1 +3 lines] b [Pasted text #2 +2 lines]");
    sent(&mut host, b"a L1\nL2\nL3 b M1\nM2");
}

#[test]
fn backspace_takes_a_placeholder_whole_and_elsewhere_one_character() {
    let mut host = chat();
    type_text(&mut host, "a ");
    paste(&mut host, TWO);
    type_text(&mut host, "bx");
    empty(&press(&mut host, Key::Backspace));
    assert_eq!(host.words(), b"a [Pasted text #1 +2 lines]b");
    empty(&press(&mut host, Key::Left));
    empty(&press(&mut host, Key::Backspace));
    assert_eq!(host.words(), b"a b");
    assert_eq!(host.focus.caret, 2);
    sent(&mut host, b"a b");
}

#[test]
fn undo_restores_the_paste_payload_but_not_a_sent_draft() {
    let mut host = chat();
    paste(&mut host, TWO);
    empty(&press(&mut host, Key::Backspace));
    assert_eq!(host.words(), b"");
    empty(&press(&mut host, Key::ControlUnderscore));
    assert_eq!(host.words(), MARK_TWO);
    assert_eq!(usize::try_from(host.focus.caret).unwrap(), MARK_TWO.len());

    empty(&press(&mut host, Key::ControlUnderscore));
    assert_eq!(host.words(), b"", "inserting a whole paste was one edit");
    paste(&mut host, THREE);
    empty(&press(&mut host, Key::Char('!')));
    sent(&mut host, b"L1\nL2\nL3!");
    assert_eq!(host.words(), b"");
    host.frame();
    assert_eq!(host.event_of(&Key::ControlUnderscore), None);
    empty(&press(&mut host, Key::ControlUnderscore));
    assert_eq!(host.words(), b"");
}

#[test]
fn undo_restores_a_deleted_paste_after_its_number_was_reused() {
    let mut host = chat();
    paste(&mut host, TWO);
    empty(&press(&mut host, Key::Backspace));
    paste(&mut host, b"other\nwords");
    assert_eq!(host.words(), MARK_TWO);

    empty(&press(&mut host, Key::ControlUnderscore));
    assert_eq!(host.words(), b"");
    empty(&press(&mut host, Key::ControlUnderscore));
    sent(&mut host, TWO);
}

#[test]
fn a_paste_past_the_message_bound_changes_neither_words_nor_caret() {
    let mut host = chat();
    type_text(&mut host, "x");
    empty(&press(&mut host, Key::Home));
    // The count is in characters, including the x after the paste.
    let long = "λ".repeat(BOUND / 2 + 3199);
    paste(&mut host, long.as_bytes());
    assert_eq!(host.words(), b"x");
    assert_eq!(host.focus.caret, 0);
    assert!(text(&mut host).contains("Not pasted: that's 3,200 characters over what one message holds."));
    // An equal-size message that ends on the boundary is admitted whole.
    paste(&mut host, &vec![b'a'; BOUND - 1]);
    assert_eq!(host.words(), b"[Pasted text #1 +1 line]x");
}

#[test]
fn a_paste_past_the_decoder_bound_says_so_without_an_edit() {
    let mut host = chat();
    paste(&mut host, TWO);
    empty(&press(&mut host, Key::PasteTooLong));
    assert_eq!(host.words(), MARK_TWO);
    assert!(text(&mut host).contains("Not pasted: that's more than one message holds."));
    sent(&mut host, TWO);
}

#[test]
fn enter_past_the_message_bound_keeps_the_placeholder() {
    let mut host = chat();
    let max = vec![b'x'; BOUND];
    paste(&mut host, &max);
    type_text(&mut host, "λ");
    let shown = b"[Pasted text #1 +1 line]\xce\xbb";
    empty(&press(&mut host, Key::Enter));
    assert_eq!(host.words(), shown);
    assert!(text(&mut host).contains("Not sent: that's 1 character over what one message holds."));
    empty(&press(&mut host, Key::ControlUnderscore));
    assert_eq!(host.words(), b"[Pasted text #1 +1 line]", "a refused send does not drop undo");
    sent(&mut host, &max);
}

#[test]
fn leaving_a_chat_keeps_the_pastes_with_its_words() {
    let mut host = chat();
    let task = host.root.pages().chat().expect("a chat").task;
    paste(&mut host, TWO);
    empty(&press(&mut host, Key::Home));
    let duties = press(&mut host, Key::Left);
    admit(&mut host, duties);
    assert!(matches!(host.root.pages().address(), Address::Home { .. }));
    assert_eq!(host.words(), b"");
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task } } });
    let duties = admit_watches(&mut host, duties);
    let watched = watch(&duties, &w::Subject::Task(w::SubjectTask { task }));
    let duties =
        delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(close::task(b"Pasting into a chat", false))));
    admit(&mut host, duties);
    assert_eq!(host.words(), MARK_TWO);
    empty(&press(&mut host, Key::ControlUnderscore));
    assert_eq!(host.words(), MARK_TWO, "returning keeps the draft, not its undo history");
    sent(&mut host, TWO);
}

#[test]
fn a_paste_before_sign_in_keeps_its_text_until_the_box_can_send() {
    let mut host = host();
    assert!(start_local(&mut host, false, true, None, None).local);
    paste(&mut host, TWO);
    empty(&press(&mut host, Key::Enter));
    assert!(text(&mut host).contains("Still signing in"));
    assert_eq!(host.words(), MARK_TWO);

    let signing = host.report(Report::Local { link: Some(local_link("127.0.0.1:8367", LOCAL_SECRET)) });
    let exchange = local_exchange(&signing);
    let duties = reply(&mut host, exchange, sign_in_bytes(&signed_in_answer()));
    admit(&mut host, duties);
    let hello = hello_for_me(&host, launchpad_me(false));
    let duties =
        host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
    let duties = admit(&mut host, duties);
    let me = watch(&duties, &w::Subject::Me);
    let duties = delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(true)));
    admit(&mut host, duties);

    assert_eq!(host.words(), MARK_TWO);
    let duties = press(&mut host, Key::Enter);
    let duties = admit(&mut host, duties);
    let (_, work) = copy_start::one_start(&duties);
    assert_eq!(work.words.as_ref(), TWO);
}

#[test]
fn a_short_paste_drops_its_trailing_line_break() {
    let mut host = chat();
    paste(&mut host, b"hello\n");
    assert_eq!(host.words(), b"hello");
}

#[test]
fn the_link_field_takes_only_its_fitting_prefix() {
    let mut host = host();
    ask(&start(&mut host, None));
    for (suffix, length) in [("xx", 512), ("λ", 511)] {
        let mut words = "x".repeat(511);
        words.push_str(suffix);
        words.push_str(&"x".repeat(87));
        assert_eq!(words.len(), 600);
        paste(&mut host, words.as_bytes());
        assert_eq!(host.state().field(), &words.as_bytes()[..length]);
        empty(&press(&mut host, Key::PasteTooLong));
        assert_eq!(host.state().field(), &words.as_bytes()[..length]);
        assert!(host.state().notice().is_none());
        empty(&press(&mut host, Key::Control(b'u')));
        assert_eq!(host.state().field(), b"");
    }
}
