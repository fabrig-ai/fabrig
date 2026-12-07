//! The keys screen (temper/docs/design/client/tui/pages/keys.md, 6).
use super::{columns, padded, span, text};
use crate::{
    look,
    words::{Word, Words},
};
use skein_ui::{Builder, Role};

const WIDE: u16 = 79;
const GROUP_COLUMNS: usize = 26;
const KEY_COLUMNS: usize = 11;
const MOVING: [&str; 8] = ["↑ ↓ ^p ^n", "PgUp PgDn", "Alt-v ^v", "Alt-PgUp", "Alt-PgDn", "^Alt-v", "Home End", "Esc"];
const CHAT: [&str; 6] = ["Enter", "r", "d ⌫ Del", "o", "n", "c"];
const BOX: [&str; 6] = ["Esc", "^g", "←", "?", "/", "/ a word"];

// A group's phrase holds its head followed by one description per key.
#[expect(clippy::disallowed_methods, reason = "split validated phrase text into the group's lines")]
fn cell(b: &mut Builder, keys: &[&str], group: &[u8], line: usize) -> usize {
    let group = core::str::from_utf8(group).expect("keys group is UTF-8");
    if line == 0 {
        let head = group.lines().next().expect("keys group has a heading").as_bytes();
        span(b, head, Some(look::HEAD));
        return columns(head);
    }
    let Some(key) = keys.get(line.saturating_sub(1)) else { return 0 };
    let description = group.lines().nth(line).expect("each key has a description").as_bytes();
    span(b, &padded(key.as_bytes(), KEY_COLUMNS), None);
    span(b, description, Some(look::HINT));
    KEY_COLUMNS.saturating_add(columns(description))
}

fn stack(b: &mut Builder, keys: &[&str], group: &[u8]) {
    text(b, Role::Paragraph, b"", None);
    for line in 0..=keys.len() {
        b.open(Role::Paragraph);
        cell(b, keys, group, line);
        b.close();
    }
}

pub(super) fn draw(b: &mut Builder, width: u16, team: bool, words: &Words) {
    let digits = if team { "1 2 3 4 5" } else { "1 2 3 4" };
    let tab_keys = ["Tab ⇧Tab", digits, "Enter ␣"];
    let moving = words.say(Word::KeysMoving, &[]);
    let chat = words.say(Word::KeysChat, &[]);
    let composer = words.say(Word::KeysBox, &[]);
    let tabs = words.say(Word::KeysTabs, &[]);
    b.open(Role::Region);
    b.region(look::SECTIONS);
    text(b, Role::Heading { level: 1 }, &words.say(Word::KeysHead, &[]), Some(look::HEAD));
    if width == 0 || width >= WIDE {
        text(b, Role::Paragraph, b"", None);
        for line in 0..=MOVING.len().max(CHAT.len()).max(BOX.len()) {
            b.open(Role::Paragraph);
            let used = cell(b, &MOVING, &moving, line);
            span(b, &padded(b"", GROUP_COLUMNS.saturating_sub(used)), None);
            let used = cell(b, &CHAT, &chat, line);
            span(b, &padded(b"", GROUP_COLUMNS.saturating_sub(used)), None);
            cell(b, &BOX, &composer, line);
            b.close();
        }
        stack(b, &tab_keys, &tabs);
    } else {
        stack(b, &MOVING, &moving);
        stack(b, &tab_keys, &tabs);
        stack(b, &CHAT, &chat);
        stack(b, &BOX, &composer);
    }
    b.close();
}
