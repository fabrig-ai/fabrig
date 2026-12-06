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
use temper_client_view_words::words::{TimeForm, Word as Shared};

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
            let mut entry = chat(root, row, task, false, me, words, part.wall);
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
            let entry = chat(root, row, row.chip.task, true, me, words, part.wall);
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

fn chat(root: &Domain, line: &c::TaskLine, task: u64, closed: bool, me: &c::Me, words: &Words, wall: Wall) -> Activity {
    let state =
        if closed { (Box::default(), look::CHAT_CLOSED, None) } else { chat_state(root, line, me, words, wall) };
    read(line, Row::Chat { task }, shared::row_title(line.chip.title.bytes()), state, words, wall)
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
    let state = if piece.is_change {
        change_state(piece.state, words)
    } else {
        state_style(shared::work_state_with_class(line, me, words.view()), wall)
    };
    let mut entry = read(line, Row::Goal { task: piece.task }, piece.title, state, words, wall);
    entry.tag = Some(tag(piece.way, piece.place));
    if let Some(progress) = piece.progress {
        entry.delegates = words
            .say(Word::DirectTasks, &[Hole::Number(u64::from(progress.done)), Hole::Number(u64::from(progress.total))]);
    }
    entry
}

fn change_state(state: work::WorkState, words: &Words) -> (Box<[u8]>, Style, Option<Wall>) {
    use work::WorkState::{Failed, Landing, Moving, NeedsYou, Paused, Repairing, Stuck, Waiting};
    let (word, paint) = match state {
        NeedsYou => (Shared::HomeWorkNeedsYou, look::CHAT_WAITING),
        Stuck => (Shared::HomeWorkStuck, look::DOWN),
        Failed => (Shared::HomeWorkFailed, look::DOWN),
        Repairing => (Shared::HomeWorkRepairing, look::CHAT_WORKING),
        Landing => (Shared::HomeWorkLanding, look::LIVE),
        Moving => (Shared::Running, look::CHAT_WORKING),
        Waiting => (Shared::HomeWorkWaiting, look::CHAT_IDLE),
        Paused => (Shared::HomeWorkPaused, look::CHAT_IDLE),
    };
    (words.view().say(word, &[]), paint, None)
}

fn tag(way: Box<[u8]>, place: u32) -> Tag {
    let words = if is_utf8(&way) { way } else { utf8_replaced(&way) };
    Tag { words, paint: super::tag_paint(place) }
}

#[derive(Debug)]
pub(crate) struct Ended {
    row: Row,
    title: Box<[u8]>,
    tag: Option<Tag>,
    age: Box<[u8]>,
    outcome: Mark,
    tick: Option<Wall>,
}

impl Ended {
    pub(super) const fn row(&self) -> Row {
        self.row
    }

    pub(super) const fn tick(&self) -> Option<Wall> {
        self.tick
    }
}

#[derive(Debug)]
struct Mark {
    glyph: &'static [u8],
    paint: Style,
    word: Box<[u8]>,
}

pub(super) fn ended(piece: work::EndedPiece, words: &Words, wall: Wall) -> Ended {
    let row = if piece.linkable { Row::Goal { task: piece.task } } else { Row::EndedSummary { task: piece.task } };
    let tag = match piece.way {
        Some(way) => Some(tag(way, piece.place)),
        None => None,
    };
    let (age, tick) = words.view().time(TimeForm::ShortSpan, piece.ended_at, wall);
    let (glyph, paint, word) = match piece.outcome {
        work::Outcome::Landed => ("✓", look::LIVE, Shared::GoalLandedAlone),
        work::Outcome::Done => ("✓", look::LIVE, Shared::MsDone),
        work::Outcome::Failed => ("✕", look::DOWN, Shared::GoalFailed),
        work::Outcome::Closed => ("–", look::HINT, Shared::GoalClosed),
    };
    let outcome = Mark { glyph: glyph.as_bytes(), paint, word: words.view().say(word, &[]) };
    Ended { row, title: piece.title, tag, age, outcome, tick }
}

fn read(
    line: &c::TaskLine,
    row: Row,
    title: Box<[u8]>,
    state: (Box<[u8]>, Style, Option<Wall>),
    words: &Words,
    wall: Wall,
) -> Activity {
    let (at, mut tick) = words.view().time(TimeForm::Dated, line.last_activity, wall);
    let (state, paint, state_tick) = state;
    add_tick(&mut tick, state_tick);
    Activity { row, title, tag: None, state, paint, delegates: Box::default(), at, tick, closable: false }
}

fn chat_state(
    root: &Domain,
    line: &c::TaskLine,
    me: &c::Me,
    words: &Words,
    wall: Wall,
) -> (Box<[u8]>, Style, Option<Wall>) {
    state_style(shared::chat_state_with_class(root, line, me, words.view()), wall)
}

fn state_style((words, class): (Box<[u8]>, ChatState), wall: Wall) -> (Box<[u8]>, Style, Option<Wall>) {
    match class {
        ChatState::Waiting => (words, look::CHAT_WAITING, None),
        ChatState::Working => {
            (concat(&[working::frame(wall), b" ", &words]), look::CHAT_WORKING, working::twinkle(wall))
        }
        ChatState::Idle => (words, look::CHAT_IDLE, None),
    }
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

#[derive(Clone, Copy)]
pub(super) struct EndedWidths {
    tags: usize,
    ages: usize,
    outcomes: usize,
}

pub(super) fn ended_widths(entries: &[Entry]) -> EndedWidths {
    let mut widths = EndedWidths { tags: 0, ages: 0, outcomes: 0 };
    for entry in entries {
        if let Entry::Ended(row) = entry {
            if let Some(tag) = &row.tag {
                widths.tags = widths.tags.max(columns(&tag.words));
            }
            widths.ages = widths.ages.max(columns(&row.age));
            widths.outcomes = widths.outcomes.max(2_usize.saturating_add(columns(&row.outcome.word)));
        }
    }
    widths
}

pub(super) fn draw_ended(b: &mut Builder, row: &Ended, widths: EndedWidths, part: &Launchpad, words: &Words) {
    let picked = part.picks(row.row);
    let tail = widths.ages.saturating_add(widths.outcomes).saturating_add(4);
    let room = part.room().saturating_sub(tail);
    let tags = widths.tags.min(room.saturating_sub(3));
    let titles = room.saturating_sub(tags).saturating_sub(gap(tags));
    item(b, picked);
    if tags != 0 {
        if let Some(tag) = &row.tag {
            let (name, _) = cut(&tag.words, tags, words);
            span(b, &padded(&name, tags.saturating_add(2)), Some(tag.paint));
        } else {
            span(b, &padded(b"", tags.saturating_add(2)), None);
        }
    }
    let (title, _) = cut(&row.title, titles, words);
    span(b, &padded(&title, titles.saturating_add(2)), None);
    span(b, &padded(b"", widths.ages.saturating_sub(columns(&row.age))), None);
    span(b, &row.age, ink(picked, look::HINT));
    span(b, b"  ", None);
    span(b, row.outcome.glyph, Some(row.outcome.paint));
    span(b, b" ", None);
    span(b, &row.outcome.word, Some(look::HINT));
    b.close();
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
