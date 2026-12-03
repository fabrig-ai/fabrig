//! Home's launchpad (temper/docs/design/client/tui/pages/launchpad.md, 2–7).
use super::{Binds, foot, front, text, too_large};
use crate::{
    Own, Row, Tui, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{Link, contract as c};
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, Run, Style, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{chats, home, launchpad, team},
};
use temper_client_view_parts::{
    common::home::{brief_words, needs_sentence, number_word, top_line},
    shared::{self, NeedMark},
};
use temper_client_view_words::words::{TimeForm, Times, Word as Shared};

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "header placement, terminal capability and offered acts are independent facts"
)]
pub(crate) struct Launchpad {
    pub project: Option<Box<[u8]>>,
    pub drafts: bool,
    pub talk: bool,
    pub web: bool,
    pub address: crate::Origin,
    pub front: bool,
    pub plain: bool,
    pub version: Box<[u8]>,
    pub playground: bool,
    pub lines: List<Line>,
    pub brief_too_large: Option<jig_client::TooLarge>,
    pub left_off_too_large: [Option<jig_client::TooLarge>; 2],
    pub needs_too_large: Option<jig_client::TooLarge>,
    pub start: Start,
    pub left_off: List<LeftOff>,
    pub left_off_ready: bool,
    pub picked: Option<(Row, bool)>,
    pub needs: Box<[NeedRow]>,
    pub other_needs: Option<Box<[u8]>>,
    pub team: List<TeamRow>,
    pub columns: u16,
    pub notes: foot::Notes,
    pub tick: Option<Wall>,
    pub wall: Wall,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Start {
    Ordinary,
    Reading,
    Ended,
}
#[derive(Debug)]
pub(crate) struct LeftOff {
    pub task: u64,
    pub title: Box<[u8]>,
    pub kind: LeftKind,
    pub at: Box<[u8]>,
    pub state: Box<[u8]>,
    pub closable: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeftKind {
    Chat { session: bool },
    Goal,
}
#[derive(Debug)]
pub(crate) struct NeedRow {
    pub object: c::ObjectKey,
    pub mark: NeedMark,
    pub words: Box<[u8]>,
    pub since: Option<Wall>,
    pub overdue: bool,
}
#[derive(Debug)]
pub(crate) struct TeamRow {
    pub role: Option<(u32, u64)>,
    pub name: Box<[u8]>,
    pub areas: Box<[u8]>,
    pub line: Box<[u8]>,
}
const START: [Own; 4] = [Own::Draft, Own::Talk, Own::Ask, Own::Web];

impl Launchpad {
    pub(crate) fn rows(&self) -> List<Row> {
        if self.start == Start::Reading {
            return List::with_capacity(0);
        }
        let mut rows = List::with_capacity(16); // 3 left off, 5 needs, 4 roles, 4 Start.
        for left in &self.left_off {
            rows.push(left.row()).expect("left-off rows counted");
        }
        for need in self.needs.iter().take(5) {
            rows.push(Row::Need { object: need.object }).expect("need rows counted");
        }
        for member in &self.team {
            if let Some((project, task)) = member.role {
                rows.push(Row::Role { project, task }).expect("role rows counted");
            }
        }
        for command in START {
            if self.starts(command) {
                rows.push(Row::Start { command }).expect("Start rows counted");
            }
        }
        rows
    }

    pub(crate) fn row_keys(&self, row: Row) -> Word {
        if let Row::Chat { .. } = row {
            for left in &self.left_off {
                if left.row() == row && left.closable {
                    return Word::ClosableChatRowKeys;
                }
            }
            Word::ChatRowKeys
        } else {
            Word::ListKeys
        }
    }

    fn starts(&self, command: Own) -> bool {
        self.project.is_some()
            && match command {
                Own::Draft => self.drafts,
                Own::Ask => true,
                Own::Talk => self.talk,
                Own::Web => self.web,
                Own::Project
                | Own::Brief
                | Own::Needs
                | Own::Open
                | Own::Rename
                | Own::Close
                | Own::Tell
                | Own::Theme => false,
            }
    }

    fn picks(&self, row: Row) -> bool {
        match self.picked {
            Some((picked, _)) => picked == row,
            None => false,
        }
    }
}

impl LeftOff {
    fn row(&self) -> Row {
        match self.kind {
            LeftKind::Chat { .. } => Row::Chat { task: self.task },
            LeftKind::Goal => Row::Goal { task: self.task },
        }
    }
}

fn item(b: &mut Builder, picked: bool) {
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
    lines.push(Line { role, words: copy_of(words), style }).expect("launchpad lines fit their header bound");
}
fn project(root: &Domain, me: &c::Me) -> Option<u32> {
    match root.pages().address() {
        Address::Home { project } => Some(*project),
        Address::AllHome
        | Address::Inbox { .. }
        | Address::Chats { .. }
        | Address::NewChat { .. }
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
        | Address::Chat { .. }
        | Address::Talk { .. }
        | Address::Work { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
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
fn left_off(root: &Domain, tui: &Tui, me: &c::Me, words: &Words, wall: Wall, tick: &mut Option<Wall>) -> List<LeftOff> {
    let mut lines = List::with_capacity(3);
    let Some(reads) = root.pages().left_off() else { return lines };
    let Address::Home { project } = *root.pages().address() else { return lines };
    let tasks = reads.chats(root.client());
    let mut goal: Option<&c::TaskLine> = None;
    if let Some(tasks) = reads.goals(root.client()) {
        for row in &tasks.rows {
            if row.requester != c::Requester::Person(me.party.number) || chats::ended(&row.chip) {
                continue;
            }
            if match goal {
                Some(held) => before(row, held),
                None => true,
            } {
                goal = Some(row);
            }
        }
    }
    // Three passes retain the next row in activity order, with only one goal.
    let mut previous: Option<&c::TaskLine> = None;
    for _place in 0_u32..3 {
        let mut newest = None;
        let mut kind = LeftKind::Goal;
        if let Some(row) = goal
            && match previous {
                Some(previous) => before(previous, row),
                None => true,
            }
        {
            newest = Some(row);
        }
        if let Some(tasks) = tasks {
            for row in &tasks.rows {
                if chats::ended(&row.chip) || tui.closed_chat(row.chip.task) {
                    continue;
                }
                if let Some(previous) = previous
                    && !before(previous, row)
                {
                    continue;
                }
                if match newest {
                    Some(held) => before(row, held),
                    None => true,
                } {
                    newest = Some(row);
                    kind = LeftKind::Chat { session: chats::drafting(me, project, &row.chip.executor) };
                }
            }
        }
        let Some(row) = newest else { break };
        let (at, next) = words.view().time(TimeForm::Dated, row.last_activity, wall);
        *tick = [*tick, next].into_iter().flatten().min();
        lines
            .push(LeftOff {
                task: row.chip.task,
                title: match kind {
                    LeftKind::Chat { .. } => shared::chat_row_title(&row.chip),
                    LeftKind::Goal => copy_of(row.chip.title.bytes()),
                },
                kind,
                at,
                state: shared::chat_state(row, me, words.view()),
                closable: match kind {
                    LeftKind::Chat { .. } => root.pages().closable_chat(root.client(), row.chip.task).is_some(),
                    LeftKind::Goal => false,
                },
            })
            .expect("at most three left-off rows");
        previous = Some(row);
    }
    lines
}
fn before(line: &c::TaskLine, other: &c::TaskLine) -> bool {
    line.last_activity > other.last_activity
        || (line.last_activity == other.last_activity && line.chip.task < other.chip.task)
}
fn home(part: &mut Launchpad, root: &Domain, project: u32, me: &c::Me, words: &Words, wall: Wall, tui: &Tui) {
    if root.pages().address() != &(Address::Home { project }) {
        return;
    }
    let facts = home::facts(root, project, wall);
    let needs_count = launchpad::needs(root, project);
    part.needs_too_large = match root.pages().inbox() {
        Some(inbox) => inbox.too_large(root.client()),
        None => None,
    };
    if let Some(reads) = root.pages().left_off() {
        part.left_off_too_large = reads.too_large(root.client());
    }
    if !part.playground {
        if needs_count != home::Needs::Unknown {
            let (headline, tick) =
                headline(words, part.project.as_deref().unwrap_or_default(), &facts, needs_count, wall);
            push(&mut part.lines, Role::Paragraph, &headline, None);
            part.tick = tick;
        } else if part.needs_too_large.is_some() && !facts.to_begin() {
            let (headline, tick) = shared::home_headline(words.view(), b"", &facts, wall);
            if !headline.is_empty() {
                push(&mut part.lines, Role::Paragraph, &headline, None);
            }
            part.tick = tick;
        }
        if !facts.to_begin() {
            if let home::Status::TooLarge(refused) = facts.status {
                part.brief_too_large = Some(refused);
            } else {
                brief(part, &facts, words, wall, tui.brief_shown());
            }
        }
    }
    part.team = team_rows(root, project, me, words, wall);
    part.left_off = left_off(root, tui, me, words, wall, &mut part.tick);
    if let Some(task) = tui.wanted_chat() {
        // Settle on the first frame with the section, or when the chat read shows no row.
        let [chats_too_large, _] = part.left_off_too_large;
        part.left_off_ready = !part.left_off.is_empty()
            || chats_too_large.is_some()
            || jig_client::shapes::template(me, project, jig_client::shapes::CHAT).is_none()
            || match root.pages().left_off() {
                Some(reads) => reads.chats(root.client()).is_some(),
                None => false,
            };
        let wanted = Row::Chat { task };
        for left in &part.left_off {
            if left.row() == wanted {
                part.picked = Some((wanted, true));
                break;
            }
        }
    }
    if part.needs_too_large.is_some() {
        part.other_needs = other_needs(root, me, project, false, words);
        return;
    }
    let mut needs = List::with_capacity(5);
    for prompt in shared::need_prompts(root, words.view()).into_iter().take(5) {
        if let Some(since) = prompt.since {
            let (_, tick) = words.view().time(TimeForm::Ago, since, wall);
            part.tick = [part.tick, tick].into_iter().flatten().min();
        }
        let overdue = match prompt.overdue {
            Some(at) if wall < at => {
                part.tick = Some(part.tick.unwrap_or(at).min(at));
                false
            }
            Some(_) => true,
            None => false,
        };
        needs
            .push(NeedRow {
                object: prompt.object,
                mark: prompt.mark,
                words: prompt.line.words,
                since: prompt.since,
                overdue,
            })
            .expect("five launchpad needs");
    }
    part.needs = needs.into_boxed();
    if needs_count != home::Needs::Unknown {
        part.other_needs = other_needs(root, me, project, !part.needs.is_empty(), words);
    }
}
pub(crate) fn headline(
    words: &Words,
    name: &[u8],
    facts: &home::Facts,
    needs: home::Needs,
    wall: Wall,
) -> (Box<[u8]>, Option<Wall>) {
    let count = facts.landed_since();
    let (landed, tick) = if !facts.to_begin() && facts.spell.is_none() && count > 0 {
        let mut times = Times::new(wall);
        let _line = top_line(words.view(), facts, &mut times, facts.mode);
        (since_looked(words, count), times.next)
    } else {
        shared::home_headline(words.view(), name, facts, wall)
    };
    if facts.to_begin() || facts.spell.is_some() && (facts.decided.is_some() || landed.is_empty()) {
        return (landed, tick);
    }
    let needs = needs_sentence(words.view(), needs, name);
    let gap: &[u8] = if landed.is_empty() || needs.is_empty() { b"" } else { b" " };
    (concat(&[&landed, gap, &needs]), tick)
}
fn since_looked(words: &Words, count: u64) -> Box<[u8]> {
    if count == 1 {
        return words.say(Word::LookedLandedOne, &[]);
    }
    let count = if let Ok(number) = u32::try_from(count)
        && let Some(word) = number_word(number)
    {
        words.view().say(word, &[])
    } else {
        skein_lib::Decimal::of(count).as_bytes().into()
    };
    words.say(Word::LookedLandedMany, &[Hole::Name(count)])
}
fn brief(part: &mut Launchpad, facts: &home::Facts, words: &Words, wall: Wall, opened: bool) {
    let Some(brief) = facts.brief() else { return };
    let Some((first, rest)) = brief.points.as_slice().split_first() else { return };
    push(&mut part.lines, Role::Paragraph, first, None);
    if opened && let Some(more) = brief_words(rest) {
        push(&mut part.lines, Role::Paragraph, &more, None);
    }
    let (clock, tick) = words.view().time(TimeForm::Clock, Wall::from_nanos(brief.at), wall);
    part.tick = [part.tick, tick].into_iter().flatten().min();
    let byline = words.say(Word::Byline, &[Hole::Name(clock)]);
    let byline = if opened { byline } else { concat(&[&byline, &words.say(Word::BriefMore, &[])]) };
    push(&mut part.lines, Role::Paragraph, &byline, Some(look::BYLINE));
}
fn other_needs(root: &Domain, me: &c::Me, project: u32, local: bool, words: &Words) -> Option<Box<[u8]>> {
    let mut total = 0_u64;
    let mut projects = 0_u64;
    let mut cut_count = false;
    let mut name: &[u8] = b"";
    for row in &me.projects {
        if row.project == project {
            continue;
        }
        let count = root.pages().needs().count(root.client(), root.forge().approvals(), row.project);
        if count.count == 0 {
            continue;
        }
        total = total.checked_add(u64::from(count.count)).expect("project counts fit");
        projects = projects.checked_add(1).expect("projects fit");
        cut_count |= count.cut;
        name = row.name.bytes();
    }
    let (count, hint) = match projects {
        0 => return None,
        1 => (
            words.say(
                if cut_count { Word::NeedsCutInProject } else { Word::NeedsInProject },
                &[Hole::Number(total), Hole::Name(copy_of(name))],
            ),
            words.say(Word::NamedProjectHint, &[Hole::Name(copy_of(name))]),
        ),
        _ => (
            words.say(
                if cut_count { Word::NeedsCutInProjects } else { Word::NeedsInProjects },
                &[Hole::Number(total), Hole::Number(projects)],
            ),
            words.say(Word::ProjectHint, &[]),
        ),
    };
    let also = if local { words.say(Word::AlsoNeeds, &[]) } else { Box::default() };
    Some(concat(&[&also, &count, &hint]))
}
fn held_areas(areas: Option<&team::HeldAreas>, holder: &team::Holder, words: &Words) -> Box<[u8]> {
    let Some(areas) = areas else { return Box::default() };
    let mut held: Box<[u8]> = Box::default();
    for area in &areas.rows {
        if area.holder.as_ref() == Some(holder) {
            held = if held.is_empty() { copy_of(&area.name) } else { concat(&[&held, b", ", &area.name]) };
        }
    }
    if areas.triager.as_ref() == Some(holder) {
        let triage = words.say(Word::Triage, &[]);
        held = if held.is_empty() { triage } else { concat(&[&held, b", ", &triage]) };
    }
    held
}
fn team_rows(root: &Domain, project: u32, me: &c::Me, words: &Words, wall: Wall) -> List<TeamRow> {
    let mut rows = List::with_capacity(4);
    if team::standing_roles(root, project).is_none() {
        return rows;
    }
    let shown = team::shown_at(root, project, wall);
    let Some(facts) = shown.facts() else { return rows };
    let areas = team::areas(root, project);
    let yours = held_areas(areas.as_ref(), &team::Holder::Party(me.party.number), words);
    let limit = if yours.is_empty() { 4 } else { 3 };
    for role in facts.roles.iter().take(limit) {
        rows.push(TeamRow {
            role: Some((project, role.task)),
            name: copy_of(&role.name),
            areas: held_areas(areas.as_ref(), &team::Holder::Task(role.task), words),
            line: role.now.as_deref().unwrap_or_default().into(),
        })
        .expect("four team rows");
    }
    if !yours.is_empty() {
        let mut line = Box::default();
        for person in &facts.people {
            if person.you {
                line = shared::person_line(words.view(), person).unwrap_or_default();
            }
        }
        rows.push(TeamRow { role: None, name: words.say(Word::You, &[]), areas: yours, line })
            .expect("person keeps fourth place");
    }
    rows
}
pub(crate) fn read(root: &Domain, tui: &Tui, words: &Words, wall: Wall) -> Launchpad {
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
        drafts: match number {
            Some(project) => temper_client_domain::pages::drafts_offered(root, project),
            None => false,
        },
        talk: match number {
            Some(project) => super::talk::available(root, project),
            None => false,
        },
        web: super::web_offered(root, tui),
        address: tui.address().clone(),
        front: tui.front(),
        plain: tui.plain(),
        version: copy_of(tui.version()),
        playground: front::playground(root, number),
        // The headline, the brief's two paragraphs and byline, and the sign-in alert.
        lines: List::with_capacity(5),
        brief_too_large: None,
        left_off_too_large: [None, None],
        needs_too_large: None,
        start: Start::Ordinary,
        left_off: List::with_capacity(3),
        left_off_ready: true,
        picked: tui.picked(),
        needs: Box::default(),
        other_needs: None,
        team: List::with_capacity(4),
        columns: tui.columns(),
        notes: foot::read_notes(root, tui, words),
        tick: None,
        wall,
    };
    if root.client().link().state == Link::OutOfDate {
        push(&mut part.lines, Role::Paragraph, &words.view().say(Shared::OutOfDateMain, &[]), None);
    } else if let Some(me) = me {
        if let Some(number) = number {
            if let Some(project) = &part.project {
                if let Some(until) = tui.launchpad_deadline()
                    && root.pages().address() == &(Address::Home { project: number })
                {
                    if wall < until && !launchpad::answered(root, number) {
                        part.start = Start::Reading;
                        part.left_off_ready = false;
                        part.tick = Some(until);
                        let reading = words.say(Word::ReadingProject, &[Hole::Name(project.clone())]);
                        push(&mut part.lines, Role::Paragraph, &reading, Some(look::HINT));
                    } else {
                        part.start = Start::Ended;
                    }
                }
                if part.start != Start::Reading {
                    home(&mut part, root, number, me, words, wall, tui);
                    if part.playground {
                        push(&mut part.lines, Role::Paragraph, &words.say(Word::PlaygroundBanner, &[]), None);
                    }
                }
            }
        } else {
            push(&mut part.lines, Role::Paragraph, &words.view().say(Shared::NoProjectYet, &[]), None);
            push(
                &mut part.lines,
                Role::Paragraph,
                &words.say(Word::NoProject, &[Hole::Name(tui.address().print())]),
                None,
            );
        }
    } else {
        push(
            &mut part.lines,
            Role::Paragraph,
            &words.say(Word::Connecting, &[Hole::Name(crate::place(tui.address(), false))]),
            None,
        );
    }
    if tui.unkept() {
        push(&mut part.lines, Role::Alert, &words.say(Word::NotKept, &[]), Some(look::REFUSED));
    }
    part
}
#[expect(
    clippy::disallowed_methods,
    reason = "view words are validated UTF-8, with a character per column as chat::cut"
)]
fn columns(bytes: &[u8]) -> usize {
    core::str::from_utf8(bytes).expect("view words are UTF-8").chars().count()
}
fn padded(bytes: &[u8], width: usize) -> Box<[u8]> {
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
    if line.chars().count() <= room {
        return (copy_of(bytes), bytes.len());
    }
    if room == 0 {
        return (Box::default(), 0);
    }
    let mut end = 0;
    let mut word_end = None;
    let mut previous = 0;
    for (column, (at, character)) in line.char_indices().enumerate() {
        if character.is_whitespace() {
            word_end = Some(previous);
        }
        if column == room.saturating_sub(1) {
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
#[expect(clippy::too_many_arguments, reason = "a row's styled words share one room calculation and hint placement")]
fn row(
    b: &mut Builder,
    part: &Launchpad,
    title: &[u8],
    tail: &[u8],
    signal: &[u8],
    hint: &[u8],
    mark: usize,
    picked: bool,
    words: &Words,
) {
    // Sections have one column of padding on each side and two for the item mark.
    let room = if part.columns == 0 { 80 } else { usize::from(part.columns) }
        .saturating_sub(4)
        .saturating_sub(mark)
        .saturating_sub(columns(signal));
    let with_hint = room.saturating_sub(columns(hint)).saturating_sub(2);
    let hint = if hint.is_empty() || with_hint < 24 { b"" } else { hint };
    let room = if hint.is_empty() { room } else { with_hint };
    let (line, end) = cut(&concat(&[title, tail]), room, words);
    let split = title.len().min(end);
    span(b, line.get(..split).expect("title boundary"), None);
    span(b, line.get(split..).expect("tail boundary"), ink(picked, look::HINT));
    if !signal.is_empty() {
        span(b, signal, Some(look::SIGNAL));
    }
    if !hint.is_empty() {
        span(b, &padded(b"", room.saturating_sub(columns(&line)).saturating_add(2)), None);
        span(b, hint, ink(picked, look::HINT));
    }
}
fn draw_team(b: &mut Builder, part: &Launchpad, words: &Words) {
    if part.team.is_empty() {
        return;
    }
    let Some(project) = &part.project else { return };
    let mut names = 0;
    let mut areas = 0;
    for row in &part.team {
        names = names.max(columns(&row.name));
        areas = areas.max(columns(&row.areas));
    }
    let room = if part.columns == 0 { 80 } else { usize::from(part.columns) }.saturating_sub(4);
    b.open(Role::Region);
    text(b, Role::Paragraph, &words.say(Word::TeamHead, &[Hole::Name(copy_of(project))]), Some(look::HEAD));
    b.open(Role::List);
    b.style(look::LEFT_OFF);
    for row in &part.team {
        let picked = match row.role {
            Some((project, task)) => part.picks(Row::Role { project, task }),
            None => false,
        };
        item(b, picked);
        let name = padded(&row.name, names.saturating_add(3));
        let areas = if areas == 0 { Box::default() } else { padded(&row.areas, areas.saturating_add(3)) };
        let (line, end) = cut(&concat(&[&name, &areas, &row.line]), room, words);
        let split = name.len().min(end);
        span(b, line.get(..split).expect("name boundary"), ink(picked, look::NAME));
        span(b, line.get(split..).expect("line boundary"), ink(picked, look::HINT));
        b.close();
    }
    b.close();
    b.close();
}
// Paragraph heads keep the section labels in the launchpad's token paint,
// without Term's colon. Description retains the two-column words indent.
#[expect(clippy::too_many_lines, reason = "the foot and launchpad retain their existing section layout")]
fn sections(b: &mut Builder, part: &Launchpad, words: &Words) {
    b.open(Role::Region);
    b.region(look::SECTIONS);
    if !part.lines.is_empty()
        || !part.left_off.is_empty()
        || !part.needs.is_empty()
        || part.project.is_some()
        || !part.notes.lines.is_empty()
        || part.notes.gave_up.is_some()
        || part.notes.log.is_some()
    {
        text(b, Role::Paragraph, b"", None);
    }
    b.open(Role::Group);
    b.style(look::SPACED);
    if !part.lines.is_empty() || part.brief_too_large.is_some() {
        b.open(Role::Region);
        for line in &part.lines {
            text(b, line.role, &line.words, line.style);
        }
        if let Some(refused) = part.brief_too_large {
            too_large(b, words, &words.view().say(Shared::HomeBrief, &[]), refused);
        }
        b.close();
    }
    if !part.left_off.is_empty() || part.left_off_too_large != [None, None] {
        b.open(Role::Region);
        let heading = words.say(Word::LeftOff, &[]);
        text(b, Role::Paragraph, &heading, Some(look::HEAD));
        for refused in part.left_off_too_large.into_iter().flatten() {
            too_large(b, words, &heading, refused);
        }
        b.open(Role::List);
        b.style(look::LEFT_OFF);
        for left in &part.left_off {
            let picked = part.picks(left.row());
            item(b, picked);
            let kind = match left.kind {
                LeftKind::Chat { session: true, .. } => Word::KindSession,
                LeftKind::Chat { session: false, .. } => Word::KindChat,
                LeftKind::Goal => Word::KindGoal,
            };
            let tail = concat(&[
                &words.say(kind, &[]),
                &words.say(Word::Separator, &[]),
                &left.at,
                &words.say(Word::Separator, &[]),
                &left.state,
            ]);
            row(b, part, &left.title, &tail, b"", b"", 0, picked, words);
            b.close();
        }
        b.close();
        b.close();
    }
    if !part.needs.is_empty() || part.other_needs.is_some() || part.needs_too_large.is_some() {
        b.open(Role::Region);
        let heading = words.say(Word::NeedsYou, &[]);
        text(b, Role::Paragraph, &heading, Some(look::HEAD));
        if let Some(refused) = part.needs_too_large {
            too_large(b, words, &words.view().say(Shared::NeedsYou, &[]), refused);
        }
        b.open(Role::List);
        b.style(look::LEFT_OFF);
        for (index, need) in part.needs.iter().take(5).enumerate() {
            let picked = part.picks(Row::Need { object: need.object });
            item(b, picked);
            let marker = match need.mark {
                NeedMark::Question => Word::Question,
                NeedMark::Money => Word::MoneyNeed,
                NeedMark::SignOff => Word::SignOffNeed,
                NeedMark::Other => Word::OtherNeed,
            };
            text(b, Role::Text, &words.say(marker, &[]), Some(look::SIGNAL));
            span(b, b" ", None);
            let hint = if index.checked_add(1) == Some(part.needs.len().min(5)) {
                words.say(Word::WalksThem, &[])
            } else {
                Box::default()
            };
            let tail = match need.since {
                Some(since) => {
                    let (ago, _) = words.view().time(TimeForm::Ago, since, part.wall);
                    concat(&[&words.say(Word::Separator, &[]), &words.say(Word::Asked, &[Hole::Name(ago)])])
                }
                None => Box::default(),
            };
            let signal = if need.overdue {
                concat(&[&words.say(Word::Separator, &[]), &words.view().say(Shared::NeedOverdue, &[])])
            } else {
                Box::default()
            };
            row(b, part, &need.words, &tail, &signal, &hint, 2, picked, words);
            b.close();
        }
        b.close();
        if let Some(line) = &part.other_needs {
            let room = if part.columns == 0 { 80 } else { usize::from(part.columns) }.saturating_sub(4);
            let (line, _) = cut(line, room, words);
            text(b, Role::Paragraph, &concat(&[b"  ", &line]), Some(look::HINT));
        }
        b.close();
    }
    draw_team(b, part, words);
    if part.start != Start::Reading && part.project.is_some() {
        b.open(Role::Region);
        text(b, Role::Paragraph, &words.say(Word::StartHead, &[]), Some(look::HEAD));
        b.open(Role::List);
        b.style(look::LEFT_OFF);
        let mut widest = 0;
        for command in START {
            if part.starts(command) {
                widest = widest.max(columns(command.name()));
            }
        }
        for command in START {
            if !part.starts(command) {
                continue;
            }
            let description = match command {
                Own::Draft => words.say(Word::DraftStart, &[]),
                Own::Talk => words.say(Word::TalkStart, &[]),
                Own::Ask => words.say(Word::AskTemper, &[]),
                Own::Web => words.say(Word::WebCommand, &[]),
                Own::Project
                | Own::Brief
                | Own::Needs
                | Own::Open
                | Own::Rename
                | Own::Close
                | Own::Tell
                | Own::Theme => continue,
            };
            let picked = part.picks(Row::Start { command });
            item(b, picked);
            text(b, Role::Text, &padded(command.name(), widest.saturating_add(3)), ink(picked, look::NAME));
            text(b, Role::Text, &description, ink(picked, look::HINT));
            b.close();
        }
        b.close();
        b.close();
    }
    if part.notes.follows_end() {
        b.open(Role::Group);
    } else {
        b.close();
    }
    foot::draw_other_notes(b, &part.notes, words);
    foot::draw_link_note(b, &part.notes, words);
    if part.notes.follows_end() {
        b.close();
        b.close();
    }
    b.close();
}
pub(crate) fn draw(b: &mut Builder, part: &Launchpad, words: &Words, _binds: &mut Binds) {
    b.open(Role::Main);
    super::header::draw(b, part.front, part.plain, &part.version, &part.address, words);
    sections(b, part, words);
    b.close();
}
