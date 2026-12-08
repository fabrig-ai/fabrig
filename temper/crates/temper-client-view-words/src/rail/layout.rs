//! The settings rail (temper/docs/design/client/web/look-settings.md, 1).
use super::{GATHER, JOIN_BUILDS, JOIN_BUILDS_GATHERED, JOIN_GOALS, MANY, MANY_GATHERED, NEEDED, Stop, labels};
use crate::{
    look::{
        WAY_RAIL_AXIS, WAY_RAIL_AXIS_TOP, WAY_RAIL_BAND, WAY_RAIL_BAND_WORDS, WAY_RAIL_BANDED, WAY_RAIL_BAR,
        WAY_RAIL_CODE, WAY_RAIL_FADE_BASE, WAY_RAIL_FADE_TOP, WAY_RAIL_FINAL, WAY_RAIL_GATHER, WAY_RAIL_HIT,
        WAY_RAIL_JOIN_BUILDS, WAY_RAIL_JOIN_BUILDS_GATHERED, WAY_RAIL_JOIN_GOALS, WAY_RAIL_MANY,
        WAY_RAIL_MANY_GATHERED, WAY_RAIL_MARK, WAY_RAIL_MODEL, WAY_RAIL_NEEDED, WAY_RAIL_OVER, WAY_RAIL_PERSON,
        WAY_RAIL_ROAD, WAY_RAIL_STOP, WAY_RAIL_WORDS,
    },
    paths::Mark,
};
use skein_ui::{
    Style,
    scene::{Anchor, Command, FadeStop, Point, Scene},
};

const WIDTH: u16 = 972;
const HEIGHT: u16 = 186;
pub(super) const FIRST: u16 = 12;
pub(super) const FINAL: u16 = 966;
const TOP: u16 = 54;
const AUTHORITY: u16 = 102;
const BASE: u16 = 150;
const JUDGEMENT: u16 = 35;
const MECHANICS: u16 = 174;
pub(super) const SLOPE: u16 = 46;
pub(super) const FAN_OFFSET: u16 = 17;
pub(super) const FAN_RADIUS: u16 = 8;

pub(super) const fn label_x(x: u16, end: bool) -> (u16, Anchor) {
    if end { (FINAL, Anchor::End) } else { (x, Anchor::Middle) }
}

pub(super) fn paint(
    stops: &[Stop<'_>],
    band: [u16; 2],
    band_words: &[u8],
    axis: [&[u8]; 3],
    scene: &mut Scene,
) -> Option<()> {
    let [judgement_words, authority_words, mechanics_words] = axis;
    let [left, right] = band;
    if right > 0
        && (!scene.rect(
            Point { x: left, y: 1 },
            Point { x: right.checked_sub(left)?, y: HEIGHT.checked_sub(2)? },
            8,
            &[WAY_RAIL_BAND],
        ) || !scene.text(
            Point { x: midpoint(left, right)?, y: 15 },
            Anchor::Middle,
            band_words,
            &[WAY_RAIL_BAND_WORDS],
        ))
    {
        return None;
    }
    let line_end = labels::authority_end(authority_words)?;
    if !scene.line(Point { x: 0, y: AUTHORITY }, Point { x: line_end, y: AUTHORITY }, &[WAY_RAIL_AXIS]) {
        return None;
    }
    let mut previous = None;
    for stop in stops {
        let at = Point { x: stop.x, y: y(stop.mark) };
        if let Some(from) = previous {
            road(from, at, scene)?;
        }
        previous = Some(at);
    }
    for (index, stop) in stops.iter().enumerate() {
        stop_mark(stop, index, stops, [left, right], scene)?;
    }
    let muted = &[WAY_RAIL_WORDS, WAY_RAIL_OVER];
    if !scene.text(Point { x: FINAL, y: JUDGEMENT }, Anchor::End, judgement_words, &[WAY_RAIL_WORDS, WAY_RAIL_AXIS_TOP])
        || !scene.text(Point { x: FINAL, y: 105 }, Anchor::End, authority_words, muted)
        || !scene.text(Point { x: FINAL, y: MECHANICS }, Anchor::End, mechanics_words, muted)
    {
        return None;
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
    let move_to = Command::Move(from);
    let drew = match (from.y == TOP, to.y == TOP) {
        (false, false) => scene.path(&[move_to, Command::Line(to)], &[WAY_RAIL_ROAD]),
        (true, false) => {
            let bottom = Point { x: from.x.checked_add(SLOPE)?, y: BASE };
            scene.path(&[move_to, curve(from, bottom)?, Command::Line(to)], &[WAY_RAIL_ROAD])
        }
        (false, true) => {
            let bottom = Point { x: to.x.checked_sub(SLOPE)?, y: BASE };
            scene.path(&[move_to, Command::Line(bottom), curve(bottom, to)?], &[WAY_RAIL_ROAD])
        }
        (true, true) => between_judgements(scene, from, to)?,
    };
    if !drew {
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

fn between_judgements(scene: &mut Scene, from: Point, to: Point) -> Option<bool> {
    let move_to = Command::Move(from);
    let span = to.x.checked_sub(from.x)?;
    if span <= SLOPE.checked_mul(2)? {
        let bottom = Point { x: midpoint(from.x, to.x)?, y: BASE };
        Some(scene.path(&[move_to, curve(from, bottom)?, curve(bottom, to)?], &[WAY_RAIL_ROAD]))
    } else {
        let down = Point { x: from.x.checked_add(SLOPE)?, y: BASE };
        let up = Point { x: to.x.checked_sub(SLOPE)?, y: BASE };
        Some(scene.path(&[move_to, curve(from, down)?, Command::Line(up), curve(up, to)?], &[WAY_RAIL_ROAD]))
    }
}

fn midpoint(left: u16, right: u16) -> Option<u16> {
    Some(left.checked_add(right)?.div_ceil(2))
}

fn curve(from: Point, to: Point) -> Option<Command> {
    let x = midpoint(from.x, to.x)?;
    Some(Command::Cubic(Point { x, y: from.y }, Point { x, y: to.y }, to))
}

fn stop_mark(stop: &Stop<'_>, index: usize, stops: &[Stop<'_>], band: [u16; 2], scene: &mut Scene) -> Option<()> {
    let at = Point { x: stop.x, y: y(stop.mark) };
    let stars = stop.mark == Mark::Agent && stop.flags & MANY != 0;
    let symbols = if stars { 3_u32 } else { 1_u32 };
    let bar = stop.mark == Mark::Bar;
    let end = bar && index.checked_add(1)? == stops.len();
    let mut styles = skein_lib::List::with_capacity(6);
    styles.push(WAY_RAIL_STOP).ok()?;
    let [left, right] = band;
    if left <= at.x && at.x <= right {
        styles.push(WAY_RAIL_BANDED).ok()?;
    }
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
    if !scene.group(Point { x: 0, y: 0 }, symbols.checked_add(if bar { 2 } else { 3 })?, styles.as_slice()) {
        return None;
    }
    if !bar {
        hit(at, index, stops, scene)?;
    }
    if !scene.group(Point { x: 0, y: 0 }, symbols, &[WAY_RAIL_MARK]) {
        return None;
    }
    symbol(stop, at, end, stars, scene)?;
    let row = if end {
        132
    } else if at.y == TOP {
        JUDGEMENT
    } else {
        MECHANICS
    };
    let (x, anchor) = label_x(at.x, end);
    scene.text(Point { x, y: row }, anchor, stop.words, &[WAY_RAIL_WORDS]).then_some(())
}

fn hit(at: Point, index: usize, stops: &[Stop<'_>], scene: &mut Scene) -> Option<()> {
    let off = 27;
    let mut left = at.x.saturating_sub(off);
    let mut right = at.x.checked_add(off)?.min(WIDTH);
    if let Some(before) = index.checked_sub(1)
        && let Some(stop) = stops.get(before)
        && y(stop.mark) == at.y
    {
        left = left.max(midpoint(stop.x, at.x)?);
    }
    if let Some(stop) = stops.get(index.checked_add(1)?)
        && y(stop.mark) == at.y
    {
        right = right.min(midpoint(at.x, stop.x)?);
    }
    let (top, height) = if at.y == TOP { (26, 44) } else { (126, 51) };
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
        Mark::Bar if end => box_mark(scene, at, Point { x: 1, y: 10 }, Point { x: 3, y: 20 }, 1, styles),
        Mark::Bar => box_mark(scene, at, Point { x: 1, y: 11 }, Point { x: 2, y: 22 }, 1, styles),
        Mark::Agent if stars => {
            for x in [at.x.checked_sub(FAN_OFFSET)?, at.x.checked_add(FAN_OFFSET)?, at.x] {
                star(scene, Point { x, y: at.y }, FAN_RADIUS, styles)?;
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
