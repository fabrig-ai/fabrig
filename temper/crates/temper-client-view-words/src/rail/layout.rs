//! The 720 × 186 settings rail (temper/docs/design/client/web/look-settings.md, 1).
use super::{GATHER, JOIN_BUILDS, JOIN_BUILDS_GATHERED, JOIN_GOALS, MANY, MANY_GATHERED, NEEDED, Stop};
use crate::{
    look::{
        WAY_RAIL_AXIS, WAY_RAIL_AXIS_TOP, WAY_RAIL_BAND, WAY_RAIL_BAND_WORDS, WAY_RAIL_BAR, WAY_RAIL_CODE,
        WAY_RAIL_FADE_BASE, WAY_RAIL_FADE_TOP, WAY_RAIL_FINAL, WAY_RAIL_GATHER, WAY_RAIL_HIT, WAY_RAIL_JOIN_BUILDS,
        WAY_RAIL_JOIN_BUILDS_GATHERED, WAY_RAIL_JOIN_GOALS, WAY_RAIL_MANY, WAY_RAIL_MANY_GATHERED, WAY_RAIL_MARK,
        WAY_RAIL_MODEL, WAY_RAIL_NEEDED, WAY_RAIL_OVER, WAY_RAIL_PERSON, WAY_RAIL_ROAD, WAY_RAIL_STOP, WAY_RAIL_WORDS,
    },
    paths::Mark,
};
use skein_ui::{
    Style,
    scene::{Anchor, Command, FadeStop, Point, Scene},
};
use temper_client_protocol_wire::v1 as wire;

const WIDTH: u16 = 720;
const HEIGHT: u16 = 186;
const FIRST: u16 = 12;
const LAST: u16 = 610;
const FINAL: u16 = 714;
const TOP: u16 = 54;
const AUTHORITY: u16 = 102;
const BASE: u16 = 150;
const JUDGEMENT_WORDS: u16 = 35;
const MECHANICS_WORDS: u16 = 174;
const AXIS_END: u16 = 700;

fn x(index: u16, count: u16, final_bar: bool) -> Option<u16> {
    if final_bar && index.checked_add(1)? == count {
        return Some(FINAL);
    }
    let gaps = count.saturating_sub(1).saturating_sub(u16::from(final_bar)).max(1);
    let offset = LAST.checked_sub(FIRST)?.checked_mul(index)?.checked_div(gaps)?;
    FIRST.checked_add(offset)
}

/// The judgement and mechanics labels can share the stop-word baselines
/// only if they fit in every path. Their alternate rows clear both words
/// and symbols; authority always sits in the margin by the dotted line.
pub(super) fn axis_rows(path: &wire::BranchPath, all_paths: &[&wire::BranchPath], axis: [&[u8]; 3]) -> [u8; 3] {
    let [judgement, _, mechanics] = axis;
    let mut upper = true;
    let mut lower = true;
    clearance(path, judgement, mechanics, &mut upper, &mut lower);
    for path in all_paths {
        clearance(path, judgement, mechanics, &mut upper, &mut lower);
    }
    [if upper { 35 } else { 58 }, 105, if lower { 174 } else { 154 }]
}

fn clearance(path: &wire::BranchPath, judgement: &[u8], mechanics: &[u8], upper: &mut bool, lower: &mut bool) {
    let Ok(count) = u16::try_from(path.stops.len()) else { return };
    let final_bar = if let Some(stop) = path.stops.last() { stop.actor == wire::Actor::Bar } else { false };
    let upper_edge = axis_left(judgement);
    let lower_edge = axis_left(mechanics);
    for (index, stop) in path.stops.iter().enumerate() {
        let Ok(index) = u16::try_from(index) else { break };
        let Some(at) = x(index, count, final_bar) else { break };
        let width = text_width(&stop.words);
        let right = at.saturating_add(if index == 0 { width } else { width.div_ceil(2) });
        match stop.actor {
            wire::Actor::Agent | wire::Actor::Person => *upper &= right < upper_edge,
            wire::Actor::Code => *lower &= right < lower_edge,
            wire::Actor::Bar => *lower &= at == FINAL || right < lower_edge,
        }
    }
}

fn axis_left(words: &[u8]) -> u16 {
    AXIS_END.saturating_sub(text_width(words)).saturating_sub(6)
}

// 11.5 px mono: reserve eight pixels per byte, including the space an
// occasional wide glyph or the heavier focused label can take.
fn text_width(words: &[u8]) -> u16 {
    u16::try_from(words.len()).unwrap_or(u16::MAX).saturating_mul(8)
}

pub(super) fn paint(
    stops: &[Stop<'_>],
    band: [u32; 2],
    band_words: &[u8],
    rows: [u8; 3],
    axis: [&[u8]; 3],
    scene: &mut Scene,
) -> Option<()> {
    let count = u16::try_from(stops.len()).ok()?;
    let final_bar = stops.last()?.mark == Mark::Bar;
    let [first, end] = band;
    if end > 0 {
        let left = x(u16::try_from(first).ok()?, count, final_bar)?.saturating_sub(14);
        let right = x(u16::try_from(end.checked_sub(1)?).ok()?, count, final_bar)?.checked_add(14)?.min(WIDTH);
        if !scene.rect(Point { x: left, y: 1 }, Point { x: right.checked_sub(left)?, y: 184 }, 8, &[WAY_RAIL_BAND])
            || !scene.text(Point { x: left.checked_add(8)?, y: 12 }, Anchor::Start, band_words, &[WAY_RAIL_BAND_WORDS])
        {
            return None;
        }
    }
    if !scene.line(Point { x: 0, y: AUTHORITY }, Point { x: WIDTH, y: AUTHORITY }, &[WAY_RAIL_AXIS]) {
        return None;
    }
    let mut previous = None;
    for (index, stop) in stops.iter().enumerate() {
        let index = u16::try_from(index).ok()?;
        let at = Point { x: x(index, count, final_bar)?, y: y(stop.mark) };
        if let Some(from) = previous {
            road(from, at, scene)?;
        }
        previous = Some(at);
    }
    for (index, stop) in stops.iter().enumerate() {
        let index = u16::try_from(index).ok()?;
        stop_mark(stop, index, count, final_bar, scene)?;
    }
    for (index, (y, words)) in rows.into_iter().zip(axis).enumerate() {
        let styles: &[Style] =
            if index == 0 { &[WAY_RAIL_WORDS, WAY_RAIL_AXIS_TOP] } else { &[WAY_RAIL_WORDS, WAY_RAIL_OVER] };
        if !scene.text(Point { x: AXIS_END, y: u16::from(y) }, Anchor::End, words, styles) {
            return None;
        }
    }
    scene.set_width(WIDTH);
    scene.set_height(HEIGHT);
    Some(())
}

const fn y(mark: Mark) -> u16 {
    match mark {
        Mark::Agent | Mark::Person => TOP,
        Mark::Code | Mark::Bar => BASE,
    }
}

fn road(from: Point, to: Point, scene: &mut Scene) -> Option<()> {
    let mut commands = skein_lib::List::with_capacity(3);
    commands.push(Command::Move(from)).ok()?;
    if from.y == BASE && to.y == BASE {
        commands.push(Command::Line(to)).ok()?;
    } else if from.y == TOP && to.y == TOP {
        let middle = Point { x: from.x.checked_add(to.x)?.checked_div(2)?, y: BASE };
        commands.push(curve(from, middle)?).ok()?;
        commands.push(curve(middle, to)?).ok()?;
    } else {
        commands.push(curve(from, to)?).ok()?;
    }
    if !scene.path(commands.as_slice(), &[WAY_RAIL_ROAD]) {
        return None;
    }
    if (from.y == TOP || to.y == TOP)
        && !scene.fade(
            Point { x: 0, y: TOP },
            Point { x: 0, y: BASE },
            &[
                FadeStop { offset: 0, styles: &[WAY_RAIL_FADE_TOP] },
                FadeStop { offset: 500, styles: &[WAY_RAIL_FADE_TOP] },
                FadeStop { offset: 501, styles: &[WAY_RAIL_FADE_BASE] },
                FadeStop { offset: 1000, styles: &[WAY_RAIL_FADE_BASE] },
            ],
        )
    {
        return None;
    }
    Some(())
}

fn curve(from: Point, to: Point) -> Option<Command> {
    let span = to.x.checked_sub(from.x)?.checked_div(2)?;
    Some(Command::Cubic(
        Point { x: from.x.checked_add(span)?, y: from.y },
        Point { x: to.x.checked_sub(span)?, y: to.y },
        to,
    ))
}

fn stop_mark(stop: &Stop<'_>, index: u16, count: u16, final_bar: bool, scene: &mut Scene) -> Option<()> {
    let at = Point { x: x(index, count, final_bar)?, y: y(stop.mark) };
    let lines = if stop.over.is_empty() { 1_u32 } else { 2_u32 };
    let stars = stop.mark == Mark::Agent && stop.flags & MANY != 0;
    let symbols = if stars { 3_u32 } else { 1_u32 };
    let bar = stop.mark == Mark::Bar;
    let end = bar && index.checked_add(1)? == count;
    let mut styles = skein_lib::List::with_capacity(5);
    styles.push(WAY_RAIL_STOP).ok()?;
    for (flag, style) in [
        (GATHER, WAY_RAIL_GATHER),
        (MANY, WAY_RAIL_MANY),
        (MANY_GATHERED, WAY_RAIL_MANY_GATHERED),
        (JOIN_BUILDS, WAY_RAIL_JOIN_BUILDS),
        (JOIN_BUILDS_GATHERED, WAY_RAIL_JOIN_BUILDS_GATHERED),
        (JOIN_GOALS, WAY_RAIL_JOIN_GOALS),
    ] {
        if stop.flags & flag != 0 {
            styles.push(style).ok()?;
        }
    }
    if !scene.group(
        Point { x: 0, y: 0 },
        lines.checked_add(symbols)?.checked_add(if bar { 1 } else { 2 })?,
        styles.as_slice(),
    ) {
        return None;
    }
    if !bar {
        hit(at, index, count, final_bar, scene)?;
    }
    if !scene.group(Point { x: 0, y: 0 }, symbols, &[WAY_RAIL_MARK]) {
        return None;
    }
    symbol(stop, at, end, stars, scene)?;
    let row = if end {
        121
    } else if at.y == TOP {
        JUDGEMENT_WORDS
    } else {
        MECHANICS_WORDS
    };
    let anchor = if end {
        Anchor::End
    } else if index == 0 {
        Anchor::Start
    } else {
        Anchor::Middle
    };
    if !scene.text(Point { x: at.x, y: row }, anchor, stop.words, &[WAY_RAIL_WORDS]) {
        return None;
    }
    if !stop.over.is_empty()
        && !scene.text(
            Point { x: at.x, y: if at.y == TOP { 22 } else { 134 } },
            anchor,
            stop.over,
            &[WAY_RAIL_WORDS, WAY_RAIL_OVER],
        )
    {
        return None;
    }
    Some(())
}

fn hit(at: Point, index: u16, count: u16, final_bar: bool, scene: &mut Scene) -> Option<()> {
    let off = if index == 0 { 44 } else { 27 };
    let mut left = at.x.saturating_sub(off);
    let mut right = at.x.checked_add(off)?;
    if let Some(before) = index.checked_sub(1) {
        left = left.max(x(before, count, final_bar)?.checked_add(at.x)?.div_ceil(2));
    }
    let after = index.checked_add(1)?;
    if after < count {
        right = right.min(x(after, count, final_bar)?.checked_add(at.x)?.div_ceil(2));
    }
    let (top, height) = if at.y == TOP { (17, 53) } else { (126, 54) };
    scene
        .rect(Point { x: left, y: top }, Point { x: right.checked_sub(left)?, y: height }, 3, &[WAY_RAIL_HIT])
        .then_some(())
}

fn symbol(stop: &Stop<'_>, at: Point, end: bool, stars: bool, scene: &mut Scene) -> Option<()> {
    let needed = stop.flags & NEEDED != 0;
    let styles = symbol_style(stop.mark, end, needed);
    match stop.mark {
        Mark::Person => scene.circle(at, 8, styles).then_some(()),
        Mark::Code => box_mark(scene, at, Point { x: 6, y: 6 }, Point { x: 12, y: 12 }, 2, styles),
        Mark::Bar if end => box_mark(scene, at, Point { x: 1, y: 24 }, Point { x: 3, y: 32 }, 1, styles),
        Mark::Bar => box_mark(scene, at, Point { x: 1, y: 11 }, Point { x: 2, y: 22 }, 1, styles),
        Mark::Agent if stars => {
            for x in [at.x.checked_sub(8)?, at.x, at.x.checked_add(8)?] {
                star(scene, Point { x, y: at.y }, 4, styles)?;
            }
            Some(())
        }
        Mark::Agent => star(scene, at, 11, styles),
    }
}

fn symbol_style(mark: Mark, end: bool, needed: bool) -> &'static [Style] {
    match mark {
        Mark::Person => &[WAY_RAIL_PERSON],
        Mark::Code if needed => &[WAY_RAIL_CODE, WAY_RAIL_NEEDED],
        Mark::Code => &[WAY_RAIL_CODE],
        Mark::Bar if end => &[WAY_RAIL_BAR, WAY_RAIL_FINAL],
        Mark::Bar => &[WAY_RAIL_BAR],
        Mark::Agent if needed => &[WAY_RAIL_MODEL, WAY_RAIL_NEEDED],
        Mark::Agent => &[WAY_RAIL_MODEL],
    }
}

fn box_mark(scene: &mut Scene, at: Point, offset: Point, size: Point, r: u16, styles: &[Style]) -> Option<()> {
    let corner = Point { x: at.x.checked_sub(offset.x)?, y: at.y.checked_sub(offset.y)? };
    scene.rect(corner, size, r, styles).then_some(())
}

fn star(scene: &mut Scene, c: Point, r: u16, styles: &[Style]) -> Option<()> {
    let inset = r.checked_div(4)?;
    let left = c.x.checked_sub(inset)?;
    let right = c.x.checked_add(inset)?;
    let top = c.y.checked_sub(inset)?;
    let bottom = c.y.checked_add(inset)?;
    let tip = Point { x: c.x, y: c.y.checked_sub(r)? };
    scene
        .path(
            &[
                Command::Move(tip),
                Command::Quadratic(Point { x: right, y: top }, Point { x: c.x.checked_add(r)?, y: c.y }),
                Command::Quadratic(Point { x: right, y: bottom }, Point { x: c.x, y: c.y.checked_add(r)? }),
                Command::Quadratic(Point { x: left, y: bottom }, Point { x: c.x.checked_sub(r)?, y: c.y }),
                Command::Quadratic(Point { x: left, y: top }, tip),
                Command::Close,
            ],
            styles,
        )
        .then_some(())
}
