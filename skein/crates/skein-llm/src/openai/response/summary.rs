//! Optional display in completed Responses replay (skein/docs/design/llm/vocabulary.md, 1).
//! Keep prose beside the mandatory receive path. Only the terminal can spend
//! spare compact and encoded replay room, after every ordinary block fits.
use super::reasoning;
use crate::openai::{Json, Limits, json};
use crate::{Block, DocumentLimits, Provider, REASONING_SUMMARY_BYTES};
use alloc::boxed::Box;
use skein_json::{Compact, Document, Kind, document, writer};
use skein_lib::{List, Map, bytes, len_u64, usize_of};

const TYPE: &[u8] = b"type";
const TEXT: &[u8] = b"text";
const KIND: &[u8] = b"summary_text";
// One canonical nonempty entry per item: start, key/value twice, end.
const ENTRY_TOKENS: u32 = 6;
const ENTRY_TEXT: u32 = 20; // type + summary_text + text

/// The collector returns the empty-list projection and a separate candidate.
/// The event itself must still have spare record and decoded-text room.
pub(crate) fn event_supplement(text: Box<[u8]>, base: &Document, limits: &Limits) -> Box<[u8]> {
    if text.is_empty() {
        return text;
    }
    let room = limits.retained.saturating_sub(base.text_len()).saturating_sub(ENTRY_TEXT);
    let room = usize_of(room.min(limits.strings).min(REASONING_SUMMARY_BYTES));
    if limits.tokens.saturating_sub(base.len()) < ENTRY_TOKENS || usize_of(limits.strings) < KIND.len() {
        return Box::new([]);
    }
    if text.len() <= room {
        return text;
    }
    bytes::copy_of(bytes::utf8_prefix(&text, room))
}

#[derive(Debug)]
pub(crate) struct Store {
    by_item: Map<u32, Box<[u8]>>,
    runs: Map<u32, u32>, // completion block ordinal -> first provider output index
    held: u32,
}

fn candidates(limits: &Limits) -> u32 {
    // With at least one display byte and one separator per entry, at most
    // this many ordered candidates can cover the ceiling and its lookahead.
    let display = REASONING_SUMMARY_BYTES.checked_div(2).expect("constant divisor").saturating_add(1);
    limits.tokens.min(display)
}

impl Store {
    pub(crate) fn new(limits: &Limits) -> Store {
        Store {
            by_item: Map::with_capacity(candidates(limits)),
            runs: Map::with_capacity(limits.output_items),
            held: 0,
        }
    }

    pub(super) fn keep(&mut self, index: u32, text: Box<[u8]>) {
        if text.is_empty() || self.by_item.capacity() == 0 {
            return;
        }
        let price = held(&text);
        if self.by_item.len() == self.by_item.capacity() {
            let (last, _) = self.by_item.last().expect("full store");
            if index > *last {
                return;
            }
            let last = *last;
            self.evict(last);
        }
        // Item completions need not arrive in order. Prefer the earlier
        // indexes, retaining the whole item crossing the display allowance
        // so the terminal can cut it at a UTF-8 boundary.
        assert!(self.by_item.insert(index, text).expect("room for candidate").is_none(), "one completed item");
        self.held = self.held.checked_add(price).expect("bounded optional candidates");
        for _candidate in 0..self.by_item.len() {
            let Some((last, text)) = self.by_item.last() else { break };
            if self.held.saturating_sub(held(text)) >= REASONING_SUMMARY_BYTES.saturating_add(1) {
                let last = *last;
                self.evict(last);
            } else {
                break;
            }
        }
    }

    fn evict(&mut self, index: u32) {
        let removed = self.by_item.remove(&index).expect("held candidate");
        self.held = self.held.checked_sub(held(&removed)).expect("charged candidate");
    }

    pub(super) fn run(&mut self, block: u32, first: u32, last: u32) {
        if self.by_item.range(first..=last).next().is_some() {
            assert!(self.runs.insert(block, first).expect("bounded output parts").is_none(), "one emitted block");
        }
    }

    pub(crate) fn apply(&self, blocks: &mut [Block], mandatory: u64, limits: &Limits) {
        if self.runs.is_empty() {
            return;
        }
        let Some(encoded) = encoded_room(blocks, limits) else { return };
        let mut room = Room {
            display: REASONING_SUMMARY_BYTES,
            encoded,
            compact: u64::from(limits.receiving).saturating_sub(mandatory),
        };
        for (ordinal, block) in blocks.iter_mut().enumerate() {
            if room.display == 0 || room.compact == 0 || room.encoded == 0 {
                break;
            }
            let ordinal = u32::try_from(ordinal).expect("bounded output parts");
            if let Some(first) = self.runs.get(&ordinal)
                && let Block::Reasoning { replay } = block
                && replay.provider == Provider::OpenAi
                && let Some(base) = price(replay.value.view(), limits)
            {
                let mut next = room;
                if let Some(enriched) = self.enrich(&replay.value, *first, &mut next, base, limits) {
                    replay.value = enriched;
                    room = next;
                } else if next.display == 0 && next.compact == room.compact {
                    // The next code point crossed the global display ceiling,
                    // even though this run needed no compact replacement.
                    break;
                }
            }
        }
    }

    fn enrich(&self, value: &Json, first: u32, room: &mut Room, base: u32, limits: &Limits) -> Option<Json> {
        let mut patches = List::with_capacity(self.by_item.len());
        let mut token_room = limits.tokens.checked_sub(value.document().len())?;
        let mut wire_room = u64::from(limits.skip.checked_sub(base)?);
        let mut next = 0;
        for ordinal in 0..json::len(value.view()) {
            let Some(item) = reasoning::replay_item(value, &mut next).ok()? else { break };
            let index = first.checked_add(ordinal)?;
            let Some(text) = self.by_item.get(&index) else { continue };
            let at = empty_list_end(item)?;
            let joined = u32::from(room.display < REASONING_SUMMARY_BYTES);
            let prefix = bytes::utf8_prefix(text, usize_of(room.display.saturating_sub(joined)));
            if prefix.is_empty() {
                room.display = 0;
                break;
            }
            let length = u32::try_from(prefix.len()).ok()?;
            let encoded = entry_price(prefix)?;
            let compact =
                List::<Compact>::price(ENTRY_TOKENS)?.checked_add(u64::from(ENTRY_TEXT.checked_add(length)?))?;
            if token_room < ENTRY_TOKENS || room.compact < compact || room.encoded < encoded || wire_room < encoded {
                continue;
            }
            let item_bytes = price(item, limits)?;
            if u64::from(limits.reasoning.saturating_sub(item_bytes)) < encoded {
                // The raw item cap bounds optional encoding, not the base
                // item, whose existing limit is on decoded ciphertext.
                continue;
            }
            patches.push(Patch { at, index, length }).expect("at most one patch per candidate");
            token_room = token_room.checked_sub(ENTRY_TOKENS)?;
            wire_room = wire_room.checked_sub(encoded)?;
            room.encoded = room.encoded.checked_sub(encoded)?;
            room.compact = room.compact.checked_sub(compact)?;
            room.display = room.display.checked_sub(joined.checked_add(length)?)?;
            if prefix.len() < text.len() || room.display == 0 {
                room.display = 0;
                break;
            }
        }
        if patches.is_empty() {
            return None;
        }
        let base = value.document();
        let tokens = limits.tokens.checked_sub(token_room)?;
        let mut text = base.text_len();
        for patch in &patches {
            text = text.checked_add(ENTRY_TEXT.checked_add(patch.length)?)?;
        }
        let mut out = CompactCopy { text: List::allocated(text), records: List::allocated(tokens) };
        let mut patches = patches.iter();
        let mut patch = patches.next();
        for index in 0..base.len() {
            if let Some(edit) = patch
                && edit.at == index
            {
                let text = self.by_item.get(&edit.index)?.get(..usize_of(edit.length))?;
                out.entry(text)?;
                patch = patches.next();
            }
            let record = base.token(index)?;
            out.push(record.kind, base.text(record)?)?;
        }
        let document =
            Document::from_parts(out.text.into_boxed(), out.records.into_boxed(), &document::Limits { tokens, text })
                .ok()?;
        Json::from_document(document, &limits.document()).ok()
    }
}

fn held(text: &[u8]) -> u32 {
    u32::try_from(text.len()).expect("display cap fits u32").saturating_add(1)
}

#[derive(Clone, Copy)]
struct Room {
    display: u32,
    encoded: u64,
    compact: u64,
}

/// The same raw encoding that the replay envelope will hold, excluding its
/// seven-byte header. Include even unknown items, and the comma and bracket
/// bytes joining a run. Native admission charges the known objects alone.
fn encoded_room(blocks: &[Block], limits: &Limits) -> Option<u64> {
    let mut room = reasoning::share(limits);
    for block in blocks {
        if let Block::Reasoning { replay } = block {
            room = room.checked_sub(u64::from(price(replay.value.view(), limits)?))?;
        }
    }
    Some(room)
}

fn price(view: (&Document, json::Span), limits: &Limits) -> Option<u32> {
    let mut measure = writer::Encoder::measure(&limits.writer_limits());
    json::write_view(&mut measure, view);
    measure.measured().ok()
}

fn entry_price(text: &[u8]) -> Option<u64> {
    let mut measure = writer::Encoder::measure(&writer::Limits { depth: 1, length: u32::MAX });
    measure.object_start();
    measure.key(TYPE);
    measure.string(KIND);
    measure.key(TEXT);
    measure.string(text);
    measure.object_end();
    Some(u64::from(measure.measured().ok()?))
}

fn empty_list_end(item: (&Document, json::Span)) -> Option<u32> {
    let summary = json::reported_field(item, b"summary")?;
    if json::kind(summary, 0) != Some(Kind::ArrayStart) || json::len(summary) != 2 {
        return None;
    }
    json::offset(summary).checked_add(1)
}

#[derive(Debug)]
struct Patch {
    at: u32,
    index: u32,
    length: u32,
}

struct CompactCopy {
    text: List<u8>,
    records: List<Compact>,
}

impl CompactCopy {
    fn push(&mut self, kind: Kind, bytes: &[u8]) -> Option<()> {
        let start = match kind {
            Kind::Key | Kind::String | Kind::Number => self.text.len(),
            Kind::ObjectStart
            | Kind::ObjectEnd
            | Kind::ArrayStart
            | Kind::ArrayEnd
            | Kind::Long
            | Kind::True
            | Kind::False
            | Kind::Null => 0,
        };
        for &byte in bytes {
            self.text.push(byte).ok()?;
        }
        self.records.push(Compact { kind, start, len: u32::try_from(bytes.len()).ok()? }).ok()
    }

    fn entry(&mut self, text: &[u8]) -> Option<()> {
        for (kind, bytes) in [
            (Kind::ObjectStart, b"".as_slice()),
            (Kind::Key, TYPE),
            (Kind::String, KIND),
            (Kind::Key, TEXT),
            (Kind::String, text),
            (Kind::ObjectEnd, b""),
        ] {
            self.push(kind, bytes)?;
        }
        Some(())
    }
}

fn patch_room(limits: &Limits) -> Option<u64> {
    List::<Patch>::price(candidates(limits))
}

/// The in-call matcher can use the terminal patch list's scratch, within
/// the receiving reservation. It is dropped before patching replay.
pub(crate) fn match_room(limits: &Limits) -> u64 {
    patch_room(limits).unwrap_or(0).min(u64::from(limits.receiving))
}

/// Optional state, including one simultaneous replacement replay at the
/// terminal. The selected event, tokenizer and mandatory completion have
/// their own prices; no encoded replay copy is built by augmentation.
pub(crate) fn bound(limits: &Limits) -> Option<u64> {
    let items = candidates(limits);
    let text = len_u64(usize_of(REASONING_SUMMARY_BYTES)).checked_mul(3)?.checked_add(3)?;
    Map::<u32, Box<[u8]>>::price(items)?
        .checked_add(Map::<u32, u32>::price(limits.output_items)?)?
        .checked_add(text)?
        .checked_add(patch_room(limits)?)?
        .checked_add(u64::from(limits.receiving))?
        .checked_add(crate::document::document_bound(&DocumentLimits { bytes: 0, tokens: 0, ..limits.document() })?)
}
