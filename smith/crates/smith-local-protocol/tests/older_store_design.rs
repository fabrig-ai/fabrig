//! Older-chat notice text against the shell contract (smith/docs/design/shell/settings.md, 1.3).

#![cfg(test)]

use skein_scratch::paths::workspace;
use smith_local_domain::{Failure, Notice, Older, StoreFailure, StoreFamily};
use smith_local_protocol::notice_text;
use std::fs;

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "deterministic document parsing and comparison use ordinary Rust"
)]
fn older_store_words_match_all_three_shell_contract_blockquotes_verbatim() {
    const CHAT: &str = "<chat>";
    // Enough room for each blockquote and the terminal's newline.
    const NOTICE_BYTES: u32 = 2048;
    let documented = fs::read_to_string(workspace().join("smith/docs/design/shell/settings.md"))
        .expect("read smith shell settings design");
    let quotes: Vec<_> = documented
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
