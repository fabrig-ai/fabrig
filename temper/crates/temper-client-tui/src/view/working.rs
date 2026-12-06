//! The working row (temper/docs/design/client/tui/pages/working-row.md, 1).
use super::{foot::width, one_line, text, thinking};
use crate::{
    limits::TWINKLE,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{
    Handle, contract as c,
    thread::{
        Thread, Words as Sent,
        window::{Edge, End as EdgeEnd},
    },
};
use skein_lib::{
    Duration, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Key, Role, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::chat::{CatchUp, Chat, document::Mode},
};
use temper_client_view_parts::shared;
use temper_client_view_words::words::Word as Shared;

const SECOND: u64 = Duration::from_secs(1).as_nanos();
const STAR: &[u8] = "✦".as_bytes();
const FRAMES: [&[u8]; 8] = [
    STAR,
    "✶".as_bytes(),
    "✷".as_bytes(),
    "✸".as_bytes(),
    "✹".as_bytes(),
    "✸".as_bytes(),
    "✷".as_bytes(),
    "✶".as_bytes(),
];

pub(super) fn frame(wall: Wall) -> &'static [u8] {
    let period = wall.as_nanos().div_euclid(TWINKLE.as_nanos()).rem_euclid(8);
    FRAMES.get(usize::try_from(period).expect("frame within a cycle")).expect("one glyph per frame")
}

pub(super) fn twinkle(wall: Wall) -> Option<Wall> {
    let remaining = TWINKLE.as_nanos().saturating_sub(wall.as_nanos().rem_euclid(TWINKLE.as_nanos()));
    Some(Wall::from_nanos(wall.as_nanos().checked_add(remaining)?))
}

#[derive(Debug)]
pub(super) struct FirstSeen {
    task: u64,
    opened: Option<Wall>,
    at: Wall,
}

#[derive(Debug)]
pub(crate) enum Row {
    Empty,
    Active { since: Wall, wall: Wall, label: Option<Box<[u8]>> },
    Waiting(Box<[u8]>),
    CatchUp(Word),
    CatchUpSpace,
}

impl Row {
    pub(super) const fn active(&self) -> bool {
        match self {
            Self::Active { .. } => true,
            Self::Empty | Self::Waiting(_) | Self::CatchUp(_) | Self::CatchUpSpace => false,
        }
    }

    pub(super) fn tick(&self) -> Option<Wall> {
        match *self {
            Self::Active { since, wall, .. } => [twinkle(wall), next_second(since, wall)].into_iter().flatten().min(),
            Self::Empty | Self::Waiting(_) | Self::CatchUp(_) | Self::CatchUpSpace => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct KeptEnd {
    document: Handle,
    entry: Key,
    mode: Mode,
    rows: u16,
}

/// The empty place belongs to a conversation presented at the body's bottom.
#[derive(Debug)]
pub(super) struct KeptRow {
    shown: Option<KeptEnd>,
    built: Option<KeptEnd>,
    row_in_body: bool,
}

impl KeptRow {
    pub const fn new() -> Self {
        Self { shown: None, built: None, row_in_body: false }
    }

    pub const fn clear_build(&mut self) {
        self.built = None;
        self.row_in_body = false;
    }

    pub const fn row_in_body(&self) -> bool {
        self.row_in_body
    }

    pub const fn presented(&mut self, full: bool) {
        self.shown = if full { self.built } else { None };
    }

    pub fn release(&mut self) -> bool {
        self.shown.take().is_some()
    }

    pub fn read(&mut self, row: Row, part: &super::chat::Chat, root: &Domain, rows: u16) -> Row {
        let mode = if let Some(pane) = &part.pane { pane.mode } else { Mode::Chat };
        if mode == Mode::Draft {
            return row;
        }
        self.row_in_body = match row {
            Row::CatchUp(_) => true,
            Row::Empty | Row::Active { .. } | Row::Waiting(_) | Row::CatchUpSpace => false,
        };
        if !self.row_in_body && self.shown.is_none() {
            return row;
        }
        let Some(chat) = root.pages().chat() else { return row };
        let Some(last) = part.entries.last() else { return row };
        // Prepending older turns or the request does not change this end.
        let end = KeptEnd { document: chat.document, entry: last.key, mode, rows };
        match row {
            Row::CatchUp(_) => {
                self.built = Some(end);
                row
            }
            Row::Empty if self.shown == Some(end) => {
                self.built = Some(end);
                self.row_in_body = true;
                Row::CatchUpSpace
            }
            Row::Empty | Row::Active { .. } | Row::Waiting(_) | Row::CatchUpSpace => row,
        }
    }
}

/// The latest dated words and whether a run end follows them, in thread order.
fn activity(chat: &Chat, from: Option<u64>) -> (Option<(u64, Wall)>, bool) {
    let mut ended = false;
    // The committed window holds its rows newest first.
    for row in &chat.thread.lines.rows {
        if let Some(from) = from
            && row.source.position <= from
        {
            break;
        }
        match &row.source.line {
            c::Activity::Words { by: c::Requester::Person(_) | c::Requester::Deployment { .. }, message, .. } => {
                return (Some((*message, row.source.at)), ended);
            }
            c::Activity::RunEnded { .. } => ended = true,
            c::Activity::Words { by: c::Requester::Task(_), .. }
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
    (None, ended)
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

// Only these waits turn into the shared running line's delegate wait.
fn delegate_wait(chat: &Chat, root: &Domain) -> bool {
    let client = root.client();
    let Some(task) = chat.task(client) else { return false };
    (task.waits_on == c::WaitsOn::Delegates || task.waits_on == c::WaitsOn::News) && chat.waiting_delegates(client) > 0
}

/// Read only after this run began, and never across the opening of a talk.
fn heading(chat: &Chat, from: Option<u64>) -> Option<&str> {
    if !chat.thread.lines.edges.reaches(EdgeEnd::Before) {
        return None;
    }
    let mut attempt = chat.thread.attempt;
    for row in &chat.thread.lines.rows {
        if let Some(from) = from
            && row.source.position <= from
        {
            break;
        }
        if let c::Activity::RunBegan { .. } | c::Activity::RunEnded { .. } = row.source.line {
            break;
        }
        if let Some(name) = row.committed_turn() {
            if let Some(attempt) = attempt
                && name.attempt != attempt
            {
                break;
            }
            attempt = Some(name.attempt);
        }
        if let Some((_, turn)) = row.decoded_turn()
            && let Some(summary) = thinking::summary(turn)
            && let Some(label) = thinking::label(summary)
        {
            return Some(label);
        }
    }
    None
}

fn command_label(count: usize, oldest: &c::Background, words: &Words) -> Box<[u8]> {
    if count > 1 {
        return words.say(Word::WaitingOnCommands, &[Hole::Number(u64::try_from(count).expect("bounded commands"))]);
    }
    match oldest.description.as_deref() {
        Some(description) => words.say(Word::WaitingOnCommand, &[Hole::Name(one_line(description))]),
        None => words.say(Word::WaitingOnUnnamedCommand, &[]),
    }
}

pub(super) fn read(seen: &mut Option<FirstSeen>, root: &Domain, show_thinking: bool, words: &Words, wall: Wall) -> Row {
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
    if shared::active(root, words.view()) {
        let first = match seen {
            Some(seen) if seen.task == chat.task && seen.opened == opened => seen.at,
            Some(_) | None => {
                *seen = Some(FirstSeen { task: chat.task, opened, at: wall });
                wall
            }
        };
        let commands = chat.background_commands();
        if let Some(oldest) = commands.first() {
            return Row::Active {
                since: oldest.began,
                wall,
                label: Some(command_label(commands.len(), oldest, words)),
            };
        }
        let (said, ended) = activity(chat, from);
        let latest = if let Some((message, _)) = said { Some(message) } else { None };
        let start = if unrecorded(&chat.thread, latest) {
            None
        } else if let Some((_, at)) = said {
            Some(at)
        } else {
            request_time(root, chat)
        };
        Row::Active {
            since: if ended { first } else { start.unwrap_or(first) },
            wall,
            label: if show_thinking && let Some(label) = heading(chat, from) {
                Some(copy_of(label.as_bytes()))
            } else {
                None
            },
        }
    } else {
        *seen = None;
        if !delegate_wait(chat, root)
            && let Some(wait) = shared::running(root, words.view(), wall)
        {
            Row::Waiting(wait)
        } else {
            match chat.catch_up() {
                Some(CatchUp::Checking) => Row::CatchUp(Word::CheckingNewerTurns),
                Some(CatchUp::Loading) => Row::CatchUp(Word::LoadingNewerTurns),
                Some(CatchUp::Failed) => Row::CatchUp(Word::NewerTurnsFailed),
                None => Row::Empty,
            }
        }
    }
}

pub(super) fn seconds(since: Wall, wall: Wall) -> u64 {
    wall.as_nanos().saturating_sub(since.as_nanos()).div_euclid(SECOND)
}

pub(super) fn next_second(since: Wall, wall: Wall) -> Option<Wall> {
    let next = seconds(since, wall).checked_add(1)?.checked_mul(SECOND)?;
    Some(Wall::from_nanos(since.as_nanos().checked_add(next)?))
}

pub(super) fn time(seconds: u64, words: &Words) -> Box<[u8]> {
    let (word, count) =
        if seconds < 60 { (Shared::WorkSeconds, seconds) } else { (Shared::WorkMinutes, seconds.div_euclid(60)) };
    words.view().say(word, &[Hole::Number(count)])
}

#[expect(clippy::disallowed_methods, reason = "the row clips validated UTF-8 at a display cell boundary")]
pub(super) fn fits(bytes: &[u8], room: u32) -> &[u8] {
    let mut used = 0_u32;
    for (at, character) in core::str::from_utf8(bytes).expect("view words are UTF-8").char_indices() {
        used = used.saturating_add(u32::from(skein_ui_screen::width(character)));
        if used > room {
            return bytes.get(..at).expect("scalar boundary");
        }
    }
    bytes
}

fn marked(b: &mut Builder, mark: &[u8], label: &[u8], hint: &[u8], columns: u32) {
    b.open(Role::Paragraph);
    text(b, Role::Text, mark, Some(look::SIGNAL));
    let label = fits(label, columns.saturating_sub(2));
    if !label.is_empty() {
        text(b, Role::Text, b" ", None);
        text(b, Role::Text, label, Some(look::RUNNING));
    }
    if !hint.is_empty() {
        text(b, Role::Text, hint, Some(look::HINT));
    }
    b.close();
}

#[derive(Clone, Copy)]
pub(super) enum Escape {
    FoldPane,
    Stop,
}

#[expect(clippy::disallowed_methods, reason = "the animated row clips validated UTF-8 at a word boundary")]
fn cut_label(label: &[u8], room: u32) -> Box<[u8]> {
    let label = core::str::from_utf8(label).expect("the working label is UTF-8");
    let ellipsis = thinking::ELLIPSIS.as_bytes();
    let prefix = thinking::word_prefix(label, room.saturating_sub(width(ellipsis)));
    concat(&[prefix.as_bytes(), ellipsis])
}

pub(super) fn draw(b: &mut Builder, row: &Row, columns: u32, escape: Option<Escape>, fixed: bool, words: &Words) {
    if fixed {
        b.open(Role::Region);
        b.region(look::WORKING);
    }
    text(b, Role::Paragraph, b"", None);
    match row {
        Row::Empty => {}
        Row::CatchUpSpace => text(b, Role::Paragraph, b"", None),
        Row::Waiting(wait) => marked(b, STAR, wait, b"", columns),
        Row::CatchUp(word) => {
            let label = words.say(*word, &[]);
            text(b, Role::Paragraph, fits(&label, columns), Some(look::HINT));
        }
        Row::Active { since, wall, label } => {
            let mark = frame(*wall);
            let room = columns.saturating_sub(2);
            let working;
            let words_label = if let Some(label) = label {
                label.as_ref()
            } else {
                working = words.view().say(Shared::RunningWork, &[]);
                &working
            };
            let separator = words.say(Word::Separator, &[]);
            let timed = concat(&[words_label, &separator, &time(seconds(*since, *wall), words)]);
            let timed_width = width(&timed);
            if timed_width > room {
                if label.is_some() && width(words_label) > room && room >= width(thinking::ELLIPSIS.as_bytes()) {
                    marked(b, mark, &cut_label(words_label, room), b"", columns);
                } else {
                    marked(b, mark, words_label, b"", columns);
                }
            } else {
                let hint = match escape {
                    Some(Escape::FoldPane) => concat(&[&separator, &words.say(Word::EscFoldsPane, &[])]),
                    Some(Escape::Stop) => concat(&[&separator, &words.say(Word::EscStops, &[])]),
                    None => Box::default(),
                };
                marked(
                    b,
                    mark,
                    &timed,
                    if timed_width.saturating_add(width(&hint)) <= room { &hint } else { b"" },
                    columns,
                );
            }
        }
    }
    if fixed {
        b.close();
    }
}
