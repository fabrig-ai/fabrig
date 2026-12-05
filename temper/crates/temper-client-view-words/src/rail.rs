//! The settings rail's scene and its private drawing data
//! (temper/docs/design/client/pages/chat/conversation.md, 3).
use crate::{
    look, paths,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Reader, Writer, bytes::copy_of, usize_of};
use skein_ui::{DrawingKind, phrases::Hole, scene::Scene};
use temper_client_protocol_wire::v1 as wire;

mod labels;
mod layout;
mod topology;

pub const KIND: DrawingKind = DrawingKind { owner: look::owner(), kind: 1 };
const BAND_WORDS: u32 = 64;
const AXIS_WORDS: u32 = 32;
// Count, shared height and margin baselines, length-prefixed axis and band
// labels; then two flag bytes and the two length-prefixed labels per stop.
pub const DATA: u32 = 1 + 3 + 3 * (1 + AXIS_WORDS) + 3 + BAND_WORDS + paths::STOPS * (4 + paths::WORDS + paths::OVER);
// Up to eight marks per stop, a segment between neighbouring stops, the
// boundary, three axis labels, and the band and its caption.
pub const MARKS: u32 = 8 * paths::STOPS + (paths::STOPS - 1) + 6;
// Two cubics (31 bytes) and a four-stop fade per segment, three stars
// (42 bytes each) and two labels per stop, plus the band and axis text.
pub const SCENE_BYTES: u32 =
    (paths::STOPS - 1) * (31 + 24) + paths::STOPS * (3 * 42 + paths::WORDS + paths::OVER) + BAND_WORDS + 3 * AXIS_WORDS;

const NEEDED: u8 = 1;
const MANY: u8 = 2;
const GATHER: u8 = 4;
const MANY_GATHERED: u8 = 8;
const JOIN_BUILDS: u8 = 16;
const JOIN_GOALS: u8 = 32;
const JOIN_BUILDS_GATHERED: u8 = 64;
const FLAGS: u8 = NEEDED | MANY | GATHER | MANY_GATHERED | JOIN_BUILDS | JOIN_GOALS | JOIN_BUILDS_GATHERED;
const ALTERNATE: u8 = 128; // Shares the mark byte, not the topology flags.

struct Stop<'a> {
    mark: paths::Mark,
    flags: u8,
    alternate: bool,
    words: &'a [u8],
    over: &'a [u8],
}

/// The supplied path in the rail's drawing vocabulary. Only paths whose
/// words fit take part in the shared height and margin placement.
#[must_use]
pub fn data(path: &wire::BranchPath, all_paths: &[&wire::BranchPath], w: &Words) -> Option<Box<[u8]>> {
    let stops = path.stops.as_slice();
    let placement = labels::Placement::of(path)?;
    let mut extent = placement.extent;
    for other in all_paths {
        if let Some(other) = labels::Placement::of(other) {
            extent.include(other.extent);
        }
    }
    let axis =
        [w.say(Word::WayRailJudgement, &[]), w.say(Word::WayRailAuthority, &[]), w.say(Word::WayRailMechanics, &[])];
    let [judgement, _, mechanics] = &axis;
    let margins = extent.margins(judgement, mechanics)?;
    let topology = topology::Topology::of(path);
    let (first, end, band) = if let Some(band) = &topology.band {
        let mut recipe = copy_of(band.recipe);
        recipe.make_ascii_uppercase();
        (u8::try_from(band.first).ok()?, u8::try_from(band.end).ok()?, w.say(Word::WayRailBand, &[Hole::Name(recipe)]))
    } else {
        (0, 0, copy_of(b""))
    };
    let mut size = 7_usize.checked_add(band.len())?;
    for label in &axis {
        size = size.checked_add(1)?.checked_add(label.len())?;
    }
    for stop in stops {
        size = size.checked_add(4)?.checked_add(stop.words.len())?.checked_add(stop.over.len())?;
    }
    if size > usize_of(DATA) {
        return None;
    }
    let mut out = Writer::new(size);
    out.put(&[u8::try_from(stops.len()).ok()?]).ok()?;
    out.put(&margins).ok()?;
    for label in &axis {
        put_words(&mut out, label, AXIS_WORDS)?;
    }
    out.put(&[first, end]).ok()?;
    put_words(&mut out, &band, BAND_WORDS)?;
    for (index, stop) in stops.iter().enumerate() {
        let mark = match stop.actor {
            wire::Actor::Person => 0,
            wire::Actor::Agent => 1,
            wire::Actor::Code => 2,
            wire::Actor::Bar => 3,
        };
        let flags = topology.flags(index, stop);
        let alternate = if placement.alternate(index)? { ALTERNATE } else { 0 };
        out.put(&[mark | alternate, flags]).ok()?;
        put_words(&mut out, &stop.words, paths::WORDS)?;
        put_words(&mut out, &stop.over, paths::OVER)?;
    }
    Some(out.finish())
}

fn put_words(out: &mut Writer, bytes: &[u8], limit: u32) -> Option<()> {
    if bytes.len() > usize_of(limit) {
        return None;
    }
    out.put(&[u8::try_from(bytes.len()).ok()?]).ok()?;
    out.put(bytes).ok()
}

fn take_words<'a>(input: &mut Reader<'a>, limit: u32) -> Option<&'a [u8]> {
    let count = u32::from(input.u8()?);
    if count > limit {
        return None;
    }
    input.bytes(count)
}

/// False leaves the scene's readable fallback in place.
pub(crate) fn draw(data: &[u8], scene: &mut Scene) -> bool {
    if data.len() > usize_of(DATA) {
        return false;
    }
    render(data, scene).is_some()
}

fn render(data: &[u8], scene: &mut Scene) -> Option<()> {
    let mut input = Reader::new(data);
    let count = u32::from(input.u8()?);
    if count == 0 || count > paths::STOPS {
        return None;
    }
    let margins @ [height, judgement, mechanics] = [input.u8()?, input.u8()?, input.u8()?];
    if !(height == labels::HEIGHT || height == labels::TALL)
        || !(judgement == labels::JUDGEMENT || judgement == labels::JUDGEMENT_MARGIN)
        || !(mechanics == labels::MECHANICS || mechanics == 0)
    {
        return None;
    }
    let axis =
        [take_words(&mut input, AXIS_WORDS)?, take_words(&mut input, AXIS_WORDS)?, take_words(&mut input, AXIS_WORDS)?];
    let first = u32::from(input.u8()?);
    let end = u32::from(input.u8()?);
    let band = take_words(&mut input, BAND_WORDS)?;
    if (end == 0 && (first != 0 || !band.is_empty())) || (end != 0 && (first >= end || end > count || band.is_empty()))
    {
        return None;
    }
    let mut stops = skein_lib::List::with_capacity(count);
    for _ in 0..count {
        let byte = input.u8()?;
        let mark = match byte & !ALTERNATE {
            0 => paths::Mark::Person,
            1 => paths::Mark::Agent,
            2 => paths::Mark::Code,
            3 => paths::Mark::Bar,
            _ => return None,
        };
        let flags = input.u8()?;
        if flags & !FLAGS != 0 {
            return None;
        }
        let words = take_words(&mut input, paths::WORDS)?;
        let over = take_words(&mut input, paths::OVER)?;
        stops.push(Stop { mark, flags, alternate: byte & ALTERNATE != 0, words, over }).ok()?;
    }
    if !input.is_empty() {
        return None;
    }
    layout::paint(stops.as_slice(), [first, end], band, margins, axis, scene)
}
