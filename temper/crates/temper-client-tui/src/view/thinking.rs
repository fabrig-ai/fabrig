//! A committed turn's display summary (temper/docs/design/client/tui/pages/thinking.md, 1–2).
use super::{foot::width, text};
use crate::look;
use jig_client::contract as c;
use skein_lib::bytes::concat;
use skein_ui::{Builder, Role, Run};

const INDENT: u32 = 2;
const PREVIEW_ROWS: u32 = 3;
pub(super) const ELLIPSIS: &str = "…";
const WHOLE_HINT: &str = " Ctrl-t shows it whole";

#[expect(clippy::disallowed_methods, reason = "committed summary text was validated as UTF-8")]
pub(super) fn summary(turn: &c::Turn) -> Option<&str> {
    for message in &turn.messages {
        if message.speaker != c::Speaker::Assistant {
            continue;
        }
        for block in &message.blocks {
            if let c::Block::Thinking(text) = block {
                let words = core::str::from_utf8(text.bytes()).expect("committed summary is UTF-8");
                if !words.trim().is_empty() {
                    return Some(words);
                }
            }
        }
    }
    None
}

fn heading(line: &str) -> Option<(&str, &str)> {
    let (heading, rest) = line.strip_prefix("**")?.split_once("**")?;
    if heading.trim().is_empty() { None } else { Some((heading, rest)) }
}

pub(super) fn label(summary: &str) -> Option<&str> {
    let mut first = None;
    let mut last = None;
    for line in summary.lines() {
        if first.is_none() && !line.trim().is_empty() {
            first = Some(line);
        }
        if let Some((heading, _)) = heading(line) {
            last = Some(heading);
        }
    }
    last.or(first)
}

fn cells(glyph: char) -> u32 {
    u32::from(skein_ui_screen::width(if glyph == '\t' { ' ' } else { glyph }))
}

// Like a screen paragraph, break at the last space in the row, or at its
// width if there is none. An overflowing space ends the row by itself.
fn wrap(line: &str, room: u32) -> (usize, usize) {
    let mut used = 0_u32;
    let mut space = None;
    for (at, glyph) in line.char_indices() {
        let next = at.saturating_add(glyph.len_utf8());
        let length = cells(glyph);
        if length > room {
            continue;
        }
        let blank = glyph == ' ' || glyph == '\t';
        used = used.saturating_add(length);
        if used > room {
            return if blank { (at, next) } else { space.unwrap_or((at, at)) };
        }
        if blank {
            space = Some((at, next));
        }
    }
    (line.len(), line.len())
}

/// The longest complete words that leave the requested room for the suffix.
pub(super) fn word_prefix(line: &str, room: u32) -> &str {
    let mut used = 0_u32;
    let mut word = 0;
    let mut blank = true;
    for (at, glyph) in line.char_indices() {
        let space = glyph.is_whitespace();
        if space && !blank {
            word = at;
        }
        used = used.saturating_add(cells(glyph));
        if used > room {
            return line.get(..word).expect("word ends at a character boundary");
        }
        blank = space;
    }
    line.trim_end()
}

fn span(b: &mut Builder, words: &[u8], strong: bool) {
    if !words.is_empty() {
        b.open(Role::Text);
        b.style(look::THINKING);
        b.run(if strong { Run::Strong } else { Run::Plain }, words);
        b.close();
    }
}

fn paragraph(b: &mut Builder, head: &[u8], body: &[u8], hint: Option<&[u8]>) {
    b.open(Role::Paragraph);
    span(b, head, true);
    span(b, body, false);
    if let Some(hint) = hint {
        text(b, Role::Text, ELLIPSIS.as_bytes(), Some(look::THINKING));
        text(b, Role::Text, hint, Some(look::HINT));
    }
    b.close();
}

fn whole(b: &mut Builder, summary: &str) {
    for line in summary.lines() {
        if !line.trim().is_empty() {
            let (head, body) = heading(line).unwrap_or(("", line));
            paragraph(b, head.as_bytes(), body.as_bytes(), None);
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "joining two validated UTF-8 runs preserves UTF-8")]
fn preview(b: &mut Builder, summary: &str, room: u32) {
    let mut lines = summary.lines().filter(nonblank).peekable();
    let mut drawn = 0_u32;
    for _line in 0..PREVIEW_ROWS {
        let Some(line) = lines.next() else { break };
        let (head, body) = heading(line).unwrap_or(("", line));
        let joined = concat(&[head.as_bytes(), body.as_bytes()]);
        let mut line = core::str::from_utf8(&joined).expect("joined summary is UTF-8");
        let mut bold = head.len();
        for _row in 0..PREVIEW_ROWS.saturating_sub(drawn) {
            let (end, next) = wrap(line, room);
            let row = line.get(..end).expect("wrap ends at a character boundary");
            drawn = drawn.saturating_add(1);
            let (row, hint) = if drawn == PREVIEW_ROWS && (next < line.len() || lines.peek().is_some()) {
                let dots = width(ELLIPSIS.as_bytes());
                let hint = if width(WHOLE_HINT.as_bytes()).saturating_add(dots) <= room { WHOLE_HINT } else { "" };
                (
                    word_prefix(row, room.saturating_sub(dots).saturating_sub(width(hint.as_bytes()))),
                    Some(hint.as_bytes()),
                )
            } else {
                (row, None)
            };
            let (head, body) = row.as_bytes().split_at(bold.min(row.len()));
            paragraph(b, head, body, hint);
            if drawn == PREVIEW_ROWS {
                return;
            }
            if next == line.len() {
                break;
            }
            bold = bold.saturating_sub(next);
            line = line.get(next..).expect("wrap resumes at a character boundary");
        }
    }
}

fn nonblank(line: &&str) -> bool {
    !line.trim().is_empty()
}

pub(super) fn draw(b: &mut Builder, summary: &str, expanded: bool, columns: u32) {
    b.style(look::THINKING_MARK);
    if expanded {
        whole(b, summary);
    } else if let Some(room) = columns.checked_sub(INDENT)
        && room > 0
    {
        preview(b, summary, room);
    }
}
