//! What a chat waits on (temper/docs/design/client/tui/pages/waiting.md, 1 to 3).
pub(crate) mod list;
use super::{foot::width, launchpad, text, working};
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of, zeroed},
};
use skein_ui::{Builder, Role, Style};
use temper_client_domain::Domain;
use temper_client_view_parts::shared;

fn state_ink(you: bool) -> Style {
    if you { look::CHAT_WAITING } else { look::HINT }
}

#[derive(Debug)]
pub(crate) struct Row {
    spans: List<(Box<[u8]>, Option<Style>)>,
    tick: Option<Wall>,
}

impl Row {
    pub(super) const fn tick(&self) -> Option<Wall> {
        self.tick
    }

    fn add(&mut self, bytes: Box<[u8]>, style: Option<Style>) {
        if !bytes.is_empty() {
            self.spans.push((bytes, style)).expect("the waiting row has at most eight spans");
        }
    }

    fn hint(&mut self, hint: Box<[u8]>, gap: u32) {
        let mut spaces = zeroed(skein_lib::usize_of(gap));
        spaces.fill(b' ');
        self.add(spaces, None);
        self.add(hint, Some(look::HINT));
    }

    pub(super) fn draw(&self, b: &mut Builder) {
        b.open(Role::Region);
        b.region(look::WAITS_ON);
        b.open(Role::Paragraph);
        for (bytes, style) in &self.spans {
            text(b, Role::Text, bytes, *style);
        }
        b.close();
        b.close();
    }
}

#[expect(clippy::disallowed_methods, reason = "twenty title characters are counted as Unicode scalars")]
fn fit_title(title: &[u8], room: u32, words: &Words) -> Option<Box<[u8]>> {
    let (cut, kept) = launchpad::cut(title, skein_lib::usize_of(room), words);
    if kept == title.len() {
        return Some(cut);
    }
    let prefix = title.get(..kept).expect("cut is a prefix of the title");
    let scalars = core::str::from_utf8(prefix).expect("titles are UTF-8").chars().take(20).count();
    (scalars == 20).then_some(cut)
}

pub(super) fn read(domain: &Domain, columns: u16, wall: Wall, list_available: bool, words: &Words) -> Option<Row> {
    let line = shared::waiting_line(domain, words.view(), wall)?;
    let base = concat(&["◷ ".as_bytes(), &line.lead]);
    let columns = u32::from(columns);
    let mut row = Row { spans: List::with_capacity(8), tick: None };
    let has_detail = !line.before.is_empty();
    if !has_detail && !list_available {
        row.add(copy_of(working::fits(&base, columns)), Some(look::HINT));
        return Some(row);
    }
    let one = if has_detail {
        line.state.is_some()
    } else {
        // Only ended rows can be listed here; the hint still follows the live count.
        domain.pages().chat()?.waiting_delegates(domain.client()) == 1
    };
    let (short_hint, long_hint) =
        if one { (Word::WaitShowsIt, Word::WaitUpShowsIt) } else { (Word::WaitListsThem, Word::WaitUpListsThem) };
    let short_hint = words.say(short_hint, &[]);
    let short_width = width(&short_hint);
    let room = columns.saturating_sub(short_width).saturating_sub(2);
    let base_width = width(&base);
    if base_width <= room {
        let title_width = base_width.saturating_add(width(&line.before)).saturating_add(width(&line.after));
        let separator = words.say(Word::Separator, &[]);
        let long_hint = words.say(long_hint, &[]);
        let long_width = width(&long_hint);
        let long_room = columns.saturating_sub(long_width).saturating_sub(2);
        let levels = if line.state.is_some() { 2_u8 } else { 0 };
        for level in (0..=levels).rev() {
            let state = if level > 0 { line.state.as_deref() } else { None };
            let time = if level > 1 { line.time.as_deref() } else { None };
            let mut used = title_width;
            if let Some(state) = state {
                used = used.saturating_add(width(state)).saturating_add(width(&separator));
            }
            if let Some(time) = time {
                used = used.saturating_add(width(time)).saturating_add(width(&separator));
            }
            if used > room {
                continue;
            }
            let (title, hint, hint_width) = if level == levels && used.saturating_add(width(&line.title)) <= long_room {
                (line.title, long_hint, long_width)
            } else if let Some(title) = fit_title(&line.title, room.saturating_sub(used), words) {
                (title, short_hint, short_width)
            } else {
                continue;
            };
            used = used.saturating_add(width(&title));
            row.add(concat(&[&base, &line.before]), Some(look::HINT));
            row.add(title, None);
            row.add(line.after, Some(look::HINT));
            if let Some(state) = state {
                row.add(copy_of(&separator), Some(look::FAINT));
                row.add(copy_of(state), Some(state_ink(line.yours)));
            }
            if let Some(time) = time {
                row.add(separator, Some(look::FAINT));
                row.add(copy_of(time), Some(look::HINT));
                row.tick = line.next;
            }
            row.hint(hint, columns.saturating_sub(hint_width).saturating_sub(used));
            return Some(row);
        }
        row.add(base, Some(look::HINT));
        let gap = columns.saturating_sub(short_width).saturating_sub(base_width);
        row.hint(short_hint, gap);
    } else {
        row.add(copy_of(working::fits(&base, columns)), Some(look::HINT));
    }
    Some(row)
}
