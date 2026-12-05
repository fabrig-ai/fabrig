//! Chats' and work's rows (temper/docs/design/client/tui/pages/launchpad.md, 3–4).
use super::{Entry, Launchpad, add_tick, columns, cut, ink, item, padded, push, refused_lines, span};
use crate::{
    Row, Tab, Tui, look,
    view::{waiting, working},
    words::{Word, Words},
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::contract as c;
use skein_lib::{
    List, Wall,
    bytes::{concat, is_utf8, utf8_replaced},
};
use skein_ui::{Builder, Role, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{chat as chat_page, chats, delegation, work},
};
use temper_client_view_parts::shared::{self, ChatState};
use temper_client_view_words::words::TimeForm;

#[derive(Debug)]
pub(crate) struct Activity {
    pub row: Row,
    pub title: Box<[u8]>,
    pub tag: Option<Tag>,
    pub state: Box<[u8]>,
    pub paint: Style,
    pub delegates: Box<[u8]>,
    pub at: Box<[u8]>,
    pub tick: Option<Wall>,
    pub closable: bool,
}

#[derive(Debug)]
pub(crate) struct Tag {
    pub words: Box<[u8]>,
    pub paint: Style,
}

#[expect(clippy::disallowed_methods, reason = "sort borrowed bounded rows without changing either read or its order")]
fn newest(rows: &List<c::TaskLine>) -> Box<[&c::TaskLine]> {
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
            let mut entry = chat(row, task, false, me, words, part.wall);
            if let Some(wait) = delegate_wait(row, root, me, words) {
                entry.state = wait;
            }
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
            let entry = chat(row, row.chip.task, true, me, words, part.wall);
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

fn chat(line: &c::TaskLine, task: u64, closed: bool, me: &c::Me, words: &Words, wall: Wall) -> Activity {
    read(line, Row::Chat { task }, shared::chat_row_title(&line.chip), closed, me, words, wall)
}

fn delegate_wait(line: &c::TaskLine, root: &Domain, me: &c::Me, words: &Words) -> Option<Box<[u8]>> {
    let count = line.chip.details.details.live_delegates;
    // As on browser Home, a wait for news with live delegates means waiting on them.
    if count == 0
        || (line.waits_on != c::WaitsOn::Delegates && line.waits_on != c::WaitsOn::News)
        || chat_page::paused(&line.chip, me)
    {
        return None;
    }
    if count == 1
        && let Some(delegate) = root.pages().lone_delegate(root.client(), line.chip.task)
    {
        let tag = waiting::tag_words(delegation::line_tag(delegate), Some(me.party.number), waiting::Form::Row);
        return Some(words.say(Word::ChatWaitTag, &[Hole::Name(tag)]));
    }
    Some(words.say(Word::ChatWaitCount, &[Hole::Number(u64::from(count))]))
}

pub(super) fn piece(piece: work::Piece, line: &c::TaskLine, me: &c::Me, words: &Words, wall: Wall) -> Activity {
    let mut entry = read(line, Row::Goal { task: piece.task }, piece.title, false, me, words, wall);
    let way = if is_utf8(&piece.way) { piece.way } else { utf8_replaced(&piece.way) };
    entry.tag = Some(Tag { words: way, paint: tag_paint(piece.place) });
    if line.delegates_total > 0 {
        entry.delegates = words.say(
            Word::DirectTasks,
            &[Hole::Number(u64::from(line.delegates_done)), Hole::Number(u64::from(line.delegates_total))],
        );
    }
    entry
}

const fn tag_paint(place: u32) -> Style {
    match place {
        1 => look::WAY_1,
        2 => look::WAY_2,
        3 => look::WAY_3,
        4 => look::WAY_4,
        5 => look::WAY_5,
        6 => look::WAY_6,
        _ => look::HINT,
    }
}

fn read(
    line: &c::TaskLine,
    row: Row,
    title: Box<[u8]>,
    closed: bool,
    me: &c::Me,
    words: &Words,
    wall: Wall,
) -> Activity {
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
    Activity { row, title, tag: None, state, paint, delegates: Box::default(), at, tick, closable: false }
}

#[derive(Clone, Copy)]
pub(super) struct Widths {
    tags: usize,
    states: usize,
    delegates: usize,
    times: usize,
}

pub(super) fn widths(entries: &List<Entry>) -> Widths {
    let mut widths = Widths { tags: 0, states: 0, delegates: 0, times: 0 };
    for entry in entries {
        if let Entry::Activity(row) = entry {
            if let Some(tag) = &row.tag {
                widths.tags = widths.tags.max(columns(&tag.words));
            }
            widths.states = widths.states.max(columns(&row.state));
            widths.delegates = widths.delegates.max(columns(&row.delegates));
            widths.times = widths.times.max(columns(&row.at));
        }
    }
    widths
}

const fn gap(width: usize) -> usize {
    if width == 0 { 0 } else { 2 }
}

pub(super) fn draw(b: &mut Builder, row: &Activity, widths: Widths, part: &Launchpad, words: &Words) {
    let picked = part.picks(row.row);
    let room = part.room();
    item(b, picked);
    if row.paint == look::CHAT_CLOSED {
        let space = room.saturating_sub(columns(&row.at)).saturating_sub(2);
        let (title, _) = cut(&row.title, space, words);
        span(b, &padded(&title, space.saturating_add(2)), Some(row.paint));
        span(b, &row.at, Some(row.paint));
    } else {
        let Widths { tags, states, delegates, times } = widths;
        // Leave the time, a title cell and both gaps, even for an unusually wide tag.
        let tags = tags.min(room.saturating_sub(times).saturating_sub(5));
        if tags != 0
            && let Some(tag) = &row.tag
        {
            let (name, _) = cut(&tag.words, tags, words);
            span(b, &padded(&name, tags.saturating_add(2)), Some(tag.paint));
        }
        let room = room.saturating_sub(tags).saturating_sub(gap(tags));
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
