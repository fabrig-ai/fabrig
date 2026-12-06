//! Work, Dashboard sections and the Goals heading (temper/docs/design/client/pages/work.md, 1).
pub(super) mod flight;
pub(super) mod last_day;
pub mod piece;
pub(super) use flight::Rows;

use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::List;
use skein_ui::{Builder, Role, Run, State as LookState, Style, phrases::Hole};
use temper_client_domain::{
    Address, ChatsFilter, Domain, GoalsFilter, WaitsFilter,
    pages::{
        Act,
        changes::State,
        work::{self, Work, recent},
    },
};
use temper_client_protocol_wire::v1 as w;

/// Work uses the same complete In flight list as Dashboard, followed by the ended index.
pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, times: &mut Times) {
    let flight = work::flight(root, project);
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::WORK_HISTORY);
    b.open(Role::Slot);
    b.style(look::WORK_INTRO);
    text(b, Role::Paragraph, look::WORK_KICKER, &project_label(words, root.pages().me(root.client()), project));
    if let Some(flight) = &flight
        && flight.usable
    {
        let count = Hole::Number(u64::from(flight.pieces.len()));
        text(b, Role::Heading { level: 1 }, look::WORK_HEADLINE, &words.say(Word::WorkInFlight, &[count]));
    } else {
        held_heading(b, words, 1, look::WORK_HEADLINE);
    }
    b.close();
    if let Some(changes) = root.pages().changes()
        && let Some(refused) = changes.too_large(root.client())
    {
        crate::common::too_large::part(b, words, &words.say(Word::Changes, &[]), refused);
    }
    let mut rows = Rows { root, words, bindings, times, project };
    rows.in_flight(b, flight.as_ref());
    if let Some(history) = work::history(root, project)
        && (!history.pieces.is_empty() || history.more)
    {
        section(b, words, &words.say(Word::WorkEndedSection, &[]), None, Some(Word::WorkNewestFirst));
        rows.ended(b, history.pieces.as_slice());
        if history.more {
            b.open(Role::Button);
            b.style(look::GOALS_MORE);
            b.name(&words.say(Word::WorkShowMore, &[]));
            b.bind(rows.bindings.insert(Act::MoreEndedWork { project }));
            if history.reading {
                b.state(LookState::Disabled);
            }
            b.close();
        }
        b.close();
    }
    b.close();
}

impl Rows<'_> {
    /// Draw Dashboard sections once their inputs and the preceding section's inputs have answered.
    pub(in crate::pages) fn sections(
        &mut self,
        b: &mut Builder,
        flight: Option<&work::Flight>,
        landed: Option<&recent::Landings<'_>>,
    ) {
        self.in_flight(b, flight);
        if flight.is_some()
            && let Some(landed) = landed
            && !landed.rows.is_empty()
        {
            last_day::draw(b, self.words, self.bindings, last_day::Head::Link(self.project), self.times, landed);
        }
    }

    fn in_flight(&mut self, b: &mut Builder, flight: Option<&work::Flight>) {
        if let Some(flight) = flight
            && !flight.pieces.is_empty()
        {
            let name = self.words.say(Word::WorkFlightSection, &[Hole::Number(u64::from(flight.pieces.len()))]);
            section(b, self.words, &name, None, Some(Word::WorkNewest));
            flight_refusals(b, self.root, self.words, self.project);
            self.draw(b, flight.pieces.as_slice());
            b.close();
        } else {
            flight_refusals(b, self.root, self.words, self.project);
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

/// Goals keeps the count heading, landing line and filters.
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
    b.open(Role::Slot);
    b.style(look::WORK_INTRO);
    text(b, Role::Paragraph, look::WORK_KICKER, &project_label(words, root.pages().me(root.client()), project));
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
    } else if let Some(changes) = root.pages().changes()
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
    count_heading(placed.in_flight.len(), placed.landed.len(), words)
}

fn count_heading(flight: u32, landed: u32, words: &Words) -> Box<[u8]> {
    let mut parts = List::with_capacity(3);
    for (count, word) in [(flight, Word::WorkFlightCount), (landed, Word::WorkLandedCount)] {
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
    chip(b, bindings, &words.say(Word::GoalsAll, &[]), Act::OpenDashboard { project }, false);
    for (show, count, word, unknown, address, active) in [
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
    chip(b, bindings, label, Act::Go { address }, current);
}

fn chip(b: &mut Builder, bindings: &mut Bindings, label: &[u8], act: Act, current: bool) {
    crate::bindings::link(b, label, bindings.insert(act));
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

fn project_label(words: &Words, me: Option<&jig_client::contract::Me>, project: u32) -> Box<[u8]> {
    words.say(Word::WorkKicker, &[Hole::Name(project_name(words, me, project))])
}

pub(super) fn project_name(words: &Words, me: Option<&jig_client::contract::Me>, project: u32) -> Box<[u8]> {
    match super::project_name(me, project) {
        Some(name) => name,
        None => words.say(Word::Project, &[Hole::Number(u64::from(project))]),
    }
}

// Without a byline, the caller closes the head after any right-side link.
pub(super) fn section(b: &mut Builder, words: &Words, title: &[u8], label: Option<&[u8]>, quiet: Option<Word>) {
    b.open(Role::Region);
    b.name(label.unwrap_or(title));
    b.style(look::WORK_SECTION);
    b.open(Role::Slot);
    b.style(look::WORK_SECTION_HEAD);
    text(b, Role::Heading { level: 2 }, look::GOALS_SECTION_TITLE, title);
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
pub(super) fn text(b: &mut Builder, role: Role, style: Style, value: &[u8]) {
    b.open(role);
    b.style(style);
    b.name(value);
    b.text(Run::Plain, value);
    b.close();
}
pub(super) fn link(b: &mut Builder, _words: &Words, bindings: &mut Bindings, label: &[u8], address: Address) {
    crate::bindings::link(b, label, bindings.insert(Act::Go { address }));
    b.text(Run::Plain, label);
}
