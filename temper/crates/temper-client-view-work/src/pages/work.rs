//! Work's head, filters and cards (temper/docs/design/client/pages/README.md; client/web/look.md).
mod last_day;
pub(super) mod milestone;

use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Wall};
use skein_ui::{Builder, Fraction, Role, Run, Style, phrases::Hole};
use temper_client_domain::{
    Address, ChatsFilter, Domain, GoalsFilter, WaitsFilter, WorkFilter,
    pages::{
        Act,
        changes::State,
        work::{
            self, Item, Work,
            recent::{self, Input},
        },
    },
};
use temper_client_protocol_wire::v1 as w;

pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, times: &mut Times) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    let placed = work::flight(root, project);
    let clock = recent::Clock::new(times.now, words.zone_minutes);
    let landed = match recent::input(root, project) {
        Input::Ready(Some(rows)) => Some(recent::select(rows, &clock)),
        Input::Ready(None) | Input::Pending | Input::Refused(_) => None,
    };
    if landed.is_some() {
        times.next = [times.next, clock.next_hour()].into_iter().flatten().min();
    }
    let landed_count = match &landed {
        Some(rows) => rows.rows.len(),
        None => 0,
    };
    work_intro(b, root, words, project, times, placed.as_ref(), landed_count);
    let chats_refused = match root.pages().chats() {
        Some(chats) => chats.too_large(root.client()),
        None => None,
    };
    let flight = match &placed {
        Some(placed) => placed.as_slice(),
        None => &[],
    };
    if !flight.is_empty() {
        section(b, words, Word::WorkFlightSection, count(flight), Some(Word::WorkNewest));
    }
    flight_refusals(b, root, words, chats_refused);
    for card in flight {
        card_view(b, root, words, bindings, times, project, card);
    }
    if !flight.is_empty() {
        b.close();
    }
    if placed.is_some()
        && let Some(landed) = &landed
        && !landed.rows.is_empty()
    {
        last_day::draw(b, root, words, bindings, project, times, &clock, landed);
    }
    b.close();
}

fn count(cards: &[work::Card]) -> u32 {
    u32::try_from(cards.len()).expect("placed cards fit")
}

fn flight_refusals(b: &mut Builder, root: &Domain, words: &Words, chats: Option<jig_client::TooLarge>) {
    let goals = match root.pages().goals() {
        Some(goals) => goals.too_large(root.client()),
        None => None,
    };
    let milestones = match root.pages().milestones() {
        Some(milestones) => milestones.too_large(root.client()),
        None => None,
    };
    for (subject, refusal) in [(Word::Goals, goals), (Word::RailWork, milestones), (Word::Chats, chats)] {
        if let Some(refused) = refusal {
            crate::common::too_large::part(b, words, &words.say(subject, &[]), refused);
        }
    }
}

fn work_intro(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    project: u32,
    times: &mut Times,
    flight: Option<&List<work::Card>>,
    landed: u32,
) {
    let name = super::project_name(root.pages().me(root.client()), project)
        .unwrap_or(words.say(Word::Project, &[Hole::Number(u64::from(project))]));
    b.open(Role::Slot);
    b.style(look::WORK_INTRO);
    text(b, Role::Paragraph, look::WORK_KICKER, &words.say(Word::WorkKicker, &[Hole::Name(name)]));
    if let Some(flight) = flight {
        let title = count_heading(flight.len(), landed, Word::WorkDayCount, words);
        text(b, Role::Heading { level: 1 }, look::WORK_HEADLINE, &title);
    } else {
        held_heading(b, words, 1, look::WORK_HEADLINE);
    }
    branch_line(b, root, words, times);
    if let Some(changes) = root.pages().changes()
        && let Some(refused) = changes.too_large(root.client())
    {
        crate::common::too_large::part(b, words, &words.say(Word::Changes, &[]), refused);
    }
    b.close();
}

fn branch_line(b: &mut Builder, root: &Domain, words: &Words, times: &mut Times) {
    use super::changes::{LinePart, queued};
    let mut parts = List::with_capacity(3);
    let branch = root.pages().work_branch();
    if let Some(branch) = branch {
        let label = if let Some(last) = branch.last_main {
            words.say(
                Word::ChangesMoved,
                &[Hole::Name(branch_name(words, branch)), Hole::Name(times.say(words, TimeForm::Ago, last))],
            )
        } else {
            words.say(Word::ChangesNothingLanded, &[])
        };
        parts.push(LinePart { words: label, red: false }).expect("room for age");
    }
    if let Some(panel) = panel(root) {
        let count = queued(panel);
        let label = if count == 0 {
            words.say(Word::ChangesNothingQueued, &[])
        } else {
            words.say(Word::ChangesQueued, &[Hole::Number(count)])
        };
        parts.push(LinePart { words: label, red: false }).expect("room for queue count");
    }
    if let Some(branch) = branch
        && branch.red
    {
        let label = words.say(Word::ChangesRed, &[Hole::Name(branch_name(words, branch))]);
        parts.push(LinePart { words: label, red: true }).expect("room for red");
    }
    if !parts.is_empty() {
        b.open(Role::Paragraph);
        b.style(look::WORK_LANDING);
        super::changes::landing_parts(b, parts.as_slice(), words);
        b.close();
    }
}

fn branch_name(words: &Words, branch: &work::Branch) -> Box<[u8]> {
    if branch.name.is_empty() { words.say(Word::ChangesLanding, &[]) } else { branch.name.clone() }
}

/// Goals and Changes retain their shared filter heading.
pub(crate) fn head(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    times: &mut Times,
) -> Option<Work> {
    let placed = match work::facts(root, project) {
        Some(facts) => Some(work::place(&facts, times.now)),
        None => None,
    };
    let name = super::project_name(root.pages().me(root.client()), project)
        .unwrap_or(words.say(Word::Project, &[Hole::Number(u64::from(project))]));
    b.open(Role::Slot);
    b.style(look::WORK_INTRO);
    text(b, Role::Paragraph, look::WORK_KICKER, &words.say(Word::WorkKicker, &[Hole::Name(name)]));
    if let Some(placed) = &placed
        && placed.known
    {
        text(b, Role::Heading { level: 1 }, look::WORK_HEADLINE, &heading(placed, words));
    } else {
        held_heading(b, words, 1, look::WORK_HEADLINE);
    }
    if let Some(panel) = panel(root) {
        let mut red = List::uncapped();
        for queue in &panel.queues {
            if queue.red {
                red.push(queue.branch.as_ref()).expect("one signal per queue");
            }
        }
        let facts = super::changes::LandingFacts::panel(panel, red.as_slice());
        b.open(Role::Paragraph);
        b.style(look::WORK_LANDING);
        super::changes::landing_parts(b, &super::changes::landing_line(&facts, words, times), words);
        b.close();
    } else if root.pages().address() != &(Address::Changes { project })
        && let Some(changes) = root.pages().changes()
        && let Some(refused) = changes.too_large(root.client())
    {
        crate::common::too_large::part(b, words, &words.say(Word::Changes, &[]), refused);
    }
    filters(b, root, words, bindings, project, placed.as_ref());
    b.close();
    placed
}

/// The browser holds the heading's line unnamed; the terminal prints nothing for it.
pub(crate) fn held_heading(b: &mut Builder, words: &Words, level: u8, style: Style) {
    match words.shell {
        Shell::Browser => {
            b.open(Role::Heading { level });
            b.style(style);
            b.close();
        }
        Shell::Terminal => {}
    }
}

pub(crate) fn heading(placed: &Work, words: &Words) -> Box<[u8]> {
    count_heading(placed.in_flight.len(), placed.landed.len(), Word::WorkLandedCount, words)
}

fn count_heading(flight: u32, landed: u32, landed_word: Word, words: &Words) -> Box<[u8]> {
    let mut parts = List::with_capacity(3);
    for (count, word) in [(flight, Word::WorkFlightCount), (landed, landed_word)] {
        if count == 0 {
            continue;
        }
        let number = if count == 1 {
            words.say(Word::WorkOne, &[])
        } else {
            super::changes::count_named(u64::from(count), words)
        };
        let number = if parts.is_empty() { number } else { super::goals::lowercase(&number) };
        if !parts.is_empty() {
            parts.push(words.say(Word::GoalsWaySeparator, &[])).expect("two heading parts and a separator");
        }
        parts.push(words.say(word, &[Hole::Name(number)])).expect("two heading parts and a separator");
    }
    if parts.is_empty() {
        return words.say(Word::WorkNothing, &[]);
    }
    let mut heading = Box::default();
    for part in &parts {
        heading = crate::accounts::words::join(&[&heading, part]);
    }
    crate::accounts::words::join(&[&heading, &words.say(Word::GoalsWayEnd, &[])])
}

fn filters(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    placed: Option<&Work>,
) {
    let counts = match placed {
        Some(placed) if placed.known => placed.filters,
        Some(_) | None => work::Filters::default(),
    };
    let known = match placed {
        Some(placed) => placed.known,
        None => false,
    };
    let shown = work::shown(&counts);
    let current = root.pages().address();
    b.open(Role::Navigation);
    b.name(&words.say(Word::WorkFilters, &[]));
    b.style(look::WORK_FILTERS);
    for (show, count, word, unknown, address, active) in [
        (
            true,
            None,
            Word::GoalsAll,
            Word::GoalsAll,
            Address::Work { project, filter: WorkFilter::All },
            current == &(Address::Work { project, filter: WorkFilter::All }),
        ),
        (
            shown.goals,
            Some(counts.goals),
            Word::WorkGoalsFilter,
            Word::Goals,
            Address::Goals { project, filter: GoalsFilter::All },
            goals_current(current, project),
        ),
        (
            shown.changes,
            Some(counts.changes),
            Word::WorkChangesFilter,
            Word::Changes,
            Address::Changes { project },
            current == &(Address::Changes { project }),
        ),
        (true, None, Word::WaitsPage, Word::WaitsPage, Address::Waits { project, filter: WaitsFilter::ALL }, false),
        (
            shown.chats,
            Some(counts.chats),
            Word::WorkChatsFilter,
            Word::Chats,
            Address::Chats { filter: ChatsFilter::All },
            false,
        ),
    ] {
        if !show && !active {
            continue;
        }
        let label = match count {
            Some(count) if known => words.say(word, &[Hole::Number(u64::from(count))]),
            Some(_) => words.say(unknown, &[]),
            None => words.say(word, &[]),
        };
        filter_chip(b, bindings, &label, address, active);
    }
    b.close();
}
pub(crate) fn filter_chip(b: &mut Builder, bindings: &mut Bindings, label: &[u8], address: Address, current: bool) {
    crate::bindings::link(b, label, bindings.insert(Act::Go { address }));
    b.text(Run::Plain, label);
    b.style(look::WORK_CHIP);
    if current {
        b.state(skein_ui::State::Current);
        b.style(look::WORK_CURRENT);
    }
    b.close();
}

fn goals_current(address: &Address, project: u32) -> bool {
    if let Address::Goals { project: open, .. } = address { *open == project } else { false }
}

// With a right-side link, the caller closes the head after adding it.
fn section(b: &mut Builder, words: &Words, word: Word, count: u32, quiet: Option<Word>) {
    let name = words.say(word, &[Hole::Number(u64::from(count))]);
    b.open(Role::Region);
    b.name(&name);
    b.style(look::WORK_SECTION);
    b.open(Role::Slot);
    b.style(look::WORK_SECTION_HEAD);
    text(b, Role::Heading { level: 2 }, look::GOALS_SECTION_TITLE, &name);
    if let Some(quiet) = quiet {
        text(b, Role::Paragraph, look::WORK_BYLINE, &words.say(quiet, &[]));
        b.close();
    }
}

pub(crate) fn card_view(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    project: u32,
    card: &work::Card,
) {
    b.open(Role::Slot);
    b.style(look::WORK_CARD);
    let reason = match &card.attention {
        Some(attention) => {
            b.style(look::WORK_ATTENTION);
            crate::shared::attention::reason(attention, words, times, crate::shared::budgets(root))
        }
        None => None,
    };
    let why = reason.as_deref();
    match card.item {
        Item::Milestone(_) => milestone::card(b, root, words, bindings, times, card, why),
        Item::Goal(task) => goal(b, root, words, bindings, project, task, why),
        Item::Change(task) => change(b, root, words, bindings, task, why),
        Item::Chat(task) => live_chat(b, root, words, bindings, task, why),
    }
    if !card.changes.is_empty() {
        b.open(Role::List);
        b.style(look::WORK_ROWS);
        for row in &card.changes {
            change_row(b, root, words, bindings, times, row, look::WORK_ROW);
        }
        b.close();
    }
    if let Item::Goal(task) = card.item
        && let Some(page) = root.pages().goals()
        && let Some(report) = page.report(task)
        && let Some(at) = report.at
    {
        text(
            b,
            Role::Paragraph,
            look::WORK_BYLINE,
            &words.say(Word::WorkByline, &[Hole::Name(times.say(words, TimeForm::Clock, at))]),
        );
    }
    b.close();
}

fn attention_line(b: &mut Builder, why: Option<&[u8]>) {
    if let Some(why) = why {
        text(b, Role::Paragraph, look::WORK_ATTENTION_LINE, &skein_lib::bytes::concat(&[b"! ", why]));
    }
}

fn goal(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    task: u64,
    why: Option<&[u8]>,
) {
    let Some(page) = root.pages().goals() else { return };
    let Some(live) = page.live(root.client()) else { return };
    for line in live.iter().chain(page.ended()) {
        if line.chip.task != task {
            continue;
        }
        let mut parts = List::with_capacity(2);
        if let Some(way) = goal_way(root, project, line.label, words) {
            parts.push(FromPart::Plain(way)).expect("way and budget");
        }
        let numbers = line.budget.numbers;
        if super::budgets(root.pages().me(root.client())) == c::Budgets::On && numbers.budget > 0 {
            parts
                .push(FromPart::Plain(
                    words.say(Word::GoalSpent, &[Hole::Number(numbers.spent), Hole::Number(numbers.budget)]),
                ))
                .expect("way and budget");
        }
        linked_from(
            b,
            words,
            bindings,
            Word::WorkGoalTag,
            look::WORK_AGENT,
            line.chip.title.bytes(),
            Address::Task { task },
            parts.as_slice(),
        );
        attention_line(b, why);
        text(b, Role::Paragraph, look::WORK_QUOTE, &goal_headline(root, words, line));
        if line.delegates_total > 0 {
            let label = words.say(
                Word::GoalCount,
                &[Hole::Number(u64::from(line.delegates_done)), Hole::Number(u64::from(line.delegates_total))],
            );
            match words.shell {
                Shell::Browser => {
                    b.open(Role::Progress);
                    b.style(look::WORK_BAR);
                    b.name(&label);
                    b.fraction(Fraction {
                        done: u64::from(line.delegates_done.min(line.delegates_total)),
                        total: u64::from(line.delegates_total),
                    });
                    b.run(Run::Plain, &label);
                    b.close();
                }
                Shell::Terminal => text(b, Role::Paragraph, look::WORK_BAR, &label),
            }
        }
        return;
    }
}
/// The goal card's quote, also opened on its Home Progress row.
pub(super) fn goal_headline(root: &Domain, words: &Words, line: &c::TaskLine) -> Box<[u8]> {
    let Some(page) = root.pages().goals() else { return Box::default() };
    let task = line.chip.task;
    let report = page.report(task);
    let state = temper_client_domain::pages::goals::state(
        &line.chip,
        page.needs_person(task),
        report.is_some(),
        line.delegates_total,
    );
    let names = super::goals::Names::of(root);
    super::goals::headline(words, line, state, report, &names)
}

/// The title and Changes' state of a change on its way.
pub(super) struct OnItsWay<'a> {
    pub title: &'a [u8],
    pub state: Box<[u8]>,
}

pub(super) fn on_its_way<'a>(root: &'a Domain, words: &Words, task: u64) -> Option<OnItsWay<'a>> {
    for queue in &panel(root)?.queues {
        if let Some(flight) = &queue.in_flight
            && flight.member == task
        {
            let state = super::change::say(words, super::changes::step_word(&flight.step), &[]);
            return Some(OnItsWay { title: &flight.title, state });
        }
        for (index, row) in queue.changes.iter().enumerate() {
            if row.task == task {
                return Some(OnItsWay { title: &row.title, state: queue_label(queue, index, words) });
            }
        }
    }
    None
}

/// A lone change can be in flight without a queue; its attention line says why.
pub(super) fn in_flight_change<'a>(root: &'a Domain, words: &Words, task: u64) -> Option<OnItsWay<'a>> {
    if let Some(change) = on_its_way(root, words, task) {
        return Some(change);
    }
    for row in &panel(root)?.attending {
        if row.task == task {
            return Some(OnItsWay { title: &row.title, state: Box::default() });
        }
    }
    None
}

fn change(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, task: u64, why: Option<&[u8]>) {
    let Some(change) = in_flight_change(root, words, task) else { return };
    let state = if change.state.is_empty() { None } else { Some(FromPart::Plain(change.state)) };
    linked_from(
        b,
        words,
        bindings,
        Word::WorkChangeTag,
        look::WORK_CODE,
        change.title,
        Address::Task { task },
        state.as_slice(),
    );
    attention_line(b, why);
}

fn live_chat(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, task: u64, why: Option<&[u8]>) {
    let Some(line) = chat_line(root, task) else { return };
    // The chat list carries no creation time; activity and phase times do not name its start.
    linked_from(
        b,
        words,
        bindings,
        Word::WorkChatTag,
        look::WORK_PERSON,
        line.chip.title.bytes(),
        Address::Chat { task },
        &[],
    );
    attention_line(b, why);
}

pub(super) fn chat_line(root: &Domain, task: u64) -> Option<&c::TaskLine> {
    let chats = root.pages().chats()?;
    if let Some(live) = chats.live(root.client()) {
        for line in live {
            if line.chip.task == task {
                return Some(line);
            }
        }
    }
    if let Some(page) = &chats.page {
        for line in &page.live {
            if line.chip.task == task {
                return Some(line);
            }
        }
        for line in chats.closed_rows() {
            if line.chip.task == task {
                return Some(line);
            }
        }
    }
    None
}
pub(super) fn panel(root: &Domain) -> Option<&w::ChangesPanel> {
    let changes = root.pages().changes()?;
    if changes.too_large(root.client()).is_some() {
        return None;
    }
    match changes.state() {
        State::Shown(panel) => Some(panel),
        State::Loading | State::Ended => None,
    }
}
fn queue_word(index: usize, words: &Words) -> Box<[u8]> {
    if index == 0 {
        words.say(Word::ChangesChecking, &[])
    } else {
        words.say(
            Word::ChangesPlace,
            &[Hole::Name(super::changes::ordinal(
                skein_lib::len_u64(index).checked_add(1).expect("wire queue fits"),
                words,
            ))],
        )
    }
}
fn change_row(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    row: &work::Row,
    style: Style,
) {
    let task = row.task;
    if let Some(change) = on_its_way(root, words, task) {
        work_row(b, words, bindings, task, b"\xc2\xb7", change.title, &change.state, None, style);
        return;
    }
    let Some(panel) = panel(root) else { return };
    for change in &panel.landed {
        if change.task == task {
            let when = words
                .say(Word::GoalLanded, &[Hole::Name(times.say(words, TimeForm::Clock, Wall::from_nanos(change.at)))]);
            work_row(
                b,
                words,
                bindings,
                task,
                b"\xe2\x9c\x93",
                change.title.as_ref(),
                &when,
                row.signed.as_deref(),
                style,
            );
            return;
        }
    }
}
#[expect(clippy::too_many_arguments, reason = "a row carries its mark, link, status, byline and row token")]
pub(crate) fn work_row(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    task: u64,
    mark: &[u8],
    title: &[u8],
    status: &[u8],
    byline: Option<&[u8]>,
    style: Style,
) {
    b.open(Role::Item);
    b.style(look::WORK_ROW);
    if style != look::WORK_ROW {
        b.style(style);
    }
    b.open(Role::Paragraph);
    b.style(look::WORK_MONO);
    if style != look::WORK_ROW {
        b.style(look::MS_MARK);
    }
    b.name(mark);
    b.text(Run::Plain, mark);
    b.close();
    b.open(Role::Paragraph);
    link(b, words, bindings, &crate::common::chat::row_title(title), Address::Task { task });
    b.close();
    if let Some(byline) = byline {
        text(
            b,
            Role::Text,
            look::WORK_BYLINE,
            &crate::accounts::words::join(&[&words.say(Word::ToolSeparator, &[]), byline]),
        );
    }
    b.close();
    text(b, Role::Paragraph, look::WORK_BYLINE, status);
    b.close();
}
fn from(b: &mut Builder, words: &Words, tag: Word, style: Style) {
    b.open(Role::Paragraph);
    b.style(look::WORK_FROM);
    text(b, Role::Text, style, &words.say(tag, &[]));
    if words.shell == Shell::Terminal {
        b.text(Run::Plain, b" ");
    }
}
fn separated(b: &mut Builder, words: &Words, value: &[u8]) {
    words.text(b, Word::ToolSeparator, &[]);
    b.text(Run::Plain, value);
}
fn text(b: &mut Builder, role: Role, style: Style, value: &[u8]) {
    b.open(role);
    b.style(style);
    b.name(value);
    b.text(Run::Plain, value);
    b.close();
}
fn link(b: &mut Builder, _words: &Words, bindings: &mut Bindings, label: &[u8], address: Address) {
    crate::bindings::link(b, label, bindings.insert(Act::Go { address }));
    b.text(Run::Plain, label);
}

fn goal_way(root: &Domain, project: u32, label: u32, words: &Words) -> Option<Box<[u8]>> {
    for member in &root.pages().me(root.client())?.projects {
        if member.project != project {
            continue;
        }
        for template in &member.templates {
            if template.tracked.is_some() && template.flags.ended_by != c::EndedBy::Requester && template.label == label
            {
                return Some(super::goals::way_name(template, words));
            }
        }
    }
    None
}

#[derive(Debug)]
enum FromPart {
    Plain(Box<[u8]>),
    Quiet(Box<[u8]>),
}

#[expect(clippy::too_many_arguments, reason = "one card from line carries its tag, destination and read metadata")]
fn linked_from(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    tag: Word,
    style: Style,
    title: &[u8],
    address: Address,
    parts: &[FromPart],
) {
    let title = crate::common::chat::row_title(title);
    let title = if tag == Word::WorkChatTag {
        crate::accounts::words::join(&[
            &words.say(Word::WorkWithYou, &[]),
            &words.say(Word::ToolSeparator, &[]),
            &words.say(Word::WorkChatTitle, &[Hole::Name(title)]),
        ])
    } else {
        title
    };
    match words.shell {
        Shell::Browser => {
            from(b, words, tag, style);
            link(b, words, bindings, &title, address);
            b.close();
            for part in parts {
                match part {
                    FromPart::Plain(part) => separated(b, words, part),
                    FromPart::Quiet(part) => {
                        let suffix = crate::accounts::words::join(&[&words.say(Word::ToolSeparator, &[]), part]);
                        b.open(Role::Text);
                        b.style(look::WORK_FROM_QUIET);
                        b.run(Run::Plain, &suffix);
                        b.close();
                    }
                }
            }
            b.close();
        }
        Shell::Terminal => {
            let prefix = if tag == Word::MsTag {
                words.say(Word::MsTagTerminal, &[])
            } else {
                crate::accounts::words::join(&[&words.say(tag, &[]), b" "])
            };
            let mut label = crate::accounts::words::join(&[&prefix, &title]);
            for part in parts {
                let part = match part {
                    FromPart::Plain(part) | FromPart::Quiet(part) => part,
                };
                label = crate::accounts::words::join(&[&label, &words.say(Word::ToolSeparator, &[]), part]);
            }
            link(b, words, bindings, &label, address);
            b.style(look::WORK_FROM);
            b.close();
        }
    }
}

fn queue_label(queue: &w::ChangesQueue, index: usize, words: &Words) -> Box<[u8]> {
    if queue.way == w::Way::Queue {
        return queue_word(index, words);
    }
    let place = skein_lib::len_u64(index)
        .checked_add(1)
        .expect("wire queue fits")
        .checked_add(u64::from(queue.in_flight.is_some()))
        .expect("wire queue fits");
    words.say(Word::ChangesPlace, &[Hole::Name(super::changes::ordinal(place, words))])
}
