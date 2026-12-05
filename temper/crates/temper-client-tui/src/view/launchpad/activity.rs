//! Chats' and goals' rows (temper/docs/design/client/tui/pages/launchpad.md, 3–4).
use super::{Entry, Launchpad, add_tick, columns, cut, ink, item, padded, push, refused_lines, span};
use crate::{
    Row, Tab, Tui, look,
    view::working,
    words::{Word, Words},
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::contract as c;
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, Style, phrases::Hole};
use temper_client_domain::{Domain, pages::chats};
use temper_client_view_parts::shared::{self, ChatState};
use temper_client_view_words::words::TimeForm;

#[derive(Debug)]
pub(crate) struct Activity {
    pub row: Row,
    pub title: Box<[u8]>,
    pub state: Box<[u8]>,
    pub paint: Style,
    pub delegates: Box<[u8]>,
    pub at: Box<[u8]>,
    pub tick: Option<Wall>,
    pub closable: bool,
}

#[expect(clippy::disallowed_methods, reason = "sort borrowed bounded rows without changing either read or its order")]
pub(super) fn newest(rows: &List<c::TaskLine>) -> Box<[&c::TaskLine]> {
    let mut ordered = List::with_capacity(rows.len());
    for row in rows {
        ordered.push(row).expect("source rows counted");
    }
    let mut ordered = ordered.into_boxed();
    ordered.sort_unstable_by_key(|row| (Reverse(row.last_activity), row.chip.task));
    ordered
}

pub(super) fn chats(part: &mut Launchpad, root: &Domain, tui: &Tui, me: &c::Me, project: u32, words: &Words) {
    let pages = root.pages();
    let client = root.client();
    let no_read = jig_client::shapes::template(me, project, jig_client::shapes::CHAT).is_none();
    let Some(chats) = pages.chats() else {
        part.chat_return_seen = no_read;
        part.no_open_chats = no_read;
        return;
    };
    let live = chats.live(client);
    let refused = chats.too_large(client);
    part.chat_return_seen = live.is_some() || refused.is_some() || no_read;
    part.no_open_chats = no_read;
    if let Some(rows) = live {
        if part.tab != Some(Tab::Chats) {
            for row in rows {
                if open(row, project, tui) {
                    part.open_chats = part.open_chats.saturating_add(1);
                }
            }
            return;
        }
        for row in newest(rows) {
            if !open(row, project, tui) {
                continue;
            }
            let task = row.chip.task;
            let mut entry = read(row, Row::Chat { task }, false, me, words, part.wall);
            entry.closable = pages.closable_chat(client, task).is_some();
            part.entries.push(Entry::Activity(entry)).expect("launchpad open chats");
        }
        part.open_chats = part.entries.as_slice().len();
        part.no_open_chats = part.open_chats == 0;
    }
    if part.tab != Some(Tab::Chats) {
        return;
    }
    if let Some(refused) = refused {
        refused_lines(&mut part.before, words, &words.say(Word::ChatsTab, &[]), refused);
    }
    if part.closed_shown {
        for row in chats.closed_rows() {
            if row.project != project {
                continue;
            }
            let entry = read(row, Row::Chat { task: row.chip.task }, true, me, words, part.wall);
            part.entries.push(Entry::Activity(entry)).expect("launchpad closed chats");
        }
    }
    if part.no_open_chats && !part.entries.is_empty() {
        push(&mut part.before, Role::Paragraph, &words.say(Word::NoOpenChats, &[]), Some(look::HINT));
    }
    if let Some(task) = tui.wanted_chat() {
        let wanted = Row::Chat { task };
        for entry in &part.entries {
            if entry.selection() == Some(wanted) {
                part.picked = Some((wanted, true));
                break;
            }
        }
    }
}

fn open(row: &c::TaskLine, project: u32, tui: &Tui) -> bool {
    row.project == project && row.ended_at.is_none() && !chats::ended(&row.chip) && !tui.closed_chat(row.chip.task)
}

pub(super) fn read(line: &c::TaskLine, row: Row, closed: bool, me: &c::Me, words: &Words, wall: Wall) -> Activity {
    let (at, mut tick) = words.view().time(TimeForm::Dated, line.last_activity, wall);
    let (state, paint) = if closed {
        (Box::default(), look::CHAT_CLOSED)
    } else {
        let (words, class) = shared::chat_state_with_class(line, me, words.view());
        match class {
            ChatState::Waiting => (words, look::CHAT_WAITING),
            ChatState::Working => {
                add_tick(&mut tick, working::twinkle(wall));
                (concat(&[working::frame(wall), b" ", &words]), look::CHAT_WORKING)
            }
            ChatState::Idle => (words, look::CHAT_IDLE),
        }
    };
    let (title, delegates) = match row {
        Row::Goal { .. } => {
            let delegates = if line.delegates_total == 0 {
                Box::default()
            } else {
                words.say(
                    Word::GoalTasks,
                    &[Hole::Number(u64::from(line.delegates_done)), Hole::Number(u64::from(line.delegates_total))],
                )
            };
            (copy_of(line.chip.title.bytes()), delegates)
        }
        Row::Chat { .. } => (shared::chat_row_title(&line.chip), Box::default()),
        Row::Need { .. } | Row::Role { .. } => unreachable!("activity is a chat or goal"),
    };
    Activity { row, title, state, paint, delegates, at, tick, closable: false }
}

pub(super) fn widths(entries: &List<Entry>) -> (usize, usize, usize) {
    let mut states = 0;
    let mut delegates = 0;
    let mut times = 0;
    for entry in entries {
        if let Entry::Activity(row) = entry {
            states = states.max(columns(&row.state));
            delegates = delegates.max(columns(&row.delegates));
            times = times.max(columns(&row.at));
        }
    }
    (states, delegates, times)
}

const fn gap(width: usize) -> usize {
    if width == 0 { 0 } else { 2 }
}

pub(super) fn draw(b: &mut Builder, row: &Activity, widths: (usize, usize, usize), part: &Launchpad, words: &Words) {
    let picked = part.picks(row.row);
    let room = part.room();
    item(b, picked);
    if row.paint == look::CHAT_CLOSED {
        let space = room.saturating_sub(columns(&row.at)).saturating_sub(2);
        let (title, _) = cut(&row.title, space, words);
        span(b, &padded(&title, space.saturating_add(2)), Some(row.paint));
        span(b, &row.at, Some(row.paint));
    } else {
        let (states, delegates, times) = widths;
        // Keep the time whole and leave a title column. Drop the delegate column first on narrow screens.
        let state_room = room.saturating_sub(times).saturating_sub(5);
        let states = states.min(state_room);
        let delegates =
            if delegates.saturating_add(gap(delegates)) <= state_room.saturating_sub(states) { delegates } else { 0 };
        let tail = times
            .saturating_add(states)
            .saturating_add(gap(states))
            .saturating_add(delegates)
            .saturating_add(gap(delegates));
        let titles = room.saturating_sub(tail).saturating_sub(2);
        let (title, _) = cut(&row.title, titles, words);
        span(b, &padded(&title, titles.saturating_add(2)), None);
        if states != 0 {
            let (state, _) = cut(&row.state, states, words);
            span(b, &padded(&state, states.saturating_add(2)), Some(row.paint));
        }
        if delegates != 0 {
            span(b, &padded(&row.delegates, delegates.saturating_add(2)), Some(look::HINT));
        }
        span(b, &padded(b"", times.saturating_sub(columns(&row.at))), None);
        span(b, &row.at, ink(picked, look::HINT));
    }
    b.close();
}
