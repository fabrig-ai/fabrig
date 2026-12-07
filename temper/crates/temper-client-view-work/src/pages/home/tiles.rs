//! Dashboard's tiles (temper/docs/design/client/pages/home.md, 1.1, Its tiles).
use super::{Bindings, Shell, TimeForm, Times, Word, Words, look};
use crate::accounts::words::join;
use alloc::boxed::Box;
use jig_client::contract::Budgets;
use skein_lib::{Decimal, List, Wall, bytes::copy_of};
use skein_ui::{Builder, Fraction, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address,
    address::TasksView,
    pages::{
        Act,
        home::{
            Facts, Status,
            dashboard::{Landed, LandingActivity, LandingQueue, Running, Tiles, WorkTile},
        },
        work::WorkState,
    },
};
use temper_client_protocol_wire::v1::LandingStep;

#[expect(clippy::too_many_arguments, reason = "the tiles read their own counts and the live budgets switch")]
pub(super) fn draw(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    home: &Facts,
    facts: Tiles,
    times: &mut Times,
    budgets: Budgets,
) {
    b.open(Role::Slot);
    b.style(look::HOME_TILES);

    work(b, w, bindings, project, facts.work, budgets);
    tasks(b, w, bindings, project, facts.running, facts.running_too_large, budgets);

    let status_too_large = match &home.status {
        Status::TooLarge(refused) => Some(*refused),
        Status::Unknown | Status::Shown(_) => None,
    };
    let queue_refused = home.landing_queue.as_ref().err().copied().or(status_too_large);
    let mut queue = Tile::new(w, Word::HomeLandingQueue, Some(Address::Changes { project }));
    if queue_refused.is_none() {
        if let Ok(Some(counts)) = &home.landing_queue {
            landing_queue(&mut queue, w, counts, times);
        }
        if let Status::Shown(status) = &home.status {
            let branch =
                if status.branch.is_empty() { w.say(Word::ChangesLanding, &[]) } else { status.branch.clone() };
            let clip = status.branch.len() > b"main".len();
            if status.red {
                queue.add(w.say(Word::ChangesRed, &[Hole::Name(branch)]), LineLook::Branch { red: true, clip });
            } else if let Some(at) = status.last_main {
                let span = times.say(w, TimeForm::ShortSpan, Wall::from_nanos(at));
                let words = if span.is_empty() {
                    w.say(Word::HomeTileMovedNow, &[Hole::Name(branch)])
                } else {
                    w.say(Word::HomeTileMoved, &[Hole::Name(branch), Hole::Name(span)])
                };
                queue.add(words, LineLook::Branch { red: false, clip });
            } else {
                queue.add(w.say(Word::ChangesNothingLanded, &[]), LineLook::Branch { red: false, clip: false });
            }
        }
    }
    queue.draw(b, w, bindings, queue_refused);

    let mut tile = Tile::new(w, Word::HomeLandedLast24Hours, Some(Address::Changes { project }));
    if let Some(landed) = facts.landed {
        tile.number(u64::from(landed.count));
        if let Some(read) = &landed.read {
            tile.add(w.say(Word::HomeTileSinceRead, &[Hole::Number(u64::from(read.since))]), LineLook::Caption);
        } else if w.shell == Shell::Browser {
            tile.add(Box::default(), LineLook::Caption);
        }
        times.next = [times.next, landed.next_hour].into_iter().flatten().min();
        if w.shell == Shell::Browser {
            tile.hours = Some(landed);
        }
    }
    tile.draw(b, w, bindings, status_too_large);
    b.close();
}

fn work(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    counts: Result<Option<WorkTile>, jig_client::TooLarge>,
    budgets: Budgets,
) {
    let mut tile = Tile::new(w, Word::RailWork, Some(Address::WorkOverview { project }));
    let refused = match counts {
        Ok(Some(counts)) => {
            tile.number(u64::from(counts.count));
            tile.work_signal = counts.signal;
            for row in &counts.rows {
                let (name, hint) = work_words(row.state, budgets);
                tile.add(
                    w.say(
                        Word::HomeTileNamedCount,
                        &[Hole::Name(w.say(name, &[])), Hole::Number(u64::from(row.count))],
                    ),
                    LineLook::Work {
                        title: hint,
                        style: work_look(row.state),
                        faded: row.count == 0,
                        wide_only: row.wide_only,
                    },
                );
            }
            if counts.wide_other > 0 {
                tile.add(w.say(Word::HomeTileOther, &[Hole::Number(u64::from(counts.wide_other))]), LineLook::WideOnly);
            }
            if w.shell == Shell::Browser && counts.narrow_other > 0 {
                tile.add(
                    w.say(Word::HomeTileOther, &[Hole::Number(u64::from(counts.narrow_other))]),
                    LineLook::NarrowOnly,
                );
            }
            if let Some(reds) = counts.reds {
                tile.add(
                    w.say(
                        Word::HomeTileNamedCount,
                        &[Hole::Name(w.say(Word::HomeWorkRedOnMain, &[])), Hole::Number(u64::from(reds.count))],
                    ),
                    LineLook::Work {
                        title: Word::HomeWorkRedOnMainTitle,
                        style: look::HOME_TILE_WORK_REPAIRING,
                        faded: reds.count == 0,
                        wide_only: reds.wide_only,
                    },
                );
            }
            None
        }
        Ok(None) => None,
        Err(refused) => Some(refused),
    };
    tile.draw(b, w, bindings, refused);
}

pub(in crate::pages) fn work_words(state: WorkState, budgets: Budgets) -> (Word, Word) {
    match state {
        WorkState::NeedsYou if budgets == Budgets::Off => {
            (Word::HomeWorkNeedsYou, Word::HomeWorkNeedsYouTitleWithoutFunds)
        }
        WorkState::NeedsYou => (Word::HomeWorkNeedsYou, Word::HomeWorkNeedsYouTitle),
        WorkState::Stuck => (Word::HomeWorkStuck, Word::HomeWorkStuckTitle),
        WorkState::Failed => (Word::HomeWorkFailed, Word::HomeWorkFailedTitle),
        WorkState::Repairing => (Word::HomeWorkRepairing, Word::HomeWorkRepairingTitle),
        WorkState::Landing => (Word::HomeWorkLanding, Word::HomeWorkLandingTitle),
        WorkState::Moving => (Word::HomeWorkMoving, Word::HomeWorkMovingTitle),
        WorkState::Waiting => (Word::HomeWorkWaiting, Word::HomeWorkWaitingTitle),
        WorkState::Paused => (Word::HomeWorkPaused, Word::HomeWorkPausedTitle),
    }
}

const fn work_look(state: WorkState) -> skein_ui::Style {
    match state {
        WorkState::NeedsYou | WorkState::Stuck | WorkState::Failed => look::HOME_TILE_WORK_SIGNAL,
        WorkState::Repairing => look::HOME_TILE_WORK_REPAIRING,
        WorkState::Landing => look::HOME_TILE_WORK_LANDING,
        WorkState::Moving => look::HOME_TILE_WORK_MOVING,
        WorkState::Waiting | WorkState::Paused => look::HOME_TILE_WORK_MUTED,
    }
}

fn tasks(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    counts: Option<Running>,
    refused: Option<jig_client::TooLarge>,
    budgets: Budgets,
) {
    let address = Address::Tasks { project, task: None, view: TasksView::all(), raw: false };
    let mut tile = Tile::new(w, Word::HomeTasks, Some(address));
    if refused.is_none()
        && let Some(counts) = counts
    {
        tile.number(counts.count);
        tile.tasks = Some(Tasks::new(w, &counts, budgets));
        for row in counts.names.into_boxed() {
            let name = row.name;
            tile.add(
                w.say(Word::HomeTileNamedCount, &[Hole::Name(name.name), Hole::Number(u64::from(name.count))]),
                LineLook::Name { mark: name.mark, faded: name.count == 0, wide_only: row.wide_only },
            );
        }
        if counts.wide_other > 0 {
            tile.add(w.say(Word::HomeTileOther, &[Hole::Number(counts.wide_other)]), LineLook::WideOnly);
        }
        if w.shell == Shell::Browser && counts.narrow_other > 0 {
            tile.add(w.say(Word::HomeTileOther, &[Hole::Number(counts.narrow_other)]), LineLook::NarrowOnly);
        }
    }
    tile.draw(b, w, bindings, refused);
}

const FOOT_LINES: u32 = 3;

struct Tasks {
    suffix: Box<[u8]>,
    cells: [Option<FootCell>; 6],
    not_running: u64,
}

#[derive(Clone, Copy)]
struct FootCell {
    count: u32,
    word: Word,
    title: Word,
    slot: skein_ui::Style,
}

impl FootCell {
    fn say(self, w: &Words) -> Box<[u8]> {
        w.say(self.word, &[Hole::Number(u64::from(self.count))])
    }
}

impl Tasks {
    fn new(w: &Words, counts: &Running, budgets: Budgets) -> Self {
        let stuck =
            if budgets == Budgets::On { Word::HomeTileStuckTitle } else { Word::HomeTileStuckTitleWithoutBudgets };
        let cells = [
            phase(counts.idle, Word::HomeTileIdle, Word::HomeTileIdleTitle, look::HOME_TILE_TASK_IDLE),
            phase(counts.queued, Word::HomeTileQueued, Word::HomeTileQueuedTitle, look::HOME_TILE_TASK_QUEUED),
            phase(counts.waiting, Word::HomeTileTaskWaiting, Word::HomeTileWaitingTitle, look::HOME_TILE_TASK_WAITING),
            phase(counts.closing, Word::HomeTileClosing, Word::HomeTileClosingTitle, look::HOME_TILE_TASK_CLOSING),
            phase(counts.stuck, Word::HomeTileStuck, stuck, look::HOME_TILE_TASK_STUCK),
            phase(counts.paused, Word::HomeTilePaused, Word::HomeTilePausedTitle, look::HOME_TILE_TASK_PAUSED),
        ];
        let mut not_running = 0_u64;
        for cell in cells.into_iter().flatten() {
            not_running = not_running.checked_add(u64::from(cell.count)).expect("six u32 counts fit u64");
        }
        Self { suffix: w.say(Word::Running, &[]), cells, not_running }
    }

    fn browser_foot(&self, b: &mut Builder, w: &Words) {
        if self.cells.into_iter().flatten().next().is_none() {
            return;
        }
        b.open(Role::Slot);
        b.style(look::HOME_TILE_FOOT);
        b.style(look::HOME_TILE_TASKS_FOOT);
        b.open(Role::Slot);
        b.style(look::HOME_TILE_TASK_PHASES);
        b.style(look::HOME_TILE_WIDE_ONLY);
        for cell in self.cells.into_iter().flatten() {
            let line = LineLook::Phase { slot: cell.slot, faded: cell.count == 0 };
            browser_line(b, &cell.say(w), line, Some(&w.say(cell.title, &[])));
        }
        b.close();
        if self.not_running > 0 {
            let total = w.say(Word::HomeTileNotRunning, &[Hole::Number(self.not_running)]);
            browser_line(b, &total, LineLook::NarrowOnly, None);
        }
        b.close();
    }

    fn terminal_foot(&self, w: &Words) -> List<Box<[u8]>> {
        let [idle, queued, waiting, closing, stuck, paused] = self.cells;
        let mut lines = List::with_capacity(FOOT_LINES);
        for (first, second) in [(queued, idle), (waiting, closing), (paused, stuck)] {
            let line = if let Some(first) = first {
                if let Some(second) = second {
                    w.say(Word::HomeTilePhasePair, &[Hole::Name(first.say(w)), Hole::Name(second.say(w))])
                } else {
                    first.say(w)
                }
            } else if let Some(second) = second {
                second.say(w)
            } else {
                continue;
            };
            lines.push(line).expect("one line per nonempty phase pair");
        }
        lines
    }
}

fn phase(count: Option<u32>, word: Word, title: Word, slot: skein_ui::Style) -> Option<FootCell> {
    Some(FootCell { count: count?, word, title, slot })
}

fn landing_queue(tile: &mut Tile, w: &Words, queue: &LandingQueue, times: &mut Times) {
    tile.number(queue.count());
    let waiting = u64::from(queue.waiting);
    let behind = match &queue.activity {
        Some(LandingActivity::Batch { members, step, since }) => {
            tile.line(if *members == 1 {
                w.say(Word::HomeTileBatchOne, &[])
            } else {
                w.say(Word::HomeTileBatchMany, &[Hole::Number(u64::from(*members))])
            });
            landing_step(tile, w, step, *since, times);
            waiting
        }
        Some(LandingActivity::First { checks_since }) => {
            tile.line(w.say(Word::HomeTileFirstChange, &[]));
            if let Some(at) = checks_since {
                let span = times.say(w, TimeForm::ShortSpan, *at);
                tile.line(if span.is_empty() {
                    w.say(Word::HomeTileChecksStarted, &[])
                } else {
                    w.say(Word::HomeTileChecksRunning, &[Hole::Name(span)])
                });
            }
            waiting.checked_sub(1).expect("first change is part of the queue")
        }
        None => {
            tile.line(if waiting == 0 {
                w.say(Word::ChangesNothingQueued, &[])
            } else {
                w.say(Word::HomeTileWaiting, &[Hole::Number(waiting)])
            });
            return;
        }
    };
    if behind > 0 {
        tile.line(w.say(Word::HomeTileWaitingBehind, &[Hole::Number(behind)]));
    }
}

fn landing_step(tile: &mut Tile, w: &Words, step: &LandingStep, since: Option<Wall>, times: &mut Times) {
    let (word, span, look) = match step {
        LandingStep::Preparing => (Word::HomeTilePreparing, since, LineLook::Plain),
        LandingStep::Proving => (Word::HomeTileGateRunning, since, LineLook::Plain),
        LandingStep::Probing | LandingStep::ProbingByTest => (Word::HomeTileBisecting, since, LineLook::Plain),
        LandingStep::Judging => (Word::HomeTileJudging, since, LineLook::Plain),
        LandingStep::Leaving => (Word::HomeTileEndingRound, since, LineLook::Plain),
        LandingStep::Held => (Word::HomeTileBatchHeld, since, LineLook::Signal),
        LandingStep::Proved | LandingStep::Turn | LandingStep::Recording | LandingStep::Telling => {
            (Word::HomeTileMerging, None, LineLook::Plain)
        }
        LandingStep::Waiting => (Word::HomeTileStarting, None, LineLook::Plain),
        LandingStep::Landed | LandingStep::Cancelled => return,
    };
    let mut line = w.say(word, &[]);
    if let Some(at) = span {
        let span = times.say(w, TimeForm::ShortSpan, at);
        if !span.is_empty() {
            line = w.say(Word::HomeTileActivitySpan, &[Hole::Name(line), Hole::Name(span)]);
        }
    }
    tile.add(line, look);
}

// Four wide rows, plus the narrow overflow alternative.
const RUNNING_LINES: u32 = 5;
// Six wide rows, plus the narrow overflow alternative.
const WORK_LINES: u32 = 7;

struct Tile {
    address: Option<Address>,
    label: Box<[u8]>,
    number: Box<[u8]>,
    lines: List<Line>,
    lines_style: skein_ui::Style,
    landed: bool,
    work_signal: bool,
    tasks: Option<Tasks>,
    hours: Option<Landed>,
}

#[derive(Debug)]
struct Line {
    words: Box<[u8]>,
    look: LineLook,
}

#[derive(Clone, Copy, Debug)]
enum LineLook {
    Plain,
    Signal,
    Branch { red: bool, clip: bool },
    Caption,
    Name { mark: u8, faded: bool, wide_only: bool },
    Work { title: Word, style: skein_ui::Style, faded: bool, wide_only: bool },
    Phase { slot: skein_ui::Style, faded: bool },
    WideOnly,
    NarrowOnly,
}

impl Tile {
    fn new(w: &Words, word: Word, address: Option<Address>) -> Self {
        let (slots, lines_style) = if word == Word::HomeTasks {
            (RUNNING_LINES, look::HOME_TILE_RUNNING)
        } else if word == Word::RailWork {
            (WORK_LINES, look::HOME_TILE_WORK_LINES)
        } else if word == Word::HomeLandingQueue {
            (4, look::HOME_TILE_FOOT)
        } else {
            (3, look::HOME_TILE_FOOT)
        };
        Self {
            address,
            label: w.say(word, &[]),
            number: Box::default(),
            lines: List::with_capacity(slots),
            lines_style,
            landed: word == Word::HomeLandedLast24Hours,
            work_signal: false,
            tasks: None,
            hours: None,
        }
    }

    fn number(&mut self, count: u64) {
        self.number = copy_of(Decimal::of(count).as_bytes());
    }

    fn line(&mut self, words: Box<[u8]>) {
        self.add(words, LineLook::Plain);
    }

    fn add(&mut self, words: Box<[u8]>, look: LineLook) {
        self.lines.push(Line { words, look }).expect("tile lines fit their cut and its browser alternative");
    }

    fn draw(&self, b: &mut Builder, w: &Words, bindings: &mut Bindings, refused: Option<jig_client::TooLarge>) {
        if refused.is_some() {
            b.open(Role::Slot);
        }
        if let Some(address) = &self.address {
            let binding = bindings.insert(Act::Go { address: address.clone() });
            crate::bindings::link(b, &self.label, binding);
        } else {
            b.open(match w.shell {
                Shell::Browser => Role::Slot,
                Shell::Terminal => Role::Paragraph,
            });
            b.name(&self.label);
        }
        if w.shell == Shell::Browser {
            b.style(look::HOME_TILE);
        }
        if self.work_signal && w.shell == Shell::Browser {
            b.style(look::HOME_TILE_WORK_ACCENT);
        }
        match w.shell {
            Shell::Browser if refused.is_none() => self.browser(b, w),
            Shell::Browser => super::text(b, Role::Text, &self.label, Some(look::HOME_TILE_LABEL)),
            Shell::Terminal => b.text(Run::Plain, &self.terminal(w)),
        }
        b.close();
        if let Some(refused) = refused {
            crate::common::too_large::part(b, w, &self.label, refused);
            b.close();
        }
    }

    fn browser(&self, b: &mut Builder, w: &Words) {
        super::text(b, Role::Text, &self.label, Some(look::HOME_TILE_LABEL));
        b.open(Role::Text);
        b.style(look::HOME_TILE_NUMBER);
        if self.landed {
            b.style(look::HOME_TILE_LANDED_NUMBER);
        }
        b.name(&self.number);
        b.text(Run::Plain, &self.number);
        if let Some(tasks) = &self.tasks {
            super::text(b, Role::Text, &tasks.suffix, Some(look::HOME_TILE_TASKS_SUFFIX));
        }
        b.close();
        b.open(Role::Slot);
        b.style(self.lines_style);
        if let Some(landed) = &self.hours {
            hours(b, w, landed);
        }
        for line in &self.lines {
            let hint = if let LineLook::Work { title, .. } = line.look { Some(w.say(title, &[])) } else { None };
            browser_line(b, &line.words, line.look, hint.as_deref());
        }
        b.close();
        if let Some(tasks) = &self.tasks {
            tasks.browser_foot(b, w);
        }
    }

    fn terminal(&self, w: &Words) -> Box<[u8]> {
        let foot = if let Some(tasks) = &self.tasks { Some(tasks.terminal_foot(w)) } else { None };
        let mut parts: List<&[u8]> = List::with_capacity(5 + 2 * (RUNNING_LINES + FOOT_LINES));
        parts.push(&self.label).expect("label fits");
        if !self.number.is_empty() {
            parts.push(b" ").expect("space fits");
            parts.push(&self.number).expect("number fits");
        }
        if let Some(tasks) = &self.tasks {
            parts.push(b" ").expect("space fits");
            parts.push(&tasks.suffix).expect("suffix fits");
        }
        for line in &self.lines {
            parts.push(b" \xc2\xb7 ").expect("separator fits");
            parts.push(&line.words).expect("line fits");
        }
        if let Some(foot) = &foot {
            for line in foot {
                parts.push(b" \xc2\xb7 ").expect("separator fits");
                parts.push(line).expect("phase pair fits");
            }
        }
        join(parts.as_slice())
    }
}

fn browser_line(b: &mut Builder, words: &[u8], line: LineLook, title: Option<&[u8]>) {
    b.open(Role::Text);
    b.style(look::HOME_TILE_LINE);
    match line {
        LineLook::Plain => {}
        LineLook::Signal => b.style(look::HOME_TILE_RED),
        LineLook::Branch { red, clip } => {
            b.style(look::HOME_TILE_BRANCH);
            if red {
                b.style(look::HOME_TILE_RED);
            }
            if clip {
                b.style(look::HOME_TILE_BRANCH_CLIP);
            }
        }
        LineLook::Caption => b.style(look::HOME_TILE_CAPTION),
        LineLook::Name { mark, faded, wide_only } => {
            b.style(look::HOME_TILE_KIND);
            if let Some(index) = mark.checked_sub(1)
                && let Some(style) = look::HOME_TILE_KIND_MARKS.get(usize::from(index))
            {
                b.style(*style);
            }
            if faded {
                b.style(look::HOME_TILE_FADED);
            }
            if wide_only {
                b.style(look::HOME_TILE_WIDE_ONLY);
            }
        }
        LineLook::Work { style, faded, wide_only, .. } => {
            b.style(look::HOME_TILE_WORK_STATE);
            b.style(style);
            if faded {
                b.style(look::HOME_TILE_FADED);
            }
            if wide_only {
                b.style(look::HOME_TILE_WIDE_ONLY);
            }
        }
        LineLook::Phase { slot, faded } => {
            b.style(slot);
            if faded {
                b.style(look::HOME_TILE_FADED);
            }
        }
        LineLook::WideOnly => b.style(look::HOME_TILE_WIDE_ONLY),
        LineLook::NarrowOnly => b.style(look::HOME_TILE_NARROW_ONLY),
    }
    if let Some(title) = title {
        b.hint(title);
    }
    if !words.is_empty() {
        b.run(Run::Plain, words);
    }
    b.close();
}

fn hours(b: &mut Builder, w: &Words, landed: &Landed) {
    let peak = landed.hours.into_iter().max().unwrap_or(0).max(1);
    b.open(Role::Slot);
    b.style(look::HOME_TILE_HOURS);
    for (hour, count) in landed.hours.into_iter().enumerate() {
        b.open(Role::Meter);
        b.style(look::HOME_TILE_HOUR);
        if let Some(read) = &landed.read
            && hour >= read.hour
        {
            b.style(look::HOME_TILE_AFTER_READ);
        }
        b.name(&w.say(Word::HomeTileHour, &[Hole::Number(u64::try_from(hour).expect("hour fits"))]));
        b.fraction(Fraction { done: u64::from(count), total: u64::from(peak) });
        b.run(Run::Plain, Decimal::of(u64::from(count)).as_bytes());
        b.close();
    }
    b.close();
}
