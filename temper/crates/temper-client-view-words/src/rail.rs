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
// Count, three axis labels, and the band's two coordinates and label;
// then a coordinate, two flag bytes and one length-prefixed label per stop.
pub const DATA: u32 = 1 + 3 * (1 + AXIS_WORDS) + 5 + BAND_WORDS + paths::STOPS * (5 + paths::WORDS);
// Up to seven marks per stop, a segment between neighbouring stops, the
// boundary, three axis labels, and the band and its caption.
pub const MARKS: u32 = 7 * paths::STOPS + (paths::STOPS - 1) + 6;
// Move, cubic, line, cubic (5 + 13 + 5 + 13 bytes) and a four-stop fade
// per segment, three stars (42 bytes each) and one label per stop.
pub const SCENE_BYTES: u32 =
    (paths::STOPS - 1) * (36 + 24) + paths::STOPS * (3 * 42 + paths::WORDS) + BAND_WORDS + 3 * AXIS_WORDS;

const NEEDED: u8 = 1;
const MANY: u8 = 2;
const GATHER: u8 = 4;
const MANY_GATHERED: u8 = 8;
const JOIN_BUILDS: u8 = 16;
const JOIN_GOALS: u8 = 32;
const JOIN_BUILDS_GATHERED: u8 = 64;
const FLAGS: u8 = NEEDED | MANY | GATHER | MANY_GATHERED | JOIN_BUILDS | JOIN_GOALS | JOIN_BUILDS_GATHERED;

struct Stop<'a> {
    x: u16,
    mark: paths::Mark,
    flags: u8,
    words: &'a [u8],
}

/// The supplied path in the rail's drawing vocabulary, if its words fit.
#[must_use]
pub fn data(path: &wire::BranchPath, w: &Words) -> Option<Box<[u8]>> {
    let stops = path.stops.as_slice();
    let axis =
        [w.say(Word::WayRailJudgement, &[]), w.say(Word::WayRailAuthority, &[]), w.say(Word::WayRailMechanics, &[])];
    let topology = topology::Topology::of(path);
    let [judgement, authority, mechanics] = &axis;
    let placement = labels::Placement::of(path, topology.band.as_ref(), [judgement, authority, mechanics])?;
    let band = if let Some(band) = &topology.band {
        let mut recipe = copy_of(band.recipe);
        recipe.make_ascii_uppercase();
        w.say(Word::WayRailBand, &[Hole::Name(recipe)])
    } else {
        copy_of(b"")
    };
    let mut size = 6_usize.checked_add(band.len())?;
    for label in &axis {
        size = size.checked_add(1)?.checked_add(label.len())?;
    }
    for stop in stops {
        size = size.checked_add(5)?.checked_add(stop.words.len())?;
    }
    if size > usize_of(DATA) {
        return None;
    }
    let mut out = Writer::new(size);
    out.put(&[u8::try_from(stops.len()).ok()?]).ok()?;
    for label in &axis {
        put_words(&mut out, label, AXIS_WORDS)?;
    }
    for x in placement.band {
        out.put(&x.to_be_bytes()).ok()?;
    }
    put_words(&mut out, &band, BAND_WORDS)?;
    for (index, stop) in stops.iter().enumerate() {
        let mark = match stop.actor {
            wire::Actor::Person => 0,
            wire::Actor::Agent => 1,
            wire::Actor::Code => 2,
            wire::Actor::Bar => 3,
        };
        let flags = topology.flags(index, stop);
        let x = placement.positions.get(u32::try_from(index).ok()?)?;
        out.put(&x.to_be_bytes()).ok()?;
        out.put(&[mark, flags]).ok()?;
        put_words(&mut out, &stop.words, paths::WORDS)?;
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
    let axis =
        [take_words(&mut input, AXIS_WORDS)?, take_words(&mut input, AXIS_WORDS)?, take_words(&mut input, AXIS_WORDS)?];
    let edges @ [left, right] = [input.u16()?, input.u16()?];
    let band = take_words(&mut input, BAND_WORDS)?;
    if (right == 0 && (left != 0 || !band.is_empty()))
        || (right != 0 && (left >= right || right > layout::FINAL || band.is_empty()))
    {
        return None;
    }
    let mut stops = skein_lib::List::with_capacity(count);
    let mut previous: Option<u16> = None;
    for _ in 0..count {
        let x = input.u16()?;
        if !(layout::FIRST..=layout::FINAL).contains(&x) {
            return None;
        }
        if let Some(before) = previous
            && x.checked_sub(before)? < layout::SLOPE
        {
            return None;
        }
        previous = Some(x);
        let mark = match input.u8()? {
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
        stops.push(Stop { x, mark, flags, words }).ok()?;
    }
    if !input.is_empty() {
        return None;
    }
    layout::paint(stops.as_slice(), edges, band, axis, scene)
}
