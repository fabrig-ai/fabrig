//! The tabs of Home's launchpad (temper/docs/design/client/tui/pages/launchpad.md, 1–2, and temper/docs/design/client/tui/pages/status.md, 1, and temper/docs/design/client/tui/pages/launchpad.md, 4–7).
mod activity;
mod config;
mod keys;
mod needs;
mod status;
mod team;
pub(super) mod window;

use super::{Binds, foot, text, working};
use crate::{
    Row, Tab, Tui, look,
    words::{Word, Words},
};
#[cfg(test)]
pub(crate) use activity::Tag;
use alloc::boxed::Box;
use jig_client::{Link, contract as c};
use skein_lib::{
    Decimal, List, Map, Wall, Writer,
    bytes::{concat, copy_of},
};
use skein_ui::{Binding, Builder, Role, Run, State, Style, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{home, launchpad, needs::Count, rail},
};
use temper_client_view_parts::shared;
use temper_client_view_words::words::Word as Shared;
use window::{Window, above};
pub(crate) use {activity::Activity, needs::NeedRow};

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "header, closed display and needs timing are independent facts")]
#[expect(clippy::partial_pub_fields, reason = "only seating the launchpad can change its row window")]
pub(crate) struct Launchpad {
    pub project: Option<Box<[u8]>>,
    pub address: crate::Origin,
    pub front: bool,
    pub plain: bool,
    pub version: Box<[u8]>,
    pub before: List<Line>,
    pub after: List<Line>,
    summary: status::Summary,
    tour: Option<super::playground::Note>,
    pub alert: Option<Box<[u8]>>,
    pub start: Start,
    pub tab: Option<Tab>,
    tab_body: TabBody,
    pub entries: List<Entry>,
    pub open_chats: usize,
    pub no_open_chats: bool,
    pub closed_shown: bool,
    pub keys_shown: bool,
    pub chat_return_seen: bool,
    pub needs_count: Count,
    pub overdue: bool,
    pub team_count: u32,
    pub picked: Option<(Row, bool)>,
    pub columns: u16,
    pub notes: foot::Notes,
    pub tick: Option<Wall>,
    pub wall: Wall,
    window: Window,
    rename: Option<RowName>,
}

/// The root's name editor in place of its chat's row (temper/docs/design/client/tui/pages/keys.md, 4).
#[derive(Debug)]
struct RowName {
    row: Row,
    value: Box<[u8]>,
    focus: u64,
}

impl RowName {
    fn draw(&self, b: &mut Builder, words: &Words) {
        b.open(Role::TextField);
        b.style(look::FIELD);
        b.name(&words.say(Word::RenameCommand, &[]));
        b.state(State::SubmitsOnEnter);
        b.value(&self.value, 0);
        b.focus(self.focus);
        b.bind(Binding { owner: look::OWNER, token: super::ROW_NAME });
        b.close();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Start {
    Ordinary,
    Reading,
    Ended,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TabBody {
    Ordinary,
    TooLarge,
    Fallback,
}

/// The first frames of each project's launchpad and Status tab in this run.
#[derive(Debug)]
pub(crate) struct FirstShown {
    projects: Map<u32, ProjectShown>,
}

#[derive(Debug)]
struct ProjectShown {
    launchpad: Wall,
    status: Option<Wall>,
}

impl FirstShown {
    pub(crate) fn new() -> Self {
        Self { projects: Map::uncapped() }
    }

    fn project(&mut self, project: u32, wall: Wall) -> &mut ProjectShown {
        if !self.projects.contains_key(&project) {
            self.projects
                .insert(project, ProjectShown { launchpad: wall, status: None })
                .expect("one start per project");
        }
        self.projects.get_mut(&project).expect("first frame recorded")
    }
}

#[derive(Debug)]
pub(crate) enum Entry {
    Activity(Activity),
    Ended(activity::Ended),
    MoreEnded { project: u32 },
    Need(NeedRow),
    Team(team::TeamRow),
    Preference(config::PreferenceRow),
}

impl Entry {
    #[expect(clippy::manual_map, reason = "plain step code makes the optional role selection without a closure")]
    fn selection(&self) -> Option<Row> {
        match self {
            Self::Activity(row) => Some(row.row),
            Self::Ended(row) => Some(row.row()),
            Self::MoreEnded { project } => Some(Row::ShowMoreEnded { project: *project }),
            Self::Need(row) => Some(Row::Need { target: row.target }),
            Self::Preference(row) => Some(row.selection()),
            Self::Team(row) => match row.role {
                Some((project, task)) => Some(Row::Role { project, task }),
                None => None,
            },
        }
    }
}

impl Launchpad {
    fn refuse_tab(&mut self, words: &Words, subject: &[u8], refused: jig_client::TooLarge) {
        self.tab_body = TabBody::TooLarge;
        refused_lines(&mut self.before, words, subject, refused);
    }

    pub(crate) fn rows(&self) -> List<Row> {
        let mut rows = List::with_capacity(self.entries.len());
        for entry in &self.entries {
            if let Some(row) = entry.selection() {
                rows.push(row).expect("entries counted");
            }
        }
        rows
    }

    pub(crate) fn row_keys(&self, row: Row) -> Word {
        match row {
            Row::Chat { .. } => {
                for entry in &self.entries {
                    if let Entry::Activity(activity) = entry
                        && activity.row == row
                        && activity.paint != look::CHAT_CLOSED
                    {
                        return if activity.closable { Word::ClosableChatRowKeys } else { Word::ChatRowKeys };
                    }
                }
                Word::ClosedChatRowKeys
            }
            Row::Need { .. } => Word::NeedRowKeys,
            Row::Role { .. } => Word::RoleRowKeys,
            Row::Goal { .. } => Word::GoalRowKeys,
            Row::EndedSummary { .. } => Word::KeysNotice,
            Row::ShowMoreEnded { .. } => Word::ShowMoreEndedKeys,
            Row::Preference { .. } => Word::PreferenceRowKeys,
        }
    }

    pub(super) const fn renaming(&self) -> bool {
        self.rename.is_some()
    }

    fn picks(&self, row: Row) -> bool {
        if let Some((picked, _)) = self.picked { picked == row } else { false }
    }

    fn inner(&self) -> usize {
        (if self.columns == 0 { 80 } else { usize::from(self.columns) }).saturating_sub(2)
    }

    fn room(&self) -> usize {
        self.inner().saturating_sub(2)
    }
}

pub(super) const fn tag_paint(place: u32) -> Style {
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

pub(super) fn item(b: &mut Builder, picked: bool) {
    b.open(Role::Item);
    if picked {
        b.style(look::PICKED);
    }
}

fn ink(picked: bool, style: Style) -> Option<Style> {
    if picked { None } else { Some(style) }
}

#[derive(Debug)]
pub(crate) struct Line {
    pub role: Role,
    pub words: Box<[u8]>,
    pub style: Option<Style>,
}
fn push(lines: &mut List<Line>, role: Role, words: &[u8], style: Option<Style>) {
    lines.push(Line { role, words: copy_of(words), style }).expect("launchpad lines fit their bound");
}

fn refused_lines(lines: &mut List<Line>, words: &Words, subject: &[u8], refused: jig_client::TooLarge) {
    push(lines, Role::Paragraph, &words.view().say(Shared::PartTooLarge, &[]), None);
    push(lines, Role::Paragraph, &shared::too_large_details(words.view(), subject, refused), None);
}

pub(super) fn add_tick(tick: &mut Option<Wall>, next: Option<Wall>) {
    *tick = [*tick, next].into_iter().flatten().min();
}

fn columns(bytes: &[u8]) -> usize {
    usize::try_from(foot::width(bytes)).expect("display width fits")
}

fn tail_row(b: &mut Builder, title: &[u8], tail: &[u8], overdue: &[u8], room: usize, picked: bool, words: &Words) {
    let reserved = columns(tail).saturating_add(columns(overdue));
    let space = if reserved == 0 { room } else { room.saturating_sub(reserved).saturating_sub(2) };
    let (title, _) = cut(title, space, words);
    if reserved == 0 {
        span(b, &title, None);
    } else {
        span(b, &padded(&title, space.saturating_add(2)), None);
        span(b, tail, ink(picked, look::HINT));
        span(b, overdue, Some(look::SIGNAL));
    }
}

pub(super) fn padded(bytes: &[u8], width: usize) -> Box<[u8]> {
    let mut spaces =
        List::with_capacity(u32::try_from(width.saturating_sub(columns(bytes))).expect("project padding fits"));
    for _column in columns(bytes)..width {
        spaces.push(b' ').expect("project padding fits");
    }
    concat(&[bytes, spaces.as_slice()])
}
#[expect(clippy::disallowed_methods, reason = "cutting validated UTF-8 view words at character and word boundaries")]
pub(super) fn cut(bytes: &[u8], room: usize, words: &Words) -> (Box<[u8]>, usize) {
    let line = core::str::from_utf8(bytes).expect("view words are UTF-8");
    if columns(bytes) <= room {
        return (copy_of(bytes), bytes.len());
    }
    if room == 0 {
        return (Box::default(), 0);
    }
    let mut end = 0;
    let mut word_end = None;
    let mut previous = 0;
    let mut used = 0_usize;
    for (at, character) in line.char_indices() {
        if character.is_whitespace() && previous != 0 {
            word_end = Some(previous);
        }
        used = used.saturating_add(usize::from(skein_ui_screen::width(character)));
        if used >= room {
            end = at;
            break;
        }
        if !character.is_whitespace() {
            previous = at.checked_add(character.len_utf8()).expect("line fits memory");
        }
    }
    let end = word_end.unwrap_or(end);
    (concat(&[bytes.get(..end).expect("word boundary"), &words.say(Word::Dots, &[])]), end)
}
fn span(b: &mut Builder, bytes: &[u8], style: Option<Style>) {
    b.open(Role::Text);
    if let Some(style) = style {
        b.style(style);
    }
    b.run(Run::Plain, bytes);
    b.close();
}
fn project(root: &Domain, me: &c::Me) -> Option<u32> {
    match root.pages().address() {
        Address::Home { project } => Some(*project),
        Address::AllHome
        | Address::Inbox { .. }
        | Address::InboxDetail { .. }
        | Address::Chats { .. }
        | Address::NewChat
        | Address::Ask { .. }
        | Address::Tell { .. }
        | Address::Told
        | Address::Remembered
        | Address::Members
        | Address::Limits
        | Address::Accounts
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::ConnectModel { .. }
        | Address::Welcome { .. }
        | Address::Task { .. }
        | Address::Work { .. }
        | Address::Chat { .. }
        | Address::Talk { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Settings { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Team { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Repositories { .. }
        | Address::Adopt { .. } => {
            let first = me.projects.get(0)?;
            Some(first.project)
        }
    }
}
fn name(me: &c::Me, number: u32) -> Option<Box<[u8]>> {
    for project in &me.projects {
        if project.project == number {
            return Some(copy_of(project.name.bytes()));
        }
    }
    None
}
pub(crate) fn read(root: &Domain, tui: &Tui, words: &Words, wall: Wall, first: &mut FirstShown) -> Launchpad {
    let me = if root.client().link().state == Link::SignedOut { None } else { root.pages().me(root.client()) };
    let number = match me {
        Some(me) => project(root, me),
        None => None,
    };
    let project = match (me, number) {
        (Some(me), Some(number)) => name(me, number),
        (Some(_), None) | (None, Some(_) | None) => None,
    };
    let mut part = Launchpad {
        project,
        address: tui.address().clone(),
        front: tui.front(),
        plain: tui.plain(),
        version: copy_of(tui.version()),
        before: List::uncapped(),
        after: List::uncapped(),
        summary: status::Summary::new(),
        tour: None,
        alert: if tui.unkept() { Some(words.say(Word::NotKept, &[])) } else { None },
        start: Start::Ordinary,
        tab: None,
        tab_body: TabBody::Ordinary,
        entries: List::uncapped(),
        open_chats: 0,
        no_open_chats: false,
        closed_shown: tui.closed_chats_shown(),
        keys_shown: tui.keys_shown(),
        chat_return_seen: true,
        needs_count: Count::default(),
        overdue: false,
        team_count: 0,
        picked: tui.picked(),
        columns: tui.columns(),
        notes: foot::read_notes(root, tui, words),
        tick: None,
        wall,
        window: Window::new(0, 0),
        rename: None,
    };
    if root.client().link().state == Link::OutOfDate {
        push(&mut part.before, Role::Paragraph, &words.view().say(Shared::OutOfDateMain, &[]), None);
    } else if let Some(me) = me {
        if let Some(number) = number {
            if part.project.is_some() && root.pages().address() == &(Address::Home { project: number }) {
                load(&mut part, root, tui, words, number, me, first);
            }
        } else {
            push(&mut part.before, Role::Paragraph, &words.view().say(Shared::NoProjectYet, &[]), None);
            push(
                &mut part.before,
                Role::Paragraph,
                &words.say(Word::NoProject, &[Hole::Name(tui.address().print())]),
                None,
            );
        }
    } else {
        push(
            &mut part.before,
            Role::Paragraph,
            &words.say(Word::Connecting, &[Hole::Name(crate::place(tui.address(), false))]),
            None,
        );
    }
    let first = if part.tab == Some(tui.tab()) { tui.window_first() } else { 0 };
    part.seat(first, usize::from(tui.body_rows()), words);
    part.rename = row_name(&part, root, tui);
    part
}

fn row_name(part: &Launchpad, root: &Domain, tui: &Tui) -> Option<RowName> {
    let name = root.pages().chat_name()?;
    let row = Row::Chat { task: name.task() };
    if part.tab != Some(Tab::Chats)
        || !part.picks(row)
        || root.pages().address() != &(Address::Home { project: name.project() })
        || tui.quitting()
    {
        return None;
    }
    let after = part.window.after.min(part.open_chats);
    for entry in part.entries.iter().take(after).skip(part.window.first) {
        if entry.selection() == Some(row) {
            return Some(RowName { row, value: copy_of(name.words()), focus: tui.focus() });
        }
    }
    None
}

fn load(
    part: &mut Launchpad,
    root: &Domain,
    tui: &Tui,
    words: &Words,
    number: u32,
    me: &c::Me,
    first: &mut FirstShown,
) {
    let wall = part.wall;
    let mut hidden = ProjectShown { launchpad: wall, status: None };
    let first = if part.keys_shown { &mut hidden } else { first.project(number, wall) };
    if let Some(until) = tui.launchpad_deadline() {
        if part.wall >= until || launchpad::answered(root, number) {
            part.start = Start::Ended;
        } else if tui.tab() != Tab::Config {
            part.start = Start::Reading;
            part.chat_return_seen = false;
            part.tick = Some(until);
            let reading =
                words.say(Word::ReadingProject, &[Hole::Name(copy_of(part.project.as_deref().unwrap_or_default()))]);
            push(&mut part.before, Role::Paragraph, &reading, Some(look::HINT));
            return;
        }
    }
    let team = team::rows(root, number, me, words, wall);
    part.team_count = team.len();
    let tab = if tui.tab() == Tab::Team && team.is_empty() {
        part.picked = None;
        Tab::Status
    } else {
        tui.tab()
    };
    part.tab = Some(tab);
    part.tour = super::playground::note(root, number, words);
    part.needs_count = rail::count(root, number);
    let count = match launchpad::needs(root, number) {
        home::Needs::Unknown => home::Needs::Unknown,
        home::Needs::Count { .. } => home::Needs::Count { count: part.needs_count.count, cut: part.needs_count.cut },
    };
    activity::chats(part, root, tui, me, number, words);
    needs::read(part, root, me, number, count, words);
    match tab {
        Tab::Team => {
            for row in team.into_boxed() {
                part.entries.push(Entry::Team(row)).expect("launchpad team rows");
            }
        }
        Tab::Status => {
            let since = *first.status.get_or_insert(wall);
            status::read(part, root, me, number, count, words, since);
        }
        Tab::Config => config::read(part, root, tui, number),
        Tab::Chats | Tab::Needs
            if !part.keys_shown && part.tab_body == TabBody::Ordinary && part.entries.is_empty() =>
        {
            tab_wait(part, root, number, first.launchpad, words);
        }
        Tab::Chats | Tab::Needs => {}
    }
}

fn tab_wait(part: &mut Launchpad, root: &Domain, project: u32, since: Wall, words: &Words) {
    use launchpad::{Part, ReadState};
    let (read, reading, timed, failed) = match part.tab {
        Some(Tab::Chats) => (Part::Chats, Word::ReadingChats, Word::ReadingChatsTime, Word::ReadingChatsFailed),
        Some(Tab::Needs) => (Part::Needs, Word::ReadingNeeds, Word::ReadingNeedsTime, Word::ReadingNeedsFailed),
        Some(Tab::Team | Tab::Status | Tab::Config) | None => return,
    };
    let line = match launchpad::read_state(root, project, read) {
        ReadState::Answered => return,
        ReadState::Failed => words.say(failed, &[]),
        ReadState::Out => match wait_time(part, since, words) {
            Some(time) => words.say(timed, &[Hole::Name(time)]),
            None => words.say(reading, &[]),
        },
    };
    part.tab_body = TabBody::Fallback;
    part.before.clear();
    push(&mut part.before, Role::Paragraph, &line, Some(look::HINT));
}

fn wait_time(part: &mut Launchpad, since: Wall, words: &Words) -> Option<Box<[u8]>> {
    if !part.keys_shown {
        add_tick(&mut part.tick, working::next_second(since, part.wall));
    }
    let seconds = working::seconds(since, part.wall);
    if seconds == 0 { None } else { Some(working::time(seconds, words)) }
}

fn tabs(b: &mut Builder, part: &Launchpad, open: Tab, words: &Words) {
    b.open(Role::Region);
    b.region(look::TABS);
    b.open(Role::Paragraph);
    let mut used = 0_usize;
    let mut underline = (0, 0);
    for &tab in Tab::drawn(part.team_count != 0) {
        let (label, count, cut) = match tab {
            Tab::Chats => (Word::ChatsTab, u64::try_from(part.open_chats).expect("chat count fits"), false),
            Tab::Needs => (Word::NeedsYou, u64::from(part.needs_count.count), part.needs_count.cut),
            Tab::Team => (Word::TeamTab, u64::from(part.team_count), false),
            Tab::Status => (Word::StatusTab, 0, false),
            Tab::Config => (Word::ConfigTab, 0, false),
        };
        if used > 0 {
            span(b, b"   ", None);
            used = used.saturating_add(3);
        }
        let start = used;
        let label = words.say(label, &[]);
        let style = if tab == open { look::TAB_OPEN } else { look::TAB };
        span(b, &label, Some(style));
        used = used.saturating_add(columns(&label));
        if count > 0 {
            let count = Decimal::of(count);
            let suffix: &[u8] = if cut { b"+" } else { b"" };
            let amount = concat(&[b" ", count.as_bytes(), suffix]);
            let style = if tab != Tab::Needs {
                style
            } else if part.overdue {
                look::TAB_OVERDUE
            } else {
                look::TAB_COUNT
            };
            span(b, &amount, Some(style));
            used = used.saturating_add(columns(&amount));
        }
        if tab == open {
            underline = (start, used.saturating_sub(start));
        }
    }
    let hint = words.say(Word::TabSwitches, &[]);
    let gap = part.inner().saturating_sub(used).saturating_sub(columns(&hint));
    if gap >= 2 {
        span(b, &padded(b"", gap), None);
        span(b, &hint, Some(look::HINT));
    }
    b.close();
    b.open(Role::Paragraph);
    span(b, &padded(b"", underline.0), None);
    let rule = "─".as_bytes();
    let mut line = Writer::new(underline.1.saturating_mul(rule.len()));
    for _column in 0..underline.1 {
        line.put(rule).expect("open tab's underline fits");
    }
    span(b, &line.finish(), Some(look::TAB_OPEN));
    b.close();
    b.close();
}

fn entries(b: &mut Builder, part: &Launchpad, words: &Words) {
    let activity = activity::widths(&part.entries);
    let heading = part.row_heading();
    let ended = activity::ended_widths(match heading {
        Some((start, window::RowHeading::EndedWork)) => {
            part.entries.as_slice().get(start..).expect("section starts at an entry")
        }
        Some((_, window::RowHeading::ClosedChats)) | None => &[],
    });
    let team = team::widths(&part.entries);
    let config = if part.tab == Some(Tab::Config) { config::name_width(&part.entries, words) } else { 0 };
    let mut list = false;
    for (index, entry) in part.entries.as_slice().iter().enumerate().take(part.window.after).skip(part.window.first) {
        if part.window.heading
            && let Some((at, head)) = heading
            && index == at
        {
            if list {
                b.close();
                list = false;
            }
            text(b, Role::Paragraph, b"", None);
            text(b, Role::Paragraph, &head.say(words), Some(look::HEAD));
        }
        if !list {
            b.open(Role::List);
            b.style(look::ROWS);
            list = true;
        }
        if let Some(name) = &part.rename
            && entry.selection() == Some(name.row)
        {
            name.draw(b, words);
            continue;
        }
        match entry {
            Entry::Activity(row) => activity::draw(b, row, activity, part, words),
            Entry::Ended(row) => activity::draw_ended(b, row, ended, part, words),
            Entry::MoreEnded { project } => {
                item(b, part.picks(Row::ShowMoreEnded { project: *project }));
                span(b, &words.view().say(Shared::WorkShowMore, &[]), None);
                b.close();
            }
            Entry::Need(row) => needs::draw(b, row, part, words),
            Entry::Team(row) => team::draw(b, row, team, part, words),
            Entry::Preference(row) => config::draw(b, row, config, part, words),
        }
    }
    if list {
        b.close();
    }
}

fn lines(b: &mut Builder, lines: &List<Line>) {
    for line in lines {
        text(b, line.role, &line.words, line.style);
    }
}

fn sections(b: &mut Builder, part: &Launchpad, words: &Words) {
    b.open(Role::Region);
    b.region(look::SECTIONS);
    b.open(Role::Group);
    b.style(look::SPACED);
    b.open(Role::Region);
    if let Some(tour) = &part.tour {
        tour.draw(b);
    }
    tab_body(b, part, words);
    if let Some(alert) = &part.alert {
        text(b, Role::Alert, alert, Some(look::REFUSED));
    }
    b.close();
    b.open(Role::Region);
    if part.notes.follows_end() {
        b.open(Role::Group);
    }
    foot::draw_other_notes(b, &part.notes, words);
    foot::draw_link_note(b, &part.notes, words);
    if part.notes.follows_end() {
        b.close();
    }
    b.close();
    b.close();
    b.close();
}

fn tab_body(b: &mut Builder, part: &Launchpad, words: &Words) {
    if part.tab_body == TabBody::Fallback && part.entries.is_empty() {
        lines(b, &part.before);
        return;
    }
    part.summary.draw(b);
    if part.window.top {
        if part.window.first > 0 {
            text(b, Role::Paragraph, &above(part.window.first, words), Some(look::HINT));
        } else if part.tab == Some(Tab::Chats) {
            text(b, Role::Paragraph, &words.say(Word::OpenHead, &[]), Some(look::HEAD));
        }
    }
    if part.tab_body != TabBody::Fallback {
        lines(b, &part.before);
    }
    entries(b, part, words);
    lines(b, &part.after);
    if part.window.lower {
        let lower = part.below(part.window.after, words);
        if !lower.is_empty() {
            text(b, Role::Paragraph, &lower, Some(look::HINT));
        }
    }
}

pub(crate) fn draw(b: &mut Builder, part: &Launchpad, words: &Words, _binds: &mut Binds) {
    b.open(Role::Main);
    super::header::draw(b, part.front, part.plain, &part.version, &part.address, words);
    if part.keys_shown {
        keys::draw(b, part.columns, part.team_count != 0, words);
    } else {
        if let Some(open) = part.tab {
            tabs(b, part, open, words);
        }
        sections(b, part, words);
    }
    b.close();
}
