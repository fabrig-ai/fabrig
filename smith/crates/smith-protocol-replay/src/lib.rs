//! Display-free copies for resume (smith/docs/design/protocol/transcript.md, section 4).
//! This codec helper keeps no state and knows no endpoints or storage policy.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::boxed::Box;
use skein_lib::Reader;
use skein_llm::{DocumentLimits, Provider, REPLAY_HEADER_BYTES, Replay};
use smith_transcript::v8::{Block, CEILINGS, Limits, Record, Turn};

// Both native dialects admit replay with a depth of 32.
const DEPTH: u32 = 32;

/// The source limits for a resume copy. The carrier must already be bounded;
/// the generated opaque ceiling admits the old display bytes, but the
/// configured opaque allowance applies to the turn that will be retained.
#[must_use]
pub const fn source_limits(limits: &Limits) -> Limits {
    Limits { opaque_bytes: CEILINGS.opaque_bytes, ..*limits }
}

/// Return a strictly shorter current-layout turn body with Responses reasoning
/// summaries cleared. Other data retain their values and order. The caller
/// must admit the original under its physical carrier limits first. `None`
/// means keep the original and its usual validation; it does not withhold data.
#[must_use]
pub fn without_reasoning_summaries(bytes: &[u8], limits: &Limits) -> Option<Box<[u8]>> {
    let mut turn = Turn::decode(&source_limits(limits), &mut Reader::new(bytes)).ok()?;
    let mut changed = false;
    for message in turn.messages.iter_mut() {
        for block in message.blocks.iter_mut() {
            match block {
                Block::Opaque(opaque) => {
                    if let Some(copy) = without_reasoning_summary(&opaque.bytes) {
                        opaque.bytes = copy;
                        changed = true;
                    }
                }
                Block::Text(_) | Block::Refusal(_) | Block::Call(_) | Block::Result(_) => {}
            }
        }
    }
    if !changed {
        return None;
    }
    let copy = turn.encode(limits).ok()?;
    if copy.len() < bytes.len() { Some(copy) } else { None }
}

/// Return a shorter replay envelope with its reasoning summary cleared.
/// The original envelope must already be admitted by its carrier.
#[must_use]
pub fn without_reasoning_summary(bytes: &[u8]) -> Option<Box<[u8]>> {
    let size = u32::try_from(bytes.len()).ok()?.checked_sub(REPLAY_HEADER_BYTES)?;
    // One envelope at a time: its admitted length also bounds its decoded
    // strings and token count. The same caps hold across clearing and writing.
    let limits = DocumentLimits { bytes: size, strings: size, tokens: size, depth: DEPTH };
    let replay = Replay::from_bytes(bytes, &limits).ok()?;
    if replay.provider != Provider::OpenAi {
        return None;
    }
    // Re-encoding whitespace or escapes alone is not a summary saving.
    let original = replay.value.clone();
    let cleared = replay.without_reasoning_summary(&limits).ok()?;
    if cleared.value == original {
        return None;
    }
    drop(original);
    let copy = cleared.to_bytes(&limits).ok()?;
    if copy.len() < bytes.len() { Some(copy) } else { None }
}

#[cfg(test)]
mod tests;
