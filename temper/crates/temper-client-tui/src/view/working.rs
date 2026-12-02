//! The working row (temper/docs/design/client/tui/pages/chat.md, 1, The working row).
use super::{foot::width, text};
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Thread, Words as Sent, window::Edge},
};
use skein_lib::{Duration, Wall, bytes::concat};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{Domain, pages::chat::Chat};
use temper_client_view_parts::shared;
use temper_client_view_words::words::Word as Shared;

const SECOND: u64 = Duration::from_secs(1).as_nanos();

#[derive(Debug)]
pub(super) struct FirstSeen {
    task: u64,
    opened: Option<Wall>,
    at: Wall,
}

#[derive(Debug)]
pub(crate) enum Row {
    Empty,
    Active { since: Wall, wall: Wall },
    Waiting(Box<[u8]>),
    Worked { seconds: u64 },
}

impl Row {
    pub(super) fn tick(&self) -> Option<Wall> {
        match *self {
            Self::Active { since, wall } => {
                let next = seconds(since, wall).checked_add(1)?.checked_mul(SECOND)?;
                Some(Wall::from_nanos(since.as_nanos().checked_add(next)?))
            }
            Self::Empty | Self::Waiting(_) | Self::Worked { .. } => None,
        }
    }
}

/// The latest dated words and the newest run end that follows them, in thread order.
fn activity(chat: &Chat, from: Option<u64>) -> (Option<(u64, Wall)>, Option<Wall>) {
    let mut end = None;
    // The committed window holds its rows newest first.
    for row in &chat.thread.lines.rows {
        if let Some(from) = from
            && row.source.position <= from
        {
            break;
        }
        match &row.source.line {
            c::Activity::Words { by: c::Requester::Person(_) | c::Requester::Deployment { .. }, message, .. } => {
                return (Some((*message, row.source.at)), end);
            }
            c::Activity::RunEnded { .. } if end.is_none() => end = Some(row.source.at),
            c::Activity::Words { by: c::Requester::Task(_), .. }
            | c::Activity::RunEnded { .. }
            | c::Activity::TalkOpened { .. }
            | c::Activity::TalkEnded { .. }
            | c::Activity::Heard(_)
            | c::Activity::Notified { .. }
            | c::Activity::RunBegan { .. }
            | c::Activity::Turn { .. }
            | c::Activity::Decided { .. }
            | c::Activity::Milestone { .. }
            | c::Activity::NowWritten { .. }
            | c::Activity::Stood { .. }
            | c::Activity::SessionEnded { .. }
            | c::Activity::Kept { .. } => {}
        }
    }
    (None, end)
}

/// Locally submitted words have no time until their activity arrives.
fn unrecorded(thread: &Thread, latest: Option<u64>) -> bool {
    for row in &thread.words.rows {
        if row.request.is_some() {
            match row.state {
                Sent::BeingSent => return true,
                Sent::Sent { message } | Sent::Read { message } if Some(message) > latest => return true,
                Sent::Sent { .. } | Sent::Read { .. } => {}
            }
        }
    }
    false
}

fn request_time(root: &Domain, chat: &Chat) -> Option<Wall> {
    if chat.talk().is_some() || !chat.thread.caught_up() || chat.thread.lines.edges.after != Edge::End {
        return None;
    }
    let task = chat.task(root.client())?;
    Some(task.made)
}

pub(super) fn read(seen: &mut Option<FirstSeen>, root: &Domain, words: &Words, wall: Wall) -> Row {
    let Some(chat) = root.pages().chat() else {
        *seen = None;
        return Row::Empty;
    };
    let (opened, from) = if let Some(talk) = chat.talk() {
        let Some(open) = talk.open() else {
            *seen = None;
            return Row::Empty;
        };
        (Some(open.opened), talk.from())
    } else {
        (None, None)
    };
    let (said, end) = activity(chat, from);
    let latest = if let Some((message, _)) = said { Some(message) } else { None };
    let start = if unrecorded(&chat.thread, latest) {
        None
    } else if let Some((_, at)) = said {
        Some(at)
    } else {
        request_time(root, chat)
    };
    if shared::active(root, words.view()) {
        let first = match seen {
            Some(seen) if seen.task == chat.task && seen.opened == opened => seen.at,
            Some(_) | None => {
                *seen = Some(FirstSeen { task: chat.task, opened, at: wall });
                wall
            }
        };
        Row::Active { since: if end.is_none() { start.unwrap_or(first) } else { first }, wall }
    } else {
        *seen = None;
        if let Some(wait) = shared::running(root, words.view()) {
            Row::Waiting(wait)
        } else if let (Some(start), Some(end)) = (start, end) {
            Row::Worked { seconds: seconds(start, end) }
        } else {
            Row::Empty
        }
    }
}

pub(super) fn seconds(since: Wall, wall: Wall) -> u64 {
    wall.as_nanos().saturating_sub(since.as_nanos()).div_euclid(SECOND)
}

pub(super) fn time(seconds: u64, words: &Words) -> Box<[u8]> {
    let (word, count) =
        if seconds < 60 { (Shared::WorkSeconds, seconds) } else { (Shared::WorkMinutes, seconds.div_euclid(60)) };
    words.view().say(word, &[Hole::Number(count)])
}

#[expect(clippy::disallowed_methods, reason = "the row clips validated UTF-8 at a display cell boundary")]
fn fits(bytes: &[u8], room: u32) -> &[u8] {
    let mut used = 0_u32;
    for (at, character) in core::str::from_utf8(bytes).expect("view words are UTF-8").char_indices() {
        used = used.saturating_add(u32::from(skein_ui_screen::width(character)));
        if used > room {
            return bytes.get(..at).expect("scalar boundary");
        }
    }
    bytes
}

fn marked(b: &mut Builder, label: &[u8], hint: &[u8], columns: u32) {
    // The tui-running look supplies a one-column star and a one-column gap.
    if columns < 2 {
        text(b, Role::Paragraph, fits(label, columns), Some(look::RUNNING));
        return;
    }
    b.open(Role::List);
    b.open(Role::Item);
    b.style(look::RUNNING);
    text(b, Role::Text, fits(label, columns.saturating_sub(2)), None);
    if !hint.is_empty() {
        text(b, Role::Text, hint, Some(look::HINT));
    }
    b.close();
    b.close();
}

pub(super) fn draw(b: &mut Builder, row: &Row, columns: u16, can_pause: bool, words: &Words) {
    let columns = if columns == 0 { 80 } else { u32::from(columns) };
    b.open(Role::Region);
    b.region(look::WORKING);
    text(b, Role::Paragraph, b"", None);
    match row {
        Row::Empty => text(b, Role::Paragraph, b"", None),
        Row::Waiting(wait) => marked(b, wait, b"", columns),
        Row::Worked { seconds } => {
            let line = words.say(Word::WorkedFor, &[Hole::Name(time(*seconds, words))]);
            text(b, Role::Paragraph, fits(&line, columns), Some(look::HINT));
        }
        Row::Active { since, wall } => {
            let room = columns.saturating_sub(2);
            let working = words.view().say(Shared::RunningWork, &[]);
            let separator = words.say(Word::Separator, &[]);
            let timed = concat(&[&working, &separator, &time(seconds(*since, *wall), words)]);
            let timed_width = width(&timed);
            if timed_width > room {
                marked(b, &working, b"", columns);
            } else {
                let hint =
                    if can_pause { concat(&[&separator, &words.say(Word::EscStops, &[])]) } else { Box::default() };
                marked(b, &timed, if timed_width.saturating_add(width(&hint)) <= room { &hint } else { b"" }, columns);
            }
        }
    }
    b.close();
}
