//! Older-chat notice text against the shell contract (smith/docs/design/shell/settings.md, 1.3).

#![cfg(test)]

use smith_local_domain::{Failure, Notice, Older, StoreFailure, StoreFamily};
use smith_local_protocol::notice_text;

/// The older-chat words, beside the crate.
#[expect(clippy::disallowed_macros, reason = "the test embeds its package's older-chat words as expected output")]
const OLDER_CHATS: &str = include_str!("../older-chats.txt");

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "deterministic document parsing and comparison use ordinary Rust"
)]
fn older_store_words_match_all_three_blockquotes_verbatim() {
    const CHAT: &str = "<chat>";
    // Enough room for each blockquote and the terminal's newline.
    const NOTICE_BYTES: u32 = 2048;
    let quotes: Vec<_> = OLDER_CHATS
        .lines()
        .filter_map(|line| line.strip_prefix("> "))
        .filter(|line| line.starts_with("Chat "))
        .collect();
    let reasons = [Older::Unrecorded, Older::Layout(StoreFamily::Store), Older::Layout(StoreFamily::Transcript)];
    assert_eq!(quotes.len(), reasons.len());
    for (why, quoted) in reasons.into_iter().zip(quotes) {
        let notice = Notice::Failure(Failure::Store { turn: None, reason: StoreFailure::OlderBuild { why } });
        let text = notice_text(&notice, CHAT.as_bytes(), &[], NOTICE_BYTES);
        assert_eq!(core::str::from_utf8(&text).expect("UTF-8 operator words"), format!("{quoted}\n"), "{why:?}");
    }
}
