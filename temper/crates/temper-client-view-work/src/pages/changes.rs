//! A project's queues and recent landings (temper/docs/design/client/forge/pages.md, Changes).
use super::work::{self, flight, last_day, piece};
use crate::{
    bindings::Bindings,
    look,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{List, Wall};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address, Domain, GoalsFilter, WaitsFilter,
    pages::{
        changes::{State, Ways},
        work::recent,
    },
};
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub struct LinePart {
    pub words: Box<[u8]>,
    pub red: bool,
}
pub(super) fn queued(panel: &w::ChangesPanel) -> u64 {
    let mut count = u64::from(panel.more);
    for queue in &panel.queues {
        count = count.checked_add(u64::from(queue.changes.len())).expect("wire rows fit");
        count = count.checked_add(u64::from(queue.in_flight.is_some())).expect("wire rows fit");
    }
    count
}
/// The one branch name among queues with rows, or the landing when none has rows.
fn branch_named(panel: &w::ChangesPanel) -> Option<&[u8]> {
    let mut name = None;
    for queue in &panel.queues {
        if !queue.changes.is_empty() || queue.in_flight.is_some() {
            if let Some(previous) = name
                && previous != &queue.branch
            {
                return None;
            }
            name = Some(&queue.branch);
        }
    }
    let name = name.unwrap_or(&panel.landing);
    if name.is_empty() { None } else { Some(name) }
}
/// The landing line's facts (temper/docs/design/client/forge/pages.md, Changes).
#[derive(Debug)]
pub struct LandingFacts<'a> {
    pub queued: u64,
    pub last: Option<Wall>,
    pub branch: Option<&'a [u8]>,
    pub red: &'a [&'a [u8]],
}
impl<'a> LandingFacts<'a> {
    #[must_use]
    pub fn panel(panel: &'a w::ChangesPanel, red: &'a [&'a [u8]]) -> Self {
        Self {
            queued: queued(panel),
            last: match panel.landed_default.get(0) {
                Some(last) => Some(Wall::from_nanos(last.at)),
                None => None,
            },
            branch: branch_named(panel),
            red,
        }
    }
}
/// The landing's line for Home and Goals, with each signal part marked.
pub fn landing_line(facts: &LandingFacts<'_>, words: &Words, times: &mut Times) -> Box<[LinePart]> {
    landing_line_at(facts, words, times, false)
}

pub(crate) fn home_landing_line(facts: &LandingFacts<'_>, words: &Words, times: &mut Times) -> Box<[LinePart]> {
    landing_line_at(facts, words, times, true)
}

fn landing_ago(words: &Words, times: &mut Times, last: Wall, home: bool) -> Box<[u8]> {
    let elapsed = times.now.as_nanos().saturating_sub(last.as_nanos());
    if home && (60_000_000_000..120_000_000_000).contains(&elapsed) {
        words.say(Word::TimeAgo, &[Hole::Name(times.say(words, TimeForm::Looked, last))])
    } else {
        times.say(words, TimeForm::Ago, last)
    }
}

fn landing_line_at(facts: &LandingFacts<'_>, words: &Words, times: &mut Times, home: bool) -> Box<[LinePart]> {
    let mut parts = List::uncapped();
    let branch = match facts.branch {
        Some(branch) => branch.into(),
        None => words.say(Word::ChangesLanding, &[]),
    };
    if facts.queued > 0 {
        parts
            .push(LinePart { words: words.say(Word::ChangesQueued, &[Hole::Number(facts.queued)]), red: false })
            .expect("line fits");
        if let Some(last) = facts.last {
            parts
                .push(LinePart {
                    words: words.say(Word::ChangesLast, &[Hole::Name(landing_ago(words, times, last, home))]),
                    red: false,
                })
                .expect("line fits");
        }
    } else if let Some(last) = facts.last {
        parts
            .push(LinePart {
                words: words
                    .say(Word::ChangesMoved, &[Hole::Name(branch), Hole::Name(landing_ago(words, times, last, home))]),
                red: false,
            })
            .expect("line fits");
        parts.push(LinePart { words: words.say(Word::ChangesNothingQueued, &[]), red: false }).expect("line fits");
    } else {
        parts.push(LinePart { words: words.say(Word::ChangesNothingLanded, &[]), red: false }).expect("line fits");
    }
    for branch in facts.red {
        let branch = if branch.is_empty() { words.say(Word::ChangesLanding, &[]) } else { (*branch).into() };
        parts
            .push(LinePart { words: words.say(Word::ChangesRed, &[Hole::Name(branch)]), red: true })
            .expect("line fits");
    }
    parts.into_boxed()
}
pub(crate) fn landing_parts(b: &mut Builder, parts: &[LinePart], words: &Words) {
    for (index, part) in parts.iter().enumerate() {
        b.open(Role::Text);
        if part.red {
            b.style(look::CHANGES_RED);
        }
        if index > 0 {
            b.run(Run::Plain, &words.say(Word::ToolSeparator, &[]));
        }
        b.run(Run::Plain, &part.words);
        b.close();
    }
}
pub(crate) fn count_named(count: u64, words: &Words) -> Box<[u8]> {
    let word = match count {
        2 => Word::ChangesTwo,
        3 => Word::ChangesThree,
        4 => Word::ChangesFour,
        5 => Word::ChangesFive,
        6 => Word::ChangesSix,
        7 => Word::ChangesSeven,
        8 => Word::ChangesEight,
        9 => Word::ChangesNine,
        0 | 1 | 10..=u64::MAX => return skein_lib::Decimal::of(count).as_bytes().into(),
    };
    words.say(word, &[])
}
pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, times: &mut Times) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::WORK_HISTORY);
    b.style(look::CHANGES);
    let page = root.pages().changes();
    let (state, refusal) = match page {
        Some(page) => (Some(page.state()), page.too_large(root.client())),
        None => (None, None),
    };
    let shown = if let Some(State::Shown(panel)) = state
        && refusal.is_none()
        && let Some(ways) = Ways::read(root, project)
    {
        Some((panel.as_ref(), ways, Counts::of(panel)))
    } else {
        None
    };
    b.open(Role::Slot);
    b.style(look::WORK_INTRO);
    top(b, root, words, bindings, project);
    if let Some((panel, _, counts)) = &shown {
        let title = if counts.total == 0 {
            words.say(Word::ChangesNothingOnWay, &[])
        } else {
            words.say(Word::ChangesOnWay, &[Hole::Number(counts.total)])
        };
        work::text(b, Role::Heading { level: 1 }, look::WORK_HEADLINE, &title);
        facts(b, words, times, panel);
    } else {
        work::held_heading(b, words, 1, look::WORK_HEADLINE);
    }
    b.close();
    if let Some(refused) = refusal {
        crate::common::too_large::part(b, words, &words.say(Word::Changes, &[]), refused);
    } else if let Some(State::Ended) = state {
        b.open(Role::Paragraph);
        words.resource_text(b, temper_client_domain::forge::words::ResourceWord::Shown, &[]);
        b.close();
    } else if let Some((panel, ways, counts)) = shown {
        let mut rows = Rows { words, bindings, times, ways };
        if counts.total > 0 {
            rows.queues(b, panel, &counts);
        }
        landings(b, words, bindings, times, panel);
    }
    b.close();
}

fn top(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32) {
    b.open(Role::Slot);
    b.style(look::PIECE_TOP);
    let name = work::project_name(words, root.pages().me(root.client()), project);
    let kicker = words.say(Word::ChangesKicker, &[Hole::Name(name)]);
    work::text(b, Role::Paragraph, look::WORK_KICKER, &kicker);
    b.open(Role::Navigation);
    b.name(&words.say(Word::ChangesOtherLists, &[]));
    b.style(look::PIECE_ACTS);
    for (word, address) in [
        (Word::Goals, Address::Goals { project, filter: GoalsFilter::All }),
        (Word::WaitsPage, Address::Waits { project, filter: WaitsFilter::ALL }),
    ] {
        work::link(b, words, bindings, &words.say(word, &[]), address);
        b.close();
    }
    b.close();
    b.close();
}

fn landing_branch(panel: &w::ChangesPanel, words: &Words) -> Box<[u8]> {
    if panel.landing.is_empty() { words.say(Word::ChangesLanding, &[]) } else { panel.landing.clone() }
}

fn facts(b: &mut Builder, words: &Words, times: &mut Times, panel: &w::ChangesPanel) {
    b.open(Role::Paragraph);
    b.style(look::PIECE_FACTS);
    let when = match panel.landed_default.get(0) {
        Some(last) => words.say(
            Word::ChangesMoved,
            &[
                Hole::Name(landing_branch(panel, words)),
                Hole::Name(times.say(words, TimeForm::Ago, Wall::from_nanos(last.at))),
            ],
        ),
        None => words.say(Word::ChangesNothingLanded, &[]),
    };
    piece::styled_fact(b, Run::Plain, &when, None);
    for queue in &panel.queues {
        if queue.red && !goal_branch(queue) {
            piece::separator(b);
            let red = words.say(Word::ChangesRed, &[Hole::Name(queue.branch.clone())]);
            piece::styled_fact(b, Run::Plain, &red, Some(look::FLIGHT_SIGNAL));
        }
    }
    if let Some(line) = temper_client_domain::forge::words::catching_up(panel.catching_up.as_ref()) {
        piece::separator(b);
        piece::styled_fact(b, Run::Plain, &line, None);
    }
    b.close();
}

struct Counts {
    total: u64,
    more: u64,
}

impl Counts {
    fn of(panel: &w::ChangesPanel) -> Self {
        let mut total = queued(panel);
        let mut more = u64::from(panel.more);
        for queue in &panel.queues {
            if let Some(landing) = &queue.in_flight {
                let batch = u32::from(landing.members.saturating_sub(1));
                let named = queue.batch.len();
                total = total.checked_add(u64::from(batch.max(named))).expect("wire counts fit");
                more = more.checked_add(u64::from(batch.saturating_sub(named))).expect("wire counts fit");
            }
        }
        Self { total, more }
    }
}

fn goal_branch(queue: &w::ChangesQueue) -> bool {
    if queue.home {
        return false;
    }
    if let Some(flight) = &queue.in_flight
        && flight.goal.is_some()
    {
        return true;
    }
    for change in queue.batch.iter().chain(&queue.changes) {
        if change.goal.is_some() {
            return true;
        }
    }
    false
}

struct Rows<'a> {
    words: &'a Words,
    bindings: &'a mut Bindings,
    times: &'a mut Times,
    ways: Ways<'a>,
}

struct Row<'a> {
    task: u64,
    title: &'a [u8],
    goal: Option<&'a w::ChangeFrom>,
    milestone: Option<&'a w::ChangeFrom>,
    status: Status,
    since: u64,
}

impl<'a> Row<'a> {
    fn change(change: &'a w::ChangesQueued, status: Status, since: u64) -> Self {
        Self {
            task: change.task,
            title: &change.title,
            goal: change.goal.as_ref(),
            milestone: change.milestone.as_ref(),
            status,
            since,
        }
    }
}

#[derive(Clone, Copy)]
enum Status {
    Checking,
    Landing,
    Waiting,
    Preparing,
    Searching,
    Held,
    Leaving,
}

impl Status {
    const fn of(step: &w::LandingStep) -> Self {
        match step {
            w::LandingStep::Proving | w::LandingStep::Judging => Self::Checking,
            w::LandingStep::Proved
            | w::LandingStep::Turn
            | w::LandingStep::Recording
            | w::LandingStep::Telling
            | w::LandingStep::Landed => Self::Landing,
            w::LandingStep::Waiting | w::LandingStep::Preparing => Self::Preparing,
            w::LandingStep::Probing | w::LandingStep::ProbingByTest => Self::Searching,
            w::LandingStep::Held => Self::Held,
            w::LandingStep::Leaving | w::LandingStep::Cancelled => Self::Leaving,
        }
    }

    fn draw(self, b: &mut Builder, words: &Words, branch: &[u8]) {
        let (word, hint, style) = match self {
            Self::Checking => (Word::ChangesChecking, Word::ChangesCheckingHint, Some(look::FLIGHT_GOOD)),
            Self::Landing => (Word::ChangesLandingState, Word::ChangesLandingHint, Some(look::FLIGHT_GOOD)),
            Self::Waiting => (Word::ChangesWaiting, Word::ChangesWaitingHint, None),
            Self::Preparing => (Word::ChangesPreparing, Word::ChangesPreparingHint, None),
            Self::Searching => (Word::ChangesSearching, Word::ChangesSearchingHint, None),
            Self::Held => (Word::ChangesHeld, Word::ChangesHeldHint, Some(look::FLIGHT_SIGNAL)),
            Self::Leaving => (Word::ChangesLeaving, Word::ChangesLeavingHint, None),
        };
        b.open(Role::Text);
        b.style(look::FLIGHT_STATE);
        if let Some(style) = style {
            b.style(style);
        }
        let explanation = if let Self::Checking = self {
            words.say(hint, &[Hole::Name(branch.into())])
        } else {
            words.say(hint, &[])
        };
        b.hint(&explanation);
        b.run(Run::Plain, &words.say(word, &[]));
        b.close();
    }
}

impl Rows<'_> {
    fn queues(&mut self, b: &mut Builder, panel: &w::ChangesPanel, counts: &Counts) {
        let name = self.words.say(Word::ChangesQueueSection, &[Hole::Number(counts.total)]);
        work::section(b, self.words, &name, None, Some(Word::ChangesLandingOrder));
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        b.style(look::WORK_ENDED_ROWS);
        for home in [true, false] {
            for queue in &panel.queues {
                if queue.home == home {
                    self.queue(b, queue);
                }
            }
        }
        b.close();
        if counts.more > 0 {
            let line = self.words.say(Word::ChangesMore, &[Hole::Number(counts.more)]);
            work::text(b, Role::Paragraph, look::WORK_DAY_FOLD, &line);
        }
        b.close();
    }

    fn queue(&mut self, b: &mut Builder, queue: &w::ChangesQueue) {
        let goal = goal_branch(queue);
        let branch = if goal { self.words.say(Word::ChangesGoalBranch, &[]) } else { queue.branch.clone() };
        if let Some(landing) = &queue.in_flight {
            let status = Status::of(&landing.step);
            let row = Row {
                task: landing.member,
                title: &landing.title,
                goal: landing.goal.as_ref(),
                milestone: landing.milestone.as_ref(),
                status,
                since: flight_since(landing.since, landing.ready_since),
            };
            self.row(b, &row, queue.home, goal, &branch);
            for change in &queue.batch {
                let row = Row::change(change, status, flight_since(landing.since, change.ready_since));
                self.row(b, &row, queue.home, goal, &branch);
            }
        }
        for (index, change) in queue.changes.iter().enumerate() {
            let row = if queue.way == w::Way::Queue && index == 0 {
                Row::change(change, Status::Checking, change.checks_since.unwrap_or(change.ready_since))
            } else {
                Row::change(change, Status::Waiting, change.ready_since)
            };
            self.row(b, &row, queue.home, goal, &branch);
        }
    }

    fn row(&mut self, b: &mut Builder, row: &Row<'_>, home: bool, goal_branch: bool, branch: &[u8]) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_LINE);
        if let Some(way) = self.way(row, home, goal_branch)
            && let Some(place) = self.ways.place(way)
        {
            flight::way_tag(b, way, place);
        }
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        work::link(b, self.words, self.bindings, row.title, flight::piece_address(self.words.shell, row.task));
        b.style(look::FLIGHT_LINK);
        b.hint(row.title);
        b.close();
        if goal_branch && let Some(goal) = row.goal {
            last_day::inside(b, self.words, &goal.title);
        }
        b.close();
        let age = self.times.say(self.words, TimeForm::ShortSpan, Wall::from_nanos(row.since));
        let age = if age.is_empty() { self.words.say(Word::ChangesNow, &[]) } else { age };
        flight::count_cell(b, &age);
        row.status.draw(b, self.words, branch);
        b.close();
    }

    fn way(&self, row: &Row<'_>, home: bool, goal_branch: bool) -> Option<&[u8]> {
        if let Some(way) = self.ways.way(row.task) {
            return Some(way);
        }
        let goal = row.goal?;
        if goal_branch {
            return Some(b"change");
        }
        if home {
            if let Some(way) = self.ways.way(goal.task) {
                return Some(way);
            }
            return self.ways.way(row.milestone?.task);
        }
        None
    }
}

const fn flight_since(since: u64, ready_since: u64) -> u64 {
    if since == 0 { ready_since } else { since }
}

fn landings(b: &mut Builder, words: &Words, bindings: &mut Bindings, times: &mut Times, panel: &w::ChangesPanel) {
    let clock = recent::Clock::new(times.now, words.zone_minutes);
    times.next = [times.next, clock.next_hour()].into_iter().flatten().min();
    let landed = recent::select(&panel.landed_default, &clock);
    if !landed.rows.is_empty() {
        let byline = words.say(Word::ChangesIntoBranch, &[Hole::Name(landing_branch(panel, words))]);
        last_day::draw(b, words, bindings, last_day::Head::Byline(&byline), times, &landed);
    }
    let mut inside = List::with_capacity(panel.landed.len());
    for row in &panel.landed {
        if !row.default_branch && clock.hour(Wall::from_nanos(row.at)).is_some() {
            inside.push(row).expect("the goal landings are a subset");
        }
    }
    last_day::draw_inside(b, words, bindings, times, inside.as_slice());
}
