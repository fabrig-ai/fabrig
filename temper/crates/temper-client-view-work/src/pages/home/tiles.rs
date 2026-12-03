//! Dashboard's tiles (temper/docs/design/client/pages/home.md, 1.1, Its tiles).
use super::{Bindings, Shell, TimeForm, Times, Word, Words, look};
use crate::accounts::words::join;
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Wall, bytes::copy_of};
use skein_ui::{Builder, Fraction, Role, Run, Style, phrases::Hole};
use temper_client_domain::{
    Address, WorkFilter,
    address::Filter,
    pages::{
        Act,
        home::{
            Status,
            dashboard::{LandingActivity, LandingQueue, Running, Tiles, Today},
        },
    },
};
use temper_client_protocol_wire::v1::LandingStep;

pub(super) fn draw(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    status: &Status,
    facts: Tiles,
    times: &mut Times,
) {
    b.open(Role::Slot);
    b.style(look::HOME_TILES);

    running(b, w, bindings, project, facts.running, facts.running_too_large);

    let mut blocked = Tile::new(
        w,
        Word::HomeBlocked,
        Address::Inbox { filter: Filter { project: Some(project), kind: None, goal: None } },
    );
    if let Some(counts) = facts.blocked {
        blocked.number(counts.count, counts.more);
        for (group, recent, aged) in [
            (counts.on_you, Word::HomeTileOnYouNow, Word::HomeTileOnYou),
            (counts.held, Word::HomeTileHeldNow, Word::HomeTileHeld),
            (counts.on_others, Word::HomeTileOnOthersNow, Word::HomeTileOnOthers),
        ] {
            if let Some(group) = group {
                let span = times.say(w, TimeForm::ShortSpan, group.oldest);
                let count = Hole::Number(group.count);
                blocked.line(if span.is_empty() {
                    w.say(recent, &[count])
                } else {
                    w.say(aged, &[count, Hole::Name(span)])
                });
            }
        }
    }
    blocked.draw(b, w, bindings, facts.blocked_too_large);

    let status_too_large = match status {
        Status::TooLarge(refused) => Some(*refused),
        Status::Unknown | Status::Shown(_) => None,
    };
    let queue_refused = facts.landing_queue_too_large.or(status_too_large);
    let mut queue = Tile::new(w, Word::HomeLandingQueue, Address::Changes { project });
    if queue_refused.is_none() {
        if let Some(counts) = facts.landing_queue {
            landing_queue(&mut queue, w, counts, times);
        }
        if let Status::Shown(status) = status {
            let branch =
                if status.branch.is_empty() { w.say(Word::ChangesLanding, &[]) } else { status.branch.clone() };
            if status.red {
                queue.add(w.say(Word::ChangesRed, &[Hole::Name(branch)]), Some(look::HOME_TILE_RED));
            } else if let Some(at) = status.last_main {
                let span = times.say(w, TimeForm::ShortSpan, Wall::from_nanos(at));
                queue.line(if span.is_empty() {
                    w.say(Word::HomeTileMovedNow, &[Hole::Name(branch)])
                } else {
                    w.say(Word::HomeTileMoved, &[Hole::Name(branch), Hole::Name(span)])
                });
            } else {
                queue.line(w.say(Word::ChangesNothingLanded, &[]));
            }
        }
    }
    queue.draw(b, w, bindings, queue_refused);

    let mut landed = Tile::new(w, Word::HomeLandedToday, Address::Changes { project });
    if let Some(today) = facts.today {
        landed.number(u64::from(today.count), false);
        if let Some(read) = &today.read {
            landed.line(w.say(Word::HomeTileSinceRead, &[Hole::Number(u64::from(read.since))]));
        }
        times.next = [times.next, today.midnight].into_iter().flatten().min();
        if w.shell == Shell::Browser {
            landed.hours = Some(today);
        }
    }
    landed.draw(b, w, bindings, status_too_large);
    b.close();
}

fn running(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    counts: Option<Running>,
    refused: Option<jig_client::TooLarge>,
) {
    let mut tile = Tile::new(w, Word::HomeRunning, Address::Work { project, filter: WorkFilter::All });
    if let Some(counts) = counts {
        tile.number(counts.count, false);
        for name in &counts.names {
            tile.line(
                w.say(Word::HomeTileNamedCount, &[Hole::Name(name.name.clone()), Hole::Number(u64::from(name.count))]),
            );
        }
        if counts.other > 0 {
            tile.line(w.say(Word::HomeTileOther, &[Hole::Number(counts.other)]));
        }
        let queued = Hole::Number(u64::from(counts.queued));
        let idle = Hole::Number(u64::from(counts.idle));
        let tail = match (counts.queued, counts.idle) {
            (0, 0) => None,
            (_, 0) => Some(w.say(Word::HomeTileQueued, &[queued])),
            (0, _) => Some(w.say(Word::HomeTileIdle, &[idle])),
            (_, _) => Some(w.say(Word::HomeTileQueuedIdle, &[queued, idle])),
        };
        if let Some(tail) = tail {
            tile.add(tail, Some(look::HOME_TILE_QUEUED_IDLE));
        }
    }
    tile.draw(b, w, bindings, refused);
}

fn landing_queue(tile: &mut Tile, w: &Words, queue: LandingQueue, times: &mut Times) {
    tile.number(queue.count(), false);
    let waiting = u64::from(queue.waiting);
    let behind = match queue.activity {
        Some(LandingActivity::Batch { members, step, since }) => {
            tile.line(if members == 1 {
                w.say(Word::HomeTileBatchOne, &[])
            } else {
                w.say(Word::HomeTileBatchMany, &[Hole::Number(u64::from(members))])
            });
            landing_step(tile, w, step, since, times);
            waiting
        }
        Some(LandingActivity::First { checks_since }) => {
            tile.line(w.say(Word::HomeTileFirstChange, &[]));
            if let Some(at) = checks_since {
                let span = times.say(w, TimeForm::ShortSpan, at);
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

fn landing_step(tile: &mut Tile, w: &Words, step: LandingStep, since: Option<Wall>, times: &mut Times) {
    let (word, span, style) = match step {
        LandingStep::Preparing => (Word::HomeTilePreparing, since, None),
        LandingStep::Proving => (Word::HomeTileGateRunning, since, None),
        LandingStep::Probing | LandingStep::ProbingByTest => (Word::HomeTileBisecting, since, None),
        LandingStep::Judging => (Word::HomeTileJudging, since, None),
        LandingStep::Leaving => (Word::HomeTileEndingRound, since, None),
        LandingStep::Held => (Word::HomeTileBatchHeld, since, Some(look::HOME_TILE_RED)),
        LandingStep::Proved | LandingStep::Turn | LandingStep::Recording | LandingStep::Telling => {
            (Word::HomeTileMerging, None, None)
        }
        LandingStep::Waiting => (Word::HomeTileStarting, None, None),
        LandingStep::Landed | LandingStep::Cancelled => return,
    };
    let mut line = w.say(word, &[]);
    if let Some(at) = span {
        let span = times.say(w, TimeForm::ShortSpan, at);
        if !span.is_empty() {
            line = w.say(Word::HomeTileActivitySpan, &[Hole::Name(line), Hole::Name(span)]);
        }
    }
    tile.add(line, style);
}

const MAX_LINES: u32 = 6;

struct Tile {
    address: Address,
    label: Box<[u8]>,
    number: Box<[u8]>,
    lines: List<Line>,
    running: bool,
    hours: Option<Today>,
}

#[derive(Debug)]
struct Line {
    words: Box<[u8]>,
    style: Option<Style>,
}

impl Tile {
    fn new(w: &Words, word: Word, address: Address) -> Self {
        let running = word == Word::HomeRunning;
        Self {
            address,
            label: w.say(word, &[]),
            number: Box::default(),
            lines: List::with_capacity(if running {
                MAX_LINES
            } else if word == Word::HomeLandingQueue {
                4
            } else {
                3
            }),
            running,
            hours: None,
        }
    }

    fn number(&mut self, count: u64, more: bool) {
        let digits = Decimal::of(count);
        self.number = if more { join(&[digits.as_bytes(), b"+"]) } else { copy_of(digits.as_bytes()) };
    }

    fn line(&mut self, words: Box<[u8]>) {
        self.add(words, None);
    }

    fn add(&mut self, words: Box<[u8]>, style: Option<Style>) {
        self.lines
            .push(Line { words, style })
            .expect("at most three tile lines, four for Landing queue and six for Running");
    }

    fn draw(&self, b: &mut Builder, w: &Words, bindings: &mut Bindings, refused: Option<jig_client::TooLarge>) {
        if refused.is_some() {
            b.open(Role::Slot);
        }
        let binding = bindings.insert(Act::Go { address: self.address.clone() });
        crate::bindings::link(b, &self.label, binding);
        match w.shell {
            Shell::Browser if refused.is_none() => self.browser(b, w),
            Shell::Browser => super::text(b, Role::Text, &self.label, Some(look::HOME_TILE_LABEL)),
            Shell::Terminal => b.text(Run::Plain, &self.terminal()),
        }
        b.close();
        if let Some(refused) = refused {
            crate::common::too_large::part(b, w, &self.label, refused);
            b.close();
        }
    }

    fn browser(&self, b: &mut Builder, w: &Words) {
        super::text(b, Role::Text, &self.label, Some(look::HOME_TILE_LABEL));
        super::text(b, Role::Text, &self.number, Some(look::HOME_TILE_NUMBER));
        b.open(Role::Slot);
        b.style(look::HOME_TILE_FOOT);
        if self.running {
            b.style(look::HOME_TILE_RUNNING);
        }
        if let Some(today) = &self.hours {
            hours(b, w, today);
        }
        for line in &self.lines {
            b.open(Role::Text);
            b.style(look::HOME_TILE_LINE);
            if let Some(style) = line.style {
                b.style(style);
            }
            b.run(Run::Plain, &line.words);
            b.close();
        }
        b.close();
    }

    fn terminal(&self) -> Box<[u8]> {
        let mut parts: List<&[u8]> = List::with_capacity(3 + 2 * MAX_LINES);
        parts.push(&self.label).expect("label fits");
        if !self.number.is_empty() {
            parts.push(b" ").expect("space fits");
            parts.push(&self.number).expect("number fits");
        }
        for line in &self.lines {
            parts.push(b" \xc2\xb7 ").expect("separator fits");
            parts.push(&line.words).expect("line fits");
        }
        join(parts.as_slice())
    }
}

fn hours(b: &mut Builder, w: &Words, today: &Today) {
    let peak = today.hours.into_iter().max().unwrap_or(0).max(1);
    b.open(Role::Slot);
    b.style(look::HOME_TILE_HOURS);
    for (hour, count) in today.hours.into_iter().enumerate() {
        b.open(Role::Meter);
        b.style(look::HOME_TILE_HOUR);
        if let Some(read) = &today.read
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
