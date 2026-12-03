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
            dashboard::{Running, Tiles, Today},
        },
    },
};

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
        for (group, word) in [
            (counts.on_you, Word::HomeTileOnYou),
            (counts.held, Word::HomeTileHeld),
            (counts.on_others, Word::HomeTileOnOthers),
        ] {
            if let Some(group) = group {
                blocked.line(w.say(
                    word,
                    &[Hole::Number(group.count), Hole::Name(times.say(w, TimeForm::ShortSpan, group.oldest))],
                ));
            }
        }
    }
    blocked.draw(b, w, bindings, facts.blocked_too_large);

    let status_too_large = match status {
        Status::TooLarge(refused) => Some(*refused),
        Status::Unknown | Status::Shown(_) => None,
    };
    let mut queue = Tile::new(w, Word::HomeLandingQueue, Address::Changes { project });
    if let Status::Shown(status) = status {
        queue.number(u64::from(status.queued), false);
        if status.queued == 0 {
            queue.line(w.say(Word::ChangesNothingQueued, &[]));
        }
        let branch = if status.branch.is_empty() { w.say(Word::ChangesLanding, &[]) } else { status.branch.clone() };
        let moved = match status.last_main {
            Some(at) => w.say(
                Word::HomeTileMoved,
                &[Hole::Name(branch.clone()), Hole::Name(times.say(w, TimeForm::ShortSpan, Wall::from_nanos(at)))],
            ),
            None => w.say(Word::ChangesNothingLanded, &[]),
        };
        queue.line(moved);
        if status.red {
            queue.add(w.say(Word::ChangesRed, &[Hole::Name(branch)]), Some(look::HOME_TILE_RED));
        }
    }
    queue.draw(b, w, bindings, status_too_large);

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
            lines: List::with_capacity(if running { MAX_LINES } else { 3 }),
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
        self.lines.push(Line { words, style }).expect("at most three tile lines, six for Running");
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
