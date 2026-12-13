//! The list in the waiting band's place (temper/docs/design/client/tui/pages/waiting.md, 2).
use super::state_ink;
use crate::{
    WaitingPick, look,
    view::{launchpad, one_line, text},
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::Handle;
use skein_lib::{List, Wall, bytes::find, usize_of};
use skein_ui::{Builder, Role, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{
        chat::NamedWait,
        delegation::{self, Tag},
        project_ways,
    },
};
use temper_client_view_parts::shared::{self, TagForm};
use temper_client_view_words::words::{TimeForm, Word as Shared};

pub(in crate::view) fn first(root: &Domain) -> Option<WaitingPick> {
    let chat = root.pages().chat()?;
    let task = if let Some(first) = chat.waited(root.client(), party(root)).named.get(0) {
        first.task()
    } else {
        chat.ended_delegates(root.client())?.first()?.chip.task
    };
    Some(WaitingPick { conversation: chat.document, task, index: 0 })
}

fn party(root: &Domain) -> Option<u64> {
    Some(root.pages().me(root.client())?.party.number)
}

#[derive(Debug)]
struct Row {
    task: u64,
    tag: Box<[u8]>,
    tag_ink: Style,
    title: Box<[u8]>,
    state: Box<[u8]>,
    state_ink: Style,
    result: Box<[u8]>,
    time: Box<[u8]>,
    tick: Option<Wall>,
}

#[derive(Debug)]
pub(in crate::view) struct Keys {
    pub conversation: Handle,
    pub rows: List<u64>,
    pub selected: u32,
    pub first: u32,
}

impl Keys {
    pub fn pick(&self, index: u32) -> Option<WaitingPick> {
        Some(WaitingPick { conversation: self.conversation, task: *self.rows.get(index)?, index })
    }
}

#[derive(Debug)]
pub(crate) struct Panel {
    delegates: List<Row>,
    live: u32,
    selected: u32,
    conversation: Handle,
    window: Window,
    columns: usize,
    widths: Widths,
}

pub(in crate::view) fn read(
    root: &Domain,
    pick: WaitingPick,
    previous: Option<&Keys>,
    columns: u16,
    body_rows: u16,
    wall: Wall,
    words: &Words,
) -> Option<Panel> {
    let chat = root.pages().chat()?;
    if chat.document != pick.conversation {
        return None;
    }
    let live = chat.waited(root.client(), party(root)).named;
    let ended = chat.ended_delegates(root.client()).unwrap_or_default();
    let ways = match root.pages().project_ways() {
        Some(ways) => ways.offered(),
        None => &[],
    };
    let mut delegates =
        List::with_capacity(live.len().saturating_add(u32::try_from(ended.len()).expect("ended rows fit")));
    for item in &live {
        delegates.push(live_row(item, ways, wall, words)).expect("one slot per named wait");
    }
    for line in ended {
        // The two watches may deliver separately; a task has only one seat.
        if line_number(&delegates, line.chip.task).is_some() {
            continue;
        }
        let tag = delegation::line_tag(line);
        let (state, result) = delegation::line_ending(line);
        let (time, tick) = match line.ended_at {
            Some(ended) => words.view().time(TimeForm::Clock, ended, wall),
            None => (Box::default(), None),
        };
        delegates
            .push(Row {
                task: line.chip.task,
                tag: shared::tag_words(tag, None, TagForm::Bare, words.view()),
                tag_ink: tag_ink(tag, ways),
                title: one_line(line.chip.title.bytes()),
                state: shared::delegation_state(state, words.view()),
                state_ink: look::HINT,
                result: one_line(first_line(result.unwrap_or_default())),
                time,
                tick,
            })
            .expect("one slot per delegate");
    }
    let (held, index) = match previous {
        Some(keys) if keys.conversation == pick.conversation => (keys.first, keys.selected),
        Some(_) | None => (0, pick.index),
    };
    let selected = line_number(&delegates, pick.task).unwrap_or(index.min(delegates.len().saturating_sub(1)));
    let window = Window::seat(held, selected, u32::from(body_rows.saturating_sub(4)), live.len(), delegates.len());
    let columns = if columns == 0 { 80 } else { usize::from(columns) };
    let widths = widths(&delegates, columns, words);
    Some(Panel { delegates, live: live.len(), selected, conversation: pick.conversation, window, columns, widths })
}

fn live_row(item: &NamedWait<'_>, ways: &[temper_client_protocol_wire::v1::WayRow], wall: Wall, words: &Words) -> Row {
    match item {
        NamedWait::Delegate(delegate) => {
            let (time, tick) = shared::since(delegate.task.made, wall, words.view());
            Row {
                task: item.task(),
                tag: shared::tag_words(delegate.tag, None, TagForm::Bare, words.view()),
                tag_ink: tag_ink(delegate.tag, ways),
                title: one_line(delegation::facts(delegate.task).title),
                state: shared::waited_state(delegate, words.view()),
                state_ink: state_ink(delegate.you),
                result: Box::default(),
                time,
                tick,
            }
        }
        NamedWait::Landing(landing) => {
            let (time, tick) = shared::since(landing.since, wall, words.view());
            Row {
                task: item.task(),
                tag: words.view().say(Shared::WaitOffer, &[]),
                tag_ink: launchpad::tag_paint(0),
                title: words.view().say(Shared::WaitOfferTitle, &[Hole::Number(landing.offer)]),
                state: words.view().say(Shared::WaitLanding, &[]),
                state_ink: look::HINT,
                result: Box::default(),
                time,
                tick,
            }
        }
    }
}

fn tag_ink(tag: Tag<'_>, ways: &[temper_client_protocol_wire::v1::WayRow]) -> Style {
    let place = match tag {
        Tag::Way(name) => project_ways::place(ways, name),
        Tag::Question { .. } | Tag::Contract(_) | Tag::Task => 0,
    };
    launchpad::tag_paint(place)
}

fn line_number(rows: &List<Row>, task: u64) -> Option<u32> {
    for (index, row) in rows.iter().enumerate() {
        if row.task == task {
            return u32::try_from(index).ok();
        }
    }
    None
}

fn first_line(bytes: &[u8]) -> &[u8] {
    bytes.get(..find(bytes, b"\n").unwrap_or(bytes.len())).unwrap_or_default().trim_ascii()
}

impl Panel {
    pub(in crate::view) fn keys(&self) -> Keys {
        let mut rows = List::with_capacity(self.delegates.len());
        for row in &self.delegates {
            rows.push(row.task).expect("one number per delegate");
        }
        Keys { conversation: self.conversation, rows, selected: self.selected, first: self.window.first }
    }

    pub fn tick(&self) -> Option<Wall> {
        let mut tick = None;
        for index in self.window.first..self.window.after {
            let row = self.delegates.get(index).expect("window covers held rows");
            launchpad::add_tick(&mut tick, row.tick);
        }
        tick
    }

    pub fn height(&self) -> u16 {
        u16::try_from(self.window.height()).expect("waiting window fits the frame's rows")
    }

    pub fn draw(&self, b: &mut Builder, words: &Words) {
        let window = &self.window;
        if window.height() == 0 {
            return;
        }
        b.open(Role::Region);
        b.region(look::WAITS_ON);
        if window.head {
            let head = words.say(Word::WaitingHead, &[]);
            let hint = words.say(Word::WaitingOpenKeys, &[]);
            b.open(Role::Paragraph);
            text(b, Role::Text, &launchpad::cut(&head, self.columns, words).0, Some(look::LIST_HEAD));
            if cells(&head).saturating_add(cells(&hint)).saturating_add(2) <= self.columns {
                pad(b, self.columns.saturating_sub(cells(&head)).saturating_sub(cells(&hint)));
                text(b, Role::Text, &hint, Some(look::HINT));
            }
            b.close();
        }
        if window.empty {
            self.hint(b, Word::WaitingNothing, &[], words);
        }
        if window.above {
            self.hint(b, Word::MoreAbove, &[Hole::Number(u64::from(window.first))], words);
        }
        self.draw_rows(b, window.first, window.after.min(self.live), words);
        if window.ended {
            let ended = words.say(Word::WaitingEnded, &[]);
            text(b, Role::Paragraph, &launchpad::cut(&ended, self.columns, words).0, Some(look::LIST_HEAD));
        }
        self.draw_rows(b, window.first.max(self.live), window.after, words);
        if window.below {
            self.hint(
                b,
                Word::MoreBelow,
                &[Hole::Number(u64::from(self.delegates.len().saturating_sub(window.after)))],
                words,
            );
        }
        b.close();
    }

    fn hint(&self, b: &mut Builder, word: Word, holes: &[Hole], words: &Words) {
        let line = words.say(word, holes);
        text(b, Role::Paragraph, &launchpad::cut(&line, self.columns, words).0, Some(look::HINT));
    }

    fn draw_rows(&self, b: &mut Builder, first: u32, after: u32, words: &Words) {
        if first >= after {
            return;
        }
        b.open(Role::List);
        b.style(look::ROWS);
        for index in first..after {
            let row = self.delegates.get(index).expect("window covers held rows");
            launchpad::item(b, index == self.selected);
            self.widths.draw(b, row, words);
            b.close();
        }
        b.close();
    }
}

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "headings and overflow lines independently take a row")]
struct Window {
    first: u32,
    after: u32,
    head: bool,
    empty: bool,
    above: bool,
    ended: bool,
    below: bool,
}

impl Window {
    fn height(&self) -> u32 {
        let mut height = self.after.saturating_sub(self.first);
        for line in [self.head, self.empty, self.above, self.ended, self.below] {
            height = height.saturating_add(u32::from(line));
        }
        height
    }

    fn seat(held: u32, picked: u32, room: u32, live: u32, total: u32) -> Self {
        // Move the first row only as far as needed to keep the pick in the window.
        if room > 0 {
            for first in held.min(picked)..=picked {
                let last = total.min(first.saturating_add(room));
                for after in (picked.saturating_add(1)..=last).rev() {
                    let window = Self {
                        first,
                        after,
                        head: true,
                        empty: live == 0,
                        above: first > 0,
                        ended: after > live,
                        below: after < total,
                    };
                    if window.height() <= room {
                        return window;
                    }
                }
            }
        }
        // At tiny heights, the picked row is more useful than headings or hints.
        let any = room != 0 && total != 0;
        let spare = room.saturating_sub(u32::from(any));
        Self {
            first: picked,
            after: picked.saturating_add(u32::from(any)),
            head: spare >= 1,
            empty: spare >= 2 && live == 0,
            above: false,
            ended: any && picked >= live && spare >= if live == 0 { 3 } else { 2 },
            below: false,
        }
    }
}

#[derive(Debug)]
struct Widths {
    tag: usize,
    title: usize,
    state: usize,
    time: usize,
    gap: usize,
}

fn widths(rows: &List<Row>, columns: usize, words: &Words) -> Widths {
    let mut tag = 0;
    let mut state = 0;
    let mut result = 0;
    let mut time = 0;
    let separator = cells(&words.say(Word::Separator, &[]));
    for row in rows {
        tag = tag.max(cells(&row.tag));
        state = state.max(cells(&row.state));
        if !row.result.is_empty() {
            result = result.max(cells(&row.state).saturating_add(separator).saturating_add(cells(&row.result)));
        }
        time = time.max(cells(&row.time));
    }
    // Two cells for the pick, up to two between columns. Bound long results before titles.
    let rest = columns.saturating_sub(2);
    let gap = rest.checked_div(3).unwrap_or_default().min(2);
    let room = rest.saturating_sub(gap.saturating_mul(3));
    let time = time.min(room);
    let state = state.min(room.saturating_sub(time));
    let tag = tag.min(room.saturating_sub(time).saturating_sub(state));
    let middle = room.saturating_sub(tag).saturating_sub(time);
    let state = state.max(result.min(middle.checked_div(2).unwrap_or_default()));
    Widths { tag, title: middle.saturating_sub(state), state, time, gap }
}

impl Widths {
    fn draw(&self, b: &mut Builder, row: &Row, words: &Words) {
        column(b, &row.tag, self.tag, self.gap, Some(row.tag_ink), words);
        column(b, &row.title, self.title, self.gap, None, words);
        let state = launchpad::cut(&row.state, self.state, words).0;
        text(b, Role::Text, &state, Some(row.state_ink));
        let separator = words.say(Word::Separator, &[]);
        let mut used = cells(&state);
        if !row.result.is_empty() && used.saturating_add(cells(&separator)) < self.state {
            let result =
                launchpad::cut(&row.result, self.state.saturating_sub(used).saturating_sub(cells(&separator)), words).0;
            text(b, Role::Text, &separator, Some(look::FAINT));
            text(b, Role::Text, &result, Some(look::HINT));
            used = used.saturating_add(cells(&separator)).saturating_add(cells(&result));
        }
        pad(b, self.state.saturating_sub(used).saturating_add(self.gap));
        let time = launchpad::cut(&row.time, self.time, words).0;
        pad(b, self.time.saturating_sub(cells(&time)));
        text(b, Role::Text, &time, Some(look::HINT));
    }
}

fn column(b: &mut Builder, bytes: &[u8], room: usize, gap: usize, style: Option<Style>, words: &Words) {
    let cut = launchpad::cut(bytes, room, words).0;
    text(b, Role::Text, &cut, style);
    pad(b, room.saturating_sub(cells(&cut)).saturating_add(gap));
}

fn cells(bytes: &[u8]) -> usize {
    usize_of(super::width(bytes))
}

fn pad(b: &mut Builder, count: usize) {
    if count != 0 {
        text(b, Role::Text, &launchpad::padded(b"", count), None);
    }
}
