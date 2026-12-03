//! Work's head, filters and cards (temper/docs/design/client/pages/README.md; client/web/look.md).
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
        work::{self, Item, Landed, Work},
    },
};
use temper_client_protocol_wire::v1 as w;

pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, times: &mut Times) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    let placed = head(b, root, words, bindings, project, times);
    let drafts_only = root.pages().address() == &(Address::Work { project, filter: WorkFilter::Drafts });
    let chats_refused = match root.pages().chats() {
        Some(chats) => chats.too_large(root.client()),
        None => None,
    };
    let (flight, drafts, drafts_known) = match &placed {
        Some(placed) => (placed.in_flight.as_slice(), placed.drafts.as_slice(), placed.drafts_known),
        None => (&[][..], &[][..], false),
    };
    if !drafts_only {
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
    }
    let drafts_refused = match root.pages().drafts() {
        Some(drafts) => drafts.too_large(root.client()),
        None => None,
    };
    if !drafts.is_empty() {
        section(b, words, Word::WorkDraftsSection, count(drafts), Some(Word::WorkStartsEach));
    }
    if let Some(refused) = drafts_refused {
        crate::common::too_large::part(b, words, &words.say(Word::DraftsChats, &[]), refused);
    }
    if drafts_only && let Some(refused) = chats_refused {
        crate::common::too_large::part(b, words, &words.say(Word::Chats, &[]), refused);
    }
    for card in drafts {
        card_view(b, root, words, bindings, times, project, card);
    }
    if !drafts.is_empty() {
        b.close();
    } else if drafts_only && drafts_known && drafts_refused.is_none() && chats_refused.is_none() {
        text(b, Role::Paragraph, look::GOALS_EMPTY, &words.say(Word::GoalsEmpty, &[]));
    }
    if let Some(placed) = placed
        && !drafts_only
        && !placed.landed.is_empty()
    {
        section(b, words, Word::WorkLandedSection, placed.landed.len(), None);
        // The quiet link belongs at the right of the section's head.
        link(b, words, bindings, &words.say(Word::GoalsAll, &[]), Address::Changes { project });
        b.style(look::WORK_BYLINE);
        b.close();
        b.close();
        b.open(Role::List);
        b.style(look::WORK_ROWS);
        for row in &placed.landed {
            landed(b, root, words, bindings, times, row);
        }
        b.close();
        if placed.goal_branches > 0 {
            let line = if placed.goal_branches == 1 {
                words.say(Word::WorkGoalBranchOne, &[])
            } else {
                words.say(
                    Word::WorkGoalBranchMany,
                    &[Hole::Name(super::goals::lowercase(&super::changes::count_named(
                        u64::from(placed.goal_branches),
                        words,
                    )))],
                )
            };
            text(b, Role::Paragraph, look::WORK_BYLINE, &line);
        }
        b.close();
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

/// The same head and filters on each of Work's addresses; lists wait for their answers.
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
    let mut parts = List::with_capacity(5);
    for (count, word) in [
        (placed.in_flight.len(), Word::WorkFlightCount),
        (placed.drafts.len(), if placed.drafts.len() == 1 { Word::WorkDraftCount } else { Word::WorkDraftsCount }),
        (placed.landed.len(), Word::WorkLandedCount),
    ] {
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
            parts.push(words.say(Word::GoalsWaySeparator, &[])).expect("three heading parts and separators");
        }
        parts.push(words.say(word, &[Hole::Name(number)])).expect("three heading parts and separators");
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
    let shown = work::shown(&counts, work::overrides(root, project));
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
            shown.drafts,
            Some(counts.drafts),
            Word::WorkDraftsFilter,
            Word::DraftsChats,
            Address::Work { project, filter: WorkFilter::Drafts },
            current == &(Address::Work { project, filter: WorkFilter::Drafts }),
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
            crate::shared::attention::reason(attention, words, times)
        }
        None => None,
    };
    let why = reason.as_deref();
    match card.item {
        Item::Milestone(_) => milestone::card(b, root, words, bindings, times, card, why),
        Item::Goal(task) => goal(b, root, words, bindings, project, task, why),
        Item::Change(task) => change(b, root, words, bindings, task, why),
        Item::Chat(task) => live_chat(b, root, words, bindings, task, why),
        Item::Draft(task) => draft(b, root, words, bindings, times, task),
        Item::Landed(index) => landed_draft(b, root, words, bindings, times, project, index),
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
    for line in live.rows.iter().chain(page.ended()) {
        if line.chip.task != task {
            continue;
        }
        let mut parts = List::with_capacity(2);
        if let Some(way) = goal_way(root, project, line.label, words) {
            parts.push(FromPart::Plain(way)).expect("way and budget");
        }
        let numbers = line.budget.numbers;
        if numbers.budget > 0 {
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

fn draft(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, times: &mut Times, task: u64) {
    let Some(page) = root.pages().chats() else { return };
    let Some(line) = chat_line(root, task) else { return };
    let title = crate::common::chat::row_title(line.chip.title.bytes());
    from(b, words, Word::WorkDraftTag, look::WORK_PERSON);
    if let Some(document) = page.documents.get(&task) {
        let name = words.say(
            Word::WorkDraftName,
            &[Hole::Name(temper_client_domain::pages::chat::document::slug(document.bytes()))],
        );
        b.text(Run::Plain, &name);
    }
    separated(b, words, &words.say(Word::WorkAChatWithYou, &[]));
    separated(b, words, &times.say(words, TimeForm::Clock, line.last_activity));
    b.close();
    text(b, Role::Paragraph, look::WORK_QUOTE, &title);
    link(b, words, bindings, &words.say(Word::WorkOpenDraft, &[]), Address::Chat { task });
    b.close();
}
fn landed_draft(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    project: u32,
    index: u32,
) {
    let Some(page) = root.pages().drafts() else { return };
    let temper_client_domain::pages::drafts::State::Shown(panel) = page.state() else { return };
    let Some(row) = panel.drafts.get(index) else { return };
    let file = temper_client_domain::pages::goal::file_of(&row.path);
    let dir = row.path.strip_suffix(file).expect("file is the last segment");
    let dir = if dir.is_empty() { crate::accounts::words::join(&[&row.name, b"/"]) } else { dir.into() };
    b.open(Role::Paragraph);
    b.style(look::WORK_FROM);
    text(b, Role::Text, look::WORK_PERSON, &words.say(Word::WorkDraftTag, &[]));
    separated(b, words, file);
    separated(b, words, &words.say(Word::WorkLandedIn, &[Hole::Name(dir)]));
    separated(
        b,
        words,
        &words.say(Word::WorkReadySince, &[Hole::Name(times.say(words, TimeForm::Clock, Wall::from_nanos(row.at)))]),
    );
    b.close();
    if !row.title.is_empty() {
        text(b, Role::Paragraph, look::WORK_QUOTE, &crate::common::chat::row_title(&row.title));
    }
    let Some(me) = root.pages().me(root.client()) else { return };
    let ways = super::goals::ways(me, project, words);
    if ways.is_empty() {
        return;
    }
    let configured = root.forge().ways(project);
    let mut recommended = None;
    for way in &ways {
        if let Some(configured) = configured
            && configured.way == way.number
        {
            recommended = Some(way);
        }
    }
    let draft = work::LandedDraft::row(row);
    b.open(Role::Slot);
    b.style(look::WORK_CHOICES);
    match recommended {
        Some(way) => {
            let label = words.say(Word::WorkStartWay, &[Hole::Name(way.name.clone())]);
            let project = super::project_name(Some(me), project)
                .unwrap_or(words.say(Word::Project, &[Hole::Number(u64::from(project))]));
            let small = words.say(Word::WorkProjectWay, &[Hole::Name(project)]);
            match words.shell {
                Shell::Browser => draft_choice(b, bindings, &label, Some(&small), draft.clone(), true, true),
                Shell::Terminal => {
                    draft_choice(b, bindings, &label, None, draft.clone(), true, true);
                    text(b, Role::Text, look::WORK_WAY, &small);
                }
            }
            draft_choice(b, bindings, &words.say(Word::WorkAnotherWay, &[]), None, draft, false, false);
        }
        None => draft_choice(b, bindings, &words.say(Word::WorkStartGoal, &[]), None, draft, false, true),
    }
    b.close();
}
fn draft_choice(
    b: &mut Builder,
    bindings: &mut Bindings,
    label: &[u8],
    small: Option<&[u8]>,
    draft: work::LandedDraft,
    start: bool,
    recommended: bool,
) {
    b.open(Role::Button);
    b.style(look::WORK_CHOICE);
    if recommended {
        b.style(look::WORK_RECOMMENDED);
    }
    b.name(label);
    b.bind(bindings.insert(Act::OpenLanded { draft, start }));
    if let Some(small) = small {
        text(b, Role::Text, look::WORK_WAY, small);
    }
    b.close();
}
pub(super) fn chat_line(root: &Domain, task: u64) -> Option<&c::TaskLine> {
    let chats = root.pages().chats()?;
    if let Some(live) = chats.live(root.client()) {
        for line in &live.rows {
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
        match &page.ended {
            c::EndedGroup::Rows { rows, .. } => {
                for line in rows {
                    if line.chip.task == task {
                        return Some(line);
                    }
                }
            }
            c::EndedGroup::None => {}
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
fn landed(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, times: &mut Times, row: &Landed) {
    let Some(panel) = panel(root) else { return };
    for change in &panel.landed_default {
        if change.task != row.change {
            continue;
        }
        let when = times.say(words, TimeForm::Clock, row.at);
        let origin = match root.pages().changes() {
            Some(page) => page.from(row.change),
            None => None,
        };
        let (task, title) = match row.item {
            Item::Goal(goal) => {
                let title = match origin {
                    Some(temper_client_domain::pages::changes::From::Goal(title)) => title,
                    Some(temper_client_domain::pages::changes::From::Chat(_)) | None => change.title.as_ref(),
                };
                (goal, title)
            }
            Item::Change(task) => (task, change.title.as_ref()),
            Item::Milestone(_) | Item::Chat(_) | Item::Draft(_) | Item::Landed(_) => {
                unreachable!("landed rows are goals or changes")
            }
        };
        let commit = crate::public::short(&row.commit);
        let status = match origin {
            Some(temper_client_domain::pages::changes::From::Chat(_)) if row.item == Item::Change(row.change) => {
                crate::accounts::words::join(&[
                    &words.say(Word::WorkAChatWithYou, &[]),
                    &words.say(Word::ToolSeparator, &[]),
                    &commit,
                ])
            }
            Some(
                temper_client_domain::pages::changes::From::Chat(_)
                | temper_client_domain::pages::changes::From::Goal(_),
            )
            | None => commit.as_slice().into(),
        };
        let byline = milestone::byline(words, row);
        work_row(b, words, bindings, task, &when, title, &status, byline.as_deref(), look::WORK_ROW);
        return;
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
