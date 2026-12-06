//! A path's drawing and textual fallback (temper/docs/design/client/pages/chat/conversation.md, 3).

use skein_lib::{List, Reader, Writer, usize_of};
use skein_ui::{Builder, DrawingKind, Role, Run};

mod layout;
pub use layout::draw;

/// Who acts at a stop, for the drawing alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Person,
    Agent,
    Code,
    Bar,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stop<'a> {
    pub mark: Mark,
    pub words: &'a [u8],
    pub needed: bool,
    pub over: &'a [u8],
}

/// temper's drawing kind for a path.
pub const KIND: DrawingKind = DrawingKind { owner: crate::look::owner(), kind: 0 };
pub const STOPS: u32 = 32;
pub const WORDS: u32 = 64;
pub const OVER: u32 = 16;
// The two-byte tag of a reply's non-interactive path.
const STATIC_PATH: [u8; 2] = [0, 255];
/// Count and static path tag (3), then 32 × (mark, needed, words length, 64 words bytes,
/// over length, 16 over bytes): 3 + 32 × 84 = 2691.
pub const DATA: u32 = 2691;
/// Boundary, base and two rises (4), up to three marks per stop (32 × 3).
pub const MARKS: u32 = 100;
/// 31 joins × (two whole cubics (18 each) + moved base segment (10)),
/// 32 × (star (42), words (64), over (16)), and two fades.
pub const SCENE_BYTES: u32 = 5330_u32
    .checked_add(skein_ui::scene::fade_bytes(3).expect("three fade stops").checked_mul(2).expect("two rises"))
    .expect("bounded path scene");

/// Refused before changing the builder; builder capacities remain its caller's contract.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    Stops,
    Words,
    Over,
}

/// Add a path to the tree: the drawing, with its fallback children.
pub fn path(builder: &mut Builder, label: &[u8], stops: &[Stop<'_>]) -> Result<(), Problem> {
    let data = encode(stops)?;
    builder.drawing(KIND, label, data.as_slice(), DATA);
    builder.style(crate::look::WAYS_PATH);
    builder.open(Role::List);
    builder.name(label);
    for stop in stops {
        let actor: &[u8] = match stop.mark {
            Mark::Person => b", a person",
            Mark::Agent => b", an agent",
            Mark::Code => b", code",
            Mark::Bar => b", a branch",
        };
        let needed: &[u8] = if stop.needed { b", when needed" } else { b"" };
        let over_room = if stop.over.is_empty() { 0 } else { stop.over.len().checked_add(3).expect("bounded over") };
        let size = stop
            .words
            .len()
            .checked_add(actor.len())
            .expect("bounded actor")
            .checked_add(needed.len())
            .expect("bounded needed")
            .checked_add(over_room)
            .expect("bounded fallback words");
        let mut words = Writer::new(size);
        words.put(stop.words).expect("counted stop words");
        words.put(actor).expect("counted actor words");
        words.put(needed).expect("counted needed words");
        if !stop.over.is_empty() {
            words.put(b" (").expect("counted opening bracket");
            words.put(stop.over).expect("counted over words");
            words.put(b")").expect("counted closing bracket");
        }
        let words = words.finish();
        builder.open(Role::Item);
        builder.name(&words);
        builder.open(Role::Text);
        builder.text(Run::Plain, &words);
        builder.close();
        builder.close();
    }
    builder.close();
    builder.close();
    Ok(())
}

fn encode(stops: &[Stop<'_>]) -> Result<List<u8>, Problem> {
    if stops.is_empty() || stops.len() > usize_of(STOPS) {
        return Err(Problem::Stops);
    }
    let mut size = 3_usize;
    for stop in stops {
        if stop.words.is_empty() || stop.words.len() > usize_of(WORDS) {
            return Err(Problem::Words);
        }
        if stop.over.len() > usize_of(OVER) || (stop.mark == Mark::Bar && !stop.over.is_empty()) {
            return Err(Problem::Over);
        }
        if stop.mark == Mark::Bar && stop.needed {
            return Err(Problem::Stops);
        }
        size = size
            .checked_add(4)
            .expect("bounded stop header")
            .checked_add(stop.words.len())
            .expect("bounded words")
            .checked_add(stop.over.len())
            .expect("bounded path");
    }
    let mut writer = Writer::new(size);
    writer.put(&[u8::try_from(stops.len()).expect("bounded stop count")]).expect("counted stop count");
    writer.put(&STATIC_PATH).expect("counted static path tag");
    for stop in stops {
        let mark = match stop.mark {
            Mark::Person => 0,
            Mark::Agent => 1,
            Mark::Code => 2,
            Mark::Bar => 3,
        };
        writer
            .put(&[mark, u8::from(stop.needed), u8::try_from(stop.words.len()).expect("bounded words")])
            .expect("counted stop header");
        writer.put(stop.words).expect("counted stop words");
        writer.put(&[u8::try_from(stop.over.len()).expect("bounded over")]).expect("counted over length");
        writer.put(stop.over).expect("counted over bytes");
    }
    Ok(List::from_boxed(writer.finish()))
}

fn decode(data: &[u8]) -> Option<List<Stop<'_>>> {
    if data.len() > usize_of(DATA) {
        return None;
    }
    let mut reader = Reader::new(data);
    let count = u32::from(reader.u8()?);
    if count == 0 || count > STOPS || reader.bytes(2)? != STATIC_PATH {
        return None;
    }
    let mut stops = List::with_capacity(count);
    for _ in 0..count {
        let tag = reader.u8()?;
        let mark = if tag == 0 {
            Mark::Person
        } else if tag == 1 {
            Mark::Agent
        } else if tag == 2 {
            Mark::Code
        } else if tag == 3 {
            Mark::Bar
        } else {
            return None;
        };
        let needed = reader.u8()?;
        if needed > 1 || (mark == Mark::Bar && needed != 0) {
            return None;
        }
        let length = u32::from(reader.u8()?);
        if length == 0 || length > WORDS {
            return None;
        }
        let words = reader.bytes(length)?;
        let length = u32::from(reader.u8()?);
        if length > OVER || (mark == Mark::Bar && length != 0) {
            return None;
        }
        stops.push(Stop { mark, words, needed: needed == 1, over: reader.bytes(length)? }).ok()?;
    }
    reader.is_empty().then_some(stops)
}

/// temper's draw: its own kind, else skein's flows.
pub fn draw_any(kind: DrawingKind, data: &[u8], width: u16, height: u16, scene: &mut skein_ui::scene::Scene) -> bool {
    if kind == crate::rail::KIND {
        crate::rail::draw(data, scene)
    } else if kind.owner == crate::look::owner() {
        draw(kind, data, width, height, scene)
    } else {
        skein_ui::flow::draw(kind, data, width, height, scene)
    }
}
