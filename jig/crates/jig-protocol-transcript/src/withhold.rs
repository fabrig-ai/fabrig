//! Withheld archive copies (`jig/docs/design/client/domain/client/conversations.md`, 2).
//! A turn's private parts belong to its task's requester
//! (`jig/docs/design/domain/engine/briefs.md`, 2.1).

use alloc::boxed::Box;
use skein_lib::{Intake, List, Set, stream::Read};
use skein_llm::{DocumentLimits, REPLAY_HEADER_BYTES, Replay};
use smith_transcript::Record;

use crate::{Limits, Undecodable, classify, decode_source, smith, summary};

/// What a turn shows its task's requester alone (domain/engine/briefs.md, 2.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Private {
    /// The brief section's title as runs' briefs render it; empty withholds no section.
    pub title: Box<[u8]>,
    /// The tools whose calls are withheld, by name.
    pub tools: List<Box<[u8]>>,
}

impl Private {
    /// Nothing withheld.
    #[must_use]
    pub fn none() -> Self {
        Self { title: Box::new([]), tools: List::with_capacity(0) }
    }
}

/// The one line a withheld part becomes.
pub const WITHHELD: &str = "Withheld: shown to its person alone.";

/// A read copy with private parts and replay summaries withheld, encoded as the current version.
pub fn withhold(limits: &Limits, bytes: &[u8], private: &Private) -> Result<Box<[u8]>, Undecodable> {
    withhold_within(limits, bytes, private, limits.bytes)
}

/// Scrub a physically admitted source before fitting its copy to a smaller carrier.
pub fn withhold_within(
    limits: &Limits,
    bytes: &[u8],
    private: &Private,
    carried: u32,
) -> Result<Box<[u8]>, Undecodable> {
    let source = decode_source(limits, bytes)?;
    let limits = &Limits { bytes: carried.min(limits.bytes), ..*limits };
    let ids = private_ids(&source, private);
    let mut parts = source;
    if let Some(system) = &mut parts.system
        && let Some(projected) = section(system, &private.title, limits.bytes.min(limits.smith.turn_system_some))?
    {
        *system = projected;
    }
    for message in parts.messages.iter_mut() {
        for block in message.blocks.iter_mut() {
            project_block(limits, block, private, &ids)?;
        }
    }
    let length = match parts.measure(&limits.smith) {
        Ok(length) => length,
        Err(problem) => return Err(classify(problem)),
    };
    if length > limits.bytes {
        return Err(Undecodable::TooLarge);
    }
    match parts.encode(&limits.smith) {
        Ok(bytes) => Ok(bytes),
        Err(problem) => Err(classify(problem)),
    }
}

fn private_ids(source: &smith::Turn, private: &Private) -> Set<Box<[u8]>> {
    let capacity = smith::CEILINGS
        .turn_messages
        .checked_mul(smith::CEILINGS.message_blocks)
        .expect("schema bounds the number of blocks");
    let mut ids = Set::with_capacity(capacity);
    for message in &source.messages {
        for block in &message.blocks {
            match block {
                smith::Block::Call(call) => {
                    if private_tool(private, call.name.as_ref()) {
                        ids.insert(Box::from(call.id.as_ref())).expect("at most one id per block");
                    }
                }
                smith::Block::Text(_)
                | smith::Block::Refusal(_)
                | smith::Block::Result(_)
                | smith::Block::Opaque(_) => {}
            }
        }
    }
    ids
}

fn private_tool(private: &Private, name: &[u8]) -> bool {
    for tool in &private.tools {
        if tool.as_ref() == name {
            return true;
        }
    }
    false
}

fn project_block(
    limits: &Limits,
    block: &mut smith::Block,
    private: &Private,
    ids: &Set<Box<[u8]>>,
) -> Result<(), Undecodable> {
    match block {
        smith::Block::Text(text) => {
            if let Some(projected) = section(&text.text, &private.title, limits.bytes.min(limits.smith.text_text))? {
                text.text = projected;
                text.replay = None;
            } else {
                scrub_attached(&mut text.replay);
            }
        }
        smith::Block::Call(call) => {
            if private_tool(private, &call.name) {
                call.input = Box::from(b"{}".as_slice());
                call.replay = None;
            } else {
                scrub_attached(&mut call.replay);
            }
        }
        smith::Block::Result(result) => {
            if ids.contains(result.id.as_ref()) {
                let error = summary::summarize(&result.returned).failed;
                result.returned = smith::Returned::Said(smith::Said { text: Box::from(WITHHELD.as_bytes()), error });
            }
        }
        smith::Block::Refusal(text) => scrub_attached(&mut text.replay),
        smith::Block::Opaque(opaque) => {
            // No optional field in this layout. Keep the block's position, not unreadable bytes.
            opaque.bytes = scrub(&opaque.bytes).unwrap_or_default();
        }
    }
    Ok(())
}

fn scrub_attached(attached: &mut Option<smith::Replay>) {
    if let Some(mut replay) = attached.take()
        && let Some(bytes) = scrub(&replay.bytes)
    {
        replay.bytes = bytes;
        *attached = Some(replay);
    }
}

fn scrub(envelope: &[u8]) -> Option<Box<[u8]>> {
    // The turn decoder already bounds the envelope. Neither admission nor rebuilding
    // may use more bytes than this field held. Use the native profiles' nesting bound.
    let bytes = u32::try_from(envelope.len()).ok()?.checked_sub(REPLAY_HEADER_BYTES)?;
    let limits = DocumentLimits { bytes, strings: bytes, tokens: bytes, depth: 32 };
    Replay::from_bytes(envelope, &limits).ok()?.without_reasoning_summary(&limits).ok()?.to_bytes(&limits).ok()
}

fn heading(line: &[u8], title: &[u8]) -> bool {
    !title.is_empty() && line.strip_prefix(b"## ") == Some(title)
}

fn private_line(line: &[u8]) -> bool {
    if line.is_empty() || line == b"None kept." {
        return true;
    }
    let mut digits = 0_usize;
    for byte in line {
        if !byte.is_ascii_digit() {
            break;
        }
        digits = digits.checked_add(1).expect("digit count within line");
    }
    digits > 0 && line.get(digits..).expect("digits within line").starts_with(b". ")
}

fn section(bytes: &[u8], title: &[u8], bound: u32) -> Result<Option<Box<[u8]>>, Undecodable> {
    if title.is_empty() {
        return Ok(None);
    }
    let mut found = false;
    let mut output = Intake::with_capacity(bound);
    let mut skipping = false;
    let mut start = 0;
    for end in 0..=bytes.len() {
        let newline = bytes.get(end) == Some(&b'\n');
        if !newline && end != bytes.len() {
            continue;
        }
        if start == bytes.len() {
            break;
        }
        let bare = bytes.get(start..end).expect("line positions within text");
        let next = end.checked_add(usize::from(newline)).expect("line ending within text");
        let line = bytes.get(start..next).expect("line ending within text");
        let prefix = bytes.get(..start).expect("line start within text");
        start = next;
        if skipping && private_line(bare) {
            continue;
        }
        skipping = heading(bare, title);
        if skipping && !found {
            append(&mut output, prefix)?;
            found = true;
        }
        if !found {
            continue;
        }
        append(&mut output, line)?;
        if skipping {
            if !newline {
                append(&mut output, b"\n")?;
            }
            append(&mut output, b"\n")?;
            append(&mut output, WITHHELD.as_bytes())?;
            append(&mut output, b"\n\n")?;
        }
    }
    if !found {
        return Ok(None);
    }
    let length = output.len();
    Ok(Some(output.meet(Read::Fill(length)).expect("projected text is buffered")))
}

fn append(output: &mut Intake, bytes: &[u8]) -> Result<(), Undecodable> {
    match output.append(bytes) {
        Ok(()) => Ok(()),
        Err(skein_lib::Overflow) => Err(Undecodable::TooLarge),
    }
}
