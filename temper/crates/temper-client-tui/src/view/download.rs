//! The box's download row on the welcome and starting screens (temper/docs/design/client/tui/box-startup.md, 1–2).
use super::foot::width;
use crate::{
    BoxStage, Tui, look,
    state::Download,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{
    Decimal, Wall, Writer,
    bytes::{concat, copy_of, utf8_prefix},
};
use skein_ui::{Builder, Role, Run, Style, phrases::Hole};
use temper_client_domain::forge::words::lossy;

const SECOND: u64 = 1_000_000_000;
const SAMPLE: u64 = 3_000_000_000;
const WAIT: u64 = 15_000_000_000;
const FULL: u32 = 32;
const MINIMUM: u32 = 16;
const GAP: &[u8] = b"  ";

#[derive(Debug)]
pub(crate) struct Row {
    label: Box<[u8]>,
    meter: Option<Meter>,
    detail: Box<[u8]>,
    estimate: Box<[u8]>,
    room: u32,
    tick: Option<Wall>,
}
#[derive(Debug)]
struct Meter {
    cells: u32,
    full: u32,
}
impl Meter {
    fn fit(&mut self, cells: u32, done: u64, total: u64) {
        self.cells = cells;
        let scaled = u128::from(done).saturating_mul(u128::from(cells));
        let total = u128::from(total);
        self.full = u32::try_from(
            scaled.saturating_add(total >> 1).checked_div(total).expect("only incomplete sized downloads draw a bar"),
        )
        .expect("the filled cells fit the bar");
    }
}

pub(super) fn read(tui: &Tui, words: &Words, wall: Wall, inset: u16) -> Option<Row> {
    let room = if tui.columns() == 0 { u32::MAX } else { u32::from(tui.columns().saturating_sub(inset)) };
    let mut row = Row {
        label: words.say(Word::StartingBox, &[]),
        meter: None,
        detail: Box::default(),
        estimate: Box::default(),
        room,
        tick: None,
    };
    let (done, total) = match tui.box_stage() {
        BoxStage::Finding | BoxStage::Starting => return Some(row),
        BoxStage::Fetching { done, total } => (*done, *total),
        BoxStage::Failed { .. } | BoxStage::Running | BoxStage::Stopping | BoxStage::Ended { .. } => return None,
    };
    if let Some(total) = total
        && done >= total
    {
        return Some(row);
    }
    let timing = tui.download().expect("fetching holds its times");
    let show = after(timing.since, SECOND);
    let wait = after(timing.last_growth, WAIT);
    if wall < show {
        row.tick = Some(if wall < wait { show.min(wait) } else { show });
        return Some(row);
    }
    let short = words.say(Word::DownloadBox, &[]);
    row.label = concat(&[&short, &words.say(Word::DownloadOnce, &[])]);
    if wall >= wait {
        let site = if tui.site().is_empty() { b"fabrig.ai" } else { tui.site() };
        row.detail = words.say(Word::DownloadWaiting, &[Hole::Name(copy_of(utf8_prefix(&lossy(site), 32)))]);
    } else {
        row.tick = Some(wait);
        match total {
            Some(total) => {
                row.detail =
                    words.say(Word::DownloadSized, &[Hole::Name(megabytes(done)), Hole::Name(megabytes(total))]);
                row.estimate = estimate(timing, wall, done, total, words, &mut row.tick);
            }
            None => row.detail = words.say(Word::DownloadUnsized, &[Hole::Name(megabytes(done))]),
        }
    }
    row.fit(short, done, total);
    Some(row)
}

impl Row {
    pub(super) const fn tick(&self) -> Option<Wall> {
        self.tick
    }

    fn fit(&mut self, short: Box<[u8]>, done: u64, total: Option<u64>) {
        let detail = width(&self.detail).saturating_add(2);
        let (bar, bar_gap) = if total.is_some() { (FULL, 2_u32) } else { (0, 0_u32) };
        let fixed = detail.saturating_add(bar_gap).saturating_add(width(&self.estimate));
        if width(&self.label).saturating_add(fixed).saturating_add(bar) > self.room {
            self.label = short;
        }
        if let Some(total) = total {
            let remaining = self.room.saturating_sub(width(&self.label).saturating_add(fixed));
            let mut meter = Meter { cells: 0, full: 0 };
            meter.fit(remaining.clamp(MINIMUM, FULL), done, total);
            self.meter = Some(meter);
            if remaining < MINIMUM {
                self.estimate = Box::default();
            }
        }
    }

    pub(super) fn draw(&self, b: &mut Builder, step: bool) {
        let mut room = self.room;
        span(b, &self.label, Some(if step { look::HEAD } else { look::HINT }), &mut room);
        if let Some(meter) = &self.meter {
            span(b, GAP, None, &mut room);
            bar(b, "━".as_bytes(), meter.full, None, &mut room);
            bar(b, "─".as_bytes(), meter.cells.saturating_sub(meter.full), Some(look::FAINT), &mut room);
        }
        if !self.detail.is_empty() {
            span(b, GAP, None, &mut room);
            span(b, &self.detail, Some(look::HINT), &mut room);
        }
        span(b, &self.estimate, Some(look::HINT), &mut room);
    }
}

fn after(at: Wall, nanos: u64) -> Wall {
    Wall::from_nanos(at.as_nanos().saturating_add(nanos))
}
fn wake(tick: &mut Option<Wall>, wall: Wall, at: Wall) {
    if at > wall {
        *tick = Some(tick.unwrap_or(at).min(at));
    }
}
fn estimate(timing: Download, wall: Wall, done: u64, total: u64, words: &Words, tick: &mut Option<Wall>) -> Box<[u8]> {
    let Some(first) = timing.first_byte else { return Box::default() };
    if done == 0 {
        return Box::default();
    }
    let sampled = after(first, SAMPLE);
    if wall < sampled {
        wake(tick, wall, sampled);
        return Box::default();
    }
    let remaining = u128::from(total.saturating_sub(done));
    let elapsed = u128::from(wall.as_nanos().saturating_sub(first.as_nanos()));
    let second = u128::from(SECOND);
    let five = second.saturating_mul(5);
    let minute = second.saturating_mul(60);
    let left = elapsed.saturating_mul(remaining).checked_div(u128::from(done)).expect("a byte has arrived");
    if left < five {
        // Even without another report, a slow download can acquire an estimate before it waits.
        let crosses = five.saturating_mul(u128::from(done)).div_ceil(remaining);
        if let Ok(nanos) = u64::try_from(crosses) {
            wake(tick, wall, after(first, nanos));
        }
        return Box::default();
    }
    wake(tick, wall, after(wall, SECOND));
    let (word, rounded) = if left < minute {
        (Word::DownloadSeconds, nearest(left, five).saturating_mul(5))
    } else {
        (Word::DownloadMinutes, nearest(left, minute))
    };
    words.say(word, &[Hole::Number(u64::try_from(rounded).unwrap_or(u64::MAX))])
}
fn nearest(n: u128, step: u128) -> u128 {
    n.saturating_add(step >> 1).checked_div(step).expect("a nonzero rounding unit")
}
fn megabytes(bytes: u64) -> Box<[u8]> {
    concat(&[
        Decimal::of(bytes.checked_div(1_000_000).expect("nonzero divisor")).as_bytes(),
        b".",
        Decimal::of(bytes.checked_div(100_000).expect("nonzero divisor").checked_rem(10).expect("nonzero divisor"))
            .as_bytes(),
    ])
}
fn bar(b: &mut Builder, glyph: &[u8], cells: u32, style: Option<Style>, room: &mut u32) {
    let cells = cells.min(*room);
    if cells == 0 {
        return;
    }
    let mut line = Writer::new(usize::try_from(cells).expect("bar cells fit").saturating_mul(glyph.len()));
    for _ in 0..cells {
        line.put(glyph).expect("the bar has room for every cell");
    }
    draw_span(b, &line.finish(), style);
    *room = room.saturating_sub(cells);
}
#[expect(clippy::disallowed_methods, reason = "clipping reads characters from validated UTF-8 view words")]
fn span(b: &mut Builder, bytes: &[u8], style: Option<Style>, room: &mut u32) {
    if bytes.is_empty() || *room == 0 {
        return;
    }
    let mut end = 0_usize;
    for glyph in core::str::from_utf8(bytes).expect("view words are UTF-8").chars() {
        let cells = u32::from(skein_ui_screen::width(glyph));
        if cells > *room {
            *room = 0;
            break;
        }
        *room = room.saturating_sub(cells);
        end = end.saturating_add(glyph.len_utf8());
    }
    if end > 0 {
        draw_span(b, bytes.get(..end).expect("prefix fits the span"), style);
    }
}

fn draw_span(b: &mut Builder, bytes: &[u8], style: Option<Style>) {
    if let Some(style) = style {
        b.open(Role::Text);
        b.style(style);
        b.run(Run::Plain, bytes);
        b.close();
    } else {
        b.text(Run::Plain, bytes);
    }
}
