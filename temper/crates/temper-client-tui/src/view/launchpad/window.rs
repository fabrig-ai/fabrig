//! The open tab's row window (temper/docs/design/client/tui/pages/launchpad.md, 1).
use super::{Entry, Launchpad, Line, add_tick};
use crate::{
    Tab,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{List, bytes::concat};
use skein_ui::phrases::Hole;

#[derive(Debug)]
pub(super) struct Window {
    pub first: usize,
    pub after: usize,
    pub top: bool,
    pub closed: bool,
    pub lower: bool,
}

impl Window {
    pub(super) const fn new(first: usize, after: usize) -> Self {
        Self { first, after, top: true, closed: true, lower: true }
    }
}

impl Launchpad {
    pub(crate) const fn window_first(&self) -> usize {
        self.window.first
    }

    /// The number of entries in the seated window, not counting its headings or hints.
    pub(crate) fn window_rows(&self) -> u32 {
        u32::try_from(self.window.after.saturating_sub(self.window.first).max(1)).expect("window entries fit u32")
    }

    pub(crate) fn seat(&mut self, held: usize, rows: usize, words: &Words) {
        let len = self.entries.as_slice().len();
        let mut window = Window::new(0, len);
        let mut picked = None;
        if let Some((row, _)) = self.picked {
            for (index, entry) in self.entries.iter().enumerate() {
                if entry.selection() == Some(row) {
                    picked = Some(index);
                    break;
                }
            }
            if picked.is_none() {
                self.picked = None;
            }
        }
        if rows != 0 && len != 0 {
            let room = rows.saturating_sub(self.fixed_rows(words));
            let first = match picked {
                Some(pick) => held.min(pick),
                None => 0,
            };
            window = self.fit(first, room, words);
            if let Some(pick) = picked {
                while window.after <= pick {
                    window = self.fit(window.first.saturating_add(1), room, words);
                }
            }
        }
        for entry in self.entries.as_slice().iter().take(window.after).skip(window.first) {
            if let Entry::Activity(row) = entry {
                add_tick(&mut self.tick, row.tick);
            }
        }
        self.window = window;
    }

    fn fixed_rows(&self, words: &Words) -> usize {
        let width = self.inner();
        let before = paragraph_rows(&self.before, width);
        let after = paragraph_rows(&self.after, width);
        let alert = match &self.alert {
            Some(alert) => wrapped(&concat(&[b"! ", alert]), width),
            None => 0,
        };
        let notes = self.notes.rows(width, words);
        let tour = match &self.tour {
            Some(tour) => tour.rows(width),
            None => 0,
        };
        self.summary
            .rows(width)
            .saturating_add(tour)
            .saturating_add(before)
            .saturating_add(after)
            .saturating_add(alert)
            .saturating_add(notes)
            .saturating_add(usize::from(notes != 0))
    }

    fn top_rows(&self, first: usize, words: &Words) -> usize {
        if first != 0 {
            wrapped(&above(first, words), self.inner())
        } else if self.tab == Some(Tab::Chats) {
            wrapped(&words.say(Word::OpenHead, &[]), self.inner())
        } else {
            0
        }
    }

    fn closed_heading_rows(&self, words: &Words) -> usize {
        1_usize.saturating_add(wrapped(&words.say(Word::ClosedHead, &[]), self.inner()))
    }

    fn lower_rows(&self, after: usize, words: &Words) -> usize {
        let lower = self.below(after, words);
        if lower.is_empty() { 0 } else { wrapped(&lower, self.inner()) }
    }

    fn fit(&self, first: usize, rows: usize, words: &Words) -> Window {
        let len = self.entries.as_slice().len();
        let upper = self.top_rows(first, words);
        let most = len.min(first.saturating_add(rows.max(1)));
        let closed_head = self.closed_heading_rows(words);
        for after in (first.saturating_add(1)..=most).rev() {
            let lower = self.lower_rows(after, words);
            let head = if self.closed_head(first, after) { closed_head } else { 0 };
            let used = after.saturating_sub(first).saturating_add(upper).saturating_add(lower).saturating_add(head);
            if used <= rows {
                return Window::new(first, after);
            }
        }
        let mut window = Window::new(first, first.saturating_add(1));
        if self.tab == Some(Tab::Chats) {
            self.chat_edges(&mut window, rows.saturating_sub(1), words);
        }
        window
    }

    // A one-row window takes the row before its headings and hints.
    fn chat_edges(&self, window: &mut Window, mut spare: usize, words: &Words) {
        let top = self.top_rows(window.first, words);
        window.top = top <= spare;
        if window.top {
            spare = spare.saturating_sub(top);
        }
        if self.closed_head(window.first, window.after) {
            let closed = self.closed_heading_rows(words);
            window.closed = closed <= spare;
            if window.closed {
                spare = spare.saturating_sub(closed);
            }
        }
        window.lower = self.lower_rows(window.after, words) <= spare;
    }

    pub(super) fn closed_head(&self, first: usize, after: usize) -> bool {
        self.tab == Some(Tab::Chats) && first <= self.open_chats && after > self.open_chats
    }

    pub(super) fn below(&self, after: usize, words: &Words) -> Box<[u8]> {
        let remaining = self.entries.as_slice().len().saturating_sub(after);
        let more = if remaining == 0 {
            Box::default()
        } else {
            let what = if self.tab == Some(Tab::Chats) && after >= self.open_chats {
                Word::MoreClosed
            } else {
                Word::MoreBelow
            };
            words.say(what, &[Hole::Number(u64::try_from(remaining).expect("rows fit"))])
        };
        if self.tab == Some(Tab::Chats) {
            let verb = if self.closed_shown { Word::HideClosed } else { Word::ShowClosed };
            let hint = words.say(verb, &[]);
            let separator = "  ·  ".as_bytes();
            if self.no_open_chats && self.entries.is_empty() {
                return concat(&[b"  ", &words.say(Word::NoOpenChats, &[]), separator, &hint]);
            }
            if more.is_empty() {
                return concat(&[b"  ", &hint]);
            }
            return concat(&[b"  ", &more, separator, &hint]);
        }
        if more.is_empty() { more } else { concat(&[b"  ", &more]) }
    }
}

pub(super) fn above(first: usize, words: &Words) -> Box<[u8]> {
    let count = u64::try_from(first).expect("rows fit");
    concat(&[b"  ", &words.say(Word::MoreAbove, &[Hole::Number(count)])])
}

fn paragraph_rows(lines: &List<Line>, width: usize) -> usize {
    let mut total = 0_usize;
    for line in lines {
        total = total.saturating_add(wrapped(&line.words, width));
    }
    total
}

/// Count a plain paragraph's lines. Like the canvas, keep the suffix after the last space on a wrap.
#[expect(clippy::disallowed_methods, reason = "the renderer wraps validated UTF-8 by display cell")]
pub(in crate::view) fn wrapped(text: &[u8], width: usize) -> usize {
    let mut count = 1_usize;
    let mut used = 0_usize;
    let mut space = None;
    for glyph in core::str::from_utf8(text).expect("view words are UTF-8").chars() {
        if glyph == '\n' {
            count = count.saturating_add(1);
            used = 0;
            space = None;
            continue;
        }
        let cells = usize::from(skein_ui_screen::width(glyph));
        if cells == 0 || cells > width {
            continue;
        }
        if used.saturating_add(cells) > width {
            count = count.saturating_add(1);
            used = match space {
                Some(space) => used.saturating_sub(space),
                None => 0,
            };
            if used.saturating_add(cells) > width {
                count = count.saturating_add(1);
                used = 0;
            }
            space = None;
        }
        used = used.saturating_add(cells);
        if glyph == ' ' {
            space = Some(used);
        }
    }
    count
}
