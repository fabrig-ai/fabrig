use super::fixtures;

use super::fixtures::chat::{CLOSE_GRACE, closing};

use skein_ui::Role;

#[test]
fn a_chats_heading_is_its_first_sentence_or_line_cut_on_a_word() {
    for (title, short) in [
        ("Ship the update", "Ship the update"),
        (
            "okay let's design a small http server in python, using std lib. It should show a page with details about the moon cycle, where are we now in the cycle and when the next full moon will happen",
            "okay let's design a small http server in python, using std lib.",
        ),
        ("Why does it fail? It ran yesterday.", "Why does it fail?"),
        ("Ship it! Then rest.", "Ship it!"),
        ("Fix the build\nthen the docs. And more", "Fix the build"),
        ("Fix it\r\nthen", "Fix it"),
        ("Read 3.5 in lib.rs first. Then", "Read 3.5 in lib.rs first."),
        ("  \n\tIndented first line\nsecond", "Indented first line"),
        (
            "Show the moon cycle on one page, with where we are now and the next moon",
            "Show the moon cycle on one page, with where we are now and the next moon",
        ),
        (
            "Show the moon cycle on one page, with where we are now and the next one again soon",
            "Show the moon cycle on one page, with where we are now and the next one…",
        ),
        (
            "Please write a small http server in python for the moon cycle page, using the standard library",
            "Please write a small http server in python for the moon cycle page…",
        ),
        (&"x".repeat(100), "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx…"),
        (&"é".repeat(100), "ééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé…"),
        (&"é".repeat(72), "éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé"),
        ("", ""),
    ] {
        assert_eq!(crate::common::chat::short_title(title.as_bytes()).as_ref(), short.as_bytes(), "{title:?}");
    }
}

#[test]
fn a_shortened_chat_heading_hints_with_its_whole_title() {
    for (title, shown) in chat_titles() {
        let mut chip = fixtures::chats::line().chip;
        chip.title = fixtures::delegation::document(title.as_bytes());
        let (short, whole, hint) = crate::shared::chat_heading_parts(&chip);
        assert_eq!(short.as_ref(), shown.as_bytes());
        assert_eq!(whole, title.as_bytes());
        assert_eq!(hint, Some(title.as_bytes()));
    }
}

fn chat_titles() -> [(&'static str, &'static str); 2] {
    [
        ("Login fix. Then the docs", "Login fix."),
        (
            // 90 characters, with a space as the 72nd.
            "Please make the login page easier to read and test it on a narrow phone before it launches",
            "Please make the login page easier to read and test it on a narrow phone…",
        ),
    ]
}

#[test]
#[expect(clippy::disallowed_macros, reason = "test constructs Unicode titles and their expected cuts")]
fn a_row_title_is_cut_on_a_word_within_eighty_characters() {
    for (title, expected) in [
        ("Fix the cut", "Fix the cut"),
        ("Short. Another sentence", "Short. Another sentence"),
        (&"abcd ".repeat(20), "abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd…"),
        (&"é".repeat(80), &"é".repeat(80)),
        (&"é".repeat(81), &format!("{}…", "é".repeat(79))),
        (&format!("{} end", "x".repeat(79)), &format!("{}…", "x".repeat(79))),
        (&format!("{}, more", "x".repeat(78)), &format!("{},…", "x".repeat(78))),
        ("", ""),
    ] {
        assert_eq!(crate::common::chat::row_title(title.as_bytes()).as_ref(), expected.as_bytes(), "{title:?}");
        assert_eq!(crate::shared::row_title(title.as_bytes()).as_ref(), expected.as_bytes(), "{title:?}");
    }
}

#[test]
fn a_rename_opens_with_the_short_title() {
    use temper_client_domain::pages::chat_name::Act;
    for (title, shown) in chat_titles() {
        let mut line = fixtures::chats::line();
        line.chip.title = fixtures::delegation::document(title.as_bytes());
        let act = crate::shared::open_chat_rename(line.project, &line.chip);
        let Act::Open { words, .. } = act else { panic!("start a rename") };
        assert_eq!(words.as_ref(), shown.as_bytes());
    }
}

const TITLE: &str = "Fix the login page";
const RENAMED: &str = "Login fix";

fn spec(input: &str, cut: bool) -> jig_client::contract::DocumentText {
    let mut words = fixtures::delegation::document(input.as_bytes());
    words.cut = cut;
    words
}

#[test]
fn only_complete_words_matching_the_title_are_left_out() {
    for (title, input, cut, expected) in [
        (TITLE, TITLE, false, true),
        (RENAMED, TITLE, false, false),
        (TITLE, "Fix the login page\n \r\n\t", false, true),
        (TITLE, "Fix the login page\nMore.", false, false),
        (TITLE, "Fix the login page\n\u{a0}", false, false),
        (TITLE, TITLE, true, false),
        (TITLE, "Fix the login page\n \r\n\t", true, false),
        ("", "", true, false),
        ("", "", false, true),
    ] {
        assert_eq!(crate::shared::only_title(&spec(input, cut), title.as_bytes()), expected, "{input:?}, cut={cut}");
    }
}

#[test]
fn words_past_the_title_skip_only_a_matching_first_line() {
    const BODY: &str = "Fix the login page\nTest on a phone.";
    for (title, input, cut, expected) in [
        (TITLE, TITLE, false, ""),
        (RENAMED, TITLE, false, TITLE),
        (TITLE, TITLE, true, ""),
        (TITLE, "Fix the login page\n \t\r\n", true, ""),
        (TITLE, BODY, false, "Test on a phone."),
        (TITLE, BODY, true, "Test on a phone."),
        (RENAMED, BODY, false, BODY),
        (TITLE, "Fix the login page\n\n More.\n", false, "\n More.\n"),
        (TITLE, "Fix the login page\n\u{a0}", false, "\u{a0}"),
    ] {
        assert_eq!(crate::shared::after_title(&spec(input, cut), title.as_bytes()), expected.as_bytes());
    }
}

#[test]
fn the_close_confirmation_names_each_live_delegates_fate() {
    let tree = closing(Some(CLOSE_GRACE));
    let text = fixtures::text(&tree);
    assert!(skein_lib::bytes::find(&text, b"T12 is cancelled.").is_some());
    assert!(skein_lib::bytes::find(&text, b"T13 moves to you.").is_some());
}

#[test]
fn the_close_confirmation_offers_each_live_delegates_choice() {
    let tree = closing(Some(CLOSE_GRACE));
    assert!(fixtures::find(&tree, Role::Button, b"Take it instead").is_some());
    assert!(fixtures::find(&tree, Role::Button, b"Cancel it instead").is_some());
}
