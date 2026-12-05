//! Work's head, filters and lines (temper/docs/design/client/pages/work.md, 1).
mod flight;
mod last_day;
pub(super) use flight::Rows;

use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::List;
use skein_ui::{Builder, Role, Run, Style, phrases::Hole};
use temper_client_domain::{
    Address, ChatsFilter, Domain, GoalsFilter, WaitsFilter, WorkFilter,
    pages::{
        Act,
        changes::State,
        work::{
            self, Work,
            recent::{self, Input},
        },
    },
};
use temper_client_protocol_wire::v1 as w;

pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, times: &mut Times) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    let flight = work::flight(root, project);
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
    let pieces = match &flight {
        Some(flight) => Some(&flight.pieces),
        None => None,
    };
    work_intro(b, root, words, project, times, pieces, landed_count);
    Rows { root, words, bindings, times, project }.sections(b, flight.as_ref(), landed.as_ref(), Some(&clock));
    b.close();
}

impl Rows<'_> {
    /// Both pages draw the same sections once their inputs and the preceding section's inputs have answered.
    pub(in crate::pages) fn sections(
        &mut self,
        b: &mut Builder,
        flight: Option<&work::Flight>,
        landed: Option<&recent::Landings<'_>>,
        chart: Option<&recent::Clock>,
    ) {
        if let Some(flight) = flight
            && !flight.pieces.is_empty()
        {
            section(b, self.words, Word::WorkFlightSection, flight.pieces.len(), Some(Word::WorkNewest));
            flight_refusals(b, self.root, self.words, self.project);
            self.draw(b, flight.pieces.as_slice());
            b.close();
        } else {
            flight_refusals(b, self.root, self.words, self.project);
        }
        if flight.is_some()
            && let Some(landed) = landed
            && !landed.rows.is_empty()
        {
            last_day::draw(b, self.words, self.bindings, self.project, self.times, chart, landed);
        }
    }
}

fn flight_refusals(b: &mut Builder, root: &Domain, words: &Words, project: u32) {
    for (subject, refusal) in
        [Word::RailWork, Word::SettingsWays, Word::NeedsYou].into_iter().zip(work::flight_refusals(root, project))
    {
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
    flight: Option<&List<work::Piece>>,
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
