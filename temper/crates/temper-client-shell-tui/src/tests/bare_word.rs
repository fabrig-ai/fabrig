//! temper/docs/design/client/tui/pages/launchpad.md, 7, *Commands from a bare word*.
use super::*;
use skein_ui_screen::options;

fn talk_with_word() -> Host {
    with_word(talk::roles_host(), "t")
}

const TALK: fn() -> Host = talk::roles_host;
const SPEED: fn() -> Host = speed_host;
const FAST: &[u8] = b"fast";

fn speed_host() -> Host {
    let mut host = own::picker_host_with_speeds(List::from_boxed(Box::new([w::SettingSpeed {
        name: FAST.into(),
        also: List::with_capacity(0),
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price: 1,
    }])));
    finish_launchpad_wait(&mut host);
    typed(&mut host, b"/model");
    local_keys(&mut host, &[Key::Enter, Key::Enter]);
    host
}

fn local_keys(host: &mut Host, keys: &[Key]) {
    for key in keys {
        host.frame();
        empty(&host.report(Report::Key(key.clone())));
    }
}

#[test]
fn tab_completes_the_first_bare_command_at_the_caret() {
    let mut host = talk_with_word();
    local_keys(&mut host, &[Key::Tab]);
    assert_eq!(host.view.tab(), Some(Tab::Chats));
    assert_eq!(host.words(), b"/talk");
    key_words(&mut host, "z");
    assert_eq!(host.words(), b"/talkz");
}

#[test]
fn t_lists_only_talk_and_theme() {
    let mut host = talk_with_word();
    host.frame();
    let names: Vec<_> = host
        .tree()
        .nodes()
        .iter()
        .filter_map(|node| (node.role == skein_ui::Role::MenuItem).then_some(node.name.as_deref()).flatten())
        .collect();
    assert_eq!(names, [b"/talk".as_slice(), b"/theme"]);
}

#[test]
fn enter_completes_the_active_bare_command_without_running_it() {
    for (fixture, word, keys, expected) in [
        (TALK, "t", [Key::Down, Key::Enter].as_slice(), b"/theme".as_slice()),
        (speed_host, "sp", [Key::Enter].as_slice(), b"/speed".as_slice()),
    ] {
        let mut host = with_word(fixture(), word);
        local_keys(&mut host, keys);
        assert_eq!(host.words(), expected);
        assert_eq!(host.state().place(), None);
        assert_eq!(host.root.pages().listing(), None);
    }
}

fn with_word(mut host: Host, word: &str) -> Host {
    key_words(&mut host, word);
    host
}

#[test]
fn enter_presses_the_command_after_bare_word_completion() {
    for (fixture, word, keys, option) in [
        (TALK, "t", [Key::Tab, Key::Enter].as_slice(), b"Porter".as_slice()),
        (speed_host, "sp", [Key::Enter, Key::Enter].as_slice(), FAST),
    ] {
        let mut host = with_word(fixture(), word);
        local_keys(&mut host, keys);
        assert!(has_option(&host, option), "the command's own list opens");
        assert_eq!(host.words(), b"");
    }
}

#[test]
fn escape_hides_bare_commands_without_clearing_the_words() {
    for (edits, words) in [
        ([].as_slice(), b"t".as_slice()),
        ([Key::Char('e')].as_slice(), b"te".as_slice()),
        ([Key::Char('x'), Key::Backspace].as_slice(), b"t".as_slice()),
    ] {
        let mut host = talk_with_word();
        local_keys(&mut host, &[Key::Escape]);
        local_keys(&mut host, edits);
        assert_eq!(host.words(), words);
        assert!(options::menu(host.tree(), host.view.box_node()).is_none());
    }
}

#[test]
fn leaving_a_bare_word_rearms_its_list_after_escape() {
    for edits in [
        [Key::Backspace, Key::Char('t')].as_slice(),
        [Key::Char(' '), Key::Backspace].as_slice(),
        [Key::Home, Key::Char('/'), Key::Backspace].as_slice(),
    ] {
        let mut host = talk_with_word();
        local_keys(&mut host, &[Key::Escape]);
        local_keys(&mut host, edits);
        assert!(has_option(&host, b"/talk"));
        assert!(!has_option(&host, b"/ask"), "only the bare-word matches return");
    }
}

#[test]
fn enter_starts_one_chat_when_no_bare_list_stands() {
    for (fixture, word, keys, expected) in [
        (SPEED, "spea", [].as_slice(), b"spea".as_slice()),
        (TALK, "t", [Key::Char(' '), Key::Char('x')].as_slice(), b"t x".as_slice()),
        (TALK, "t", [Key::Escape].as_slice(), b"t".as_slice()),
    ] {
        let mut host = with_word(fixture(), word);
        local_keys(&mut host, keys);
        host.frame();
        let duties = host.report(Report::Key(Key::Enter));
        let duties = admit(&mut host, duties);
        let (_, work) = copy_start::one_start(&duties);
        assert_eq!(work.words.as_ref(), expected);
    }
}

#[test]
fn bare_words_in_a_chat_send_a_message() {
    let (mut host, _) = close::opened(b"Chat");
    key_words(&mut host, "t");
    let duties = host.report(Report::Key(Key::Enter));
    let duties = admit(&mut host, duties);
    let asks = sent_ask(&duties);
    let [(_, w::Ask::Message(message))] = asks.as_slice() else { panic!("one chat message: {asks:?}") };
    assert_eq!(message.words.as_ref(), b"t");
}
