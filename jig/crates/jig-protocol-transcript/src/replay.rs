//! Bounded replay projection on an admitted carrier (client/domain/client/conversations.md, 2).
use alloc::boxed::Box;
use skein_lib::Reader;
use skein_llm::{DocumentLimits, Provider, REPLAY_HEADER_BYTES, Replay};
use smith_transcript::{Record, v8 as smith};

pub(super) fn limits(envelope: &[u8]) -> Option<DocumentLimits> {
    // The carrier bounds the envelope; the native profiles bound nesting.
    let bytes = u32::try_from(envelope.len()).ok()?.checked_sub(REPLAY_HEADER_BYTES)?;
    Some(DocumentLimits { bytes, strings: bytes, tokens: bytes, depth: 32 })
}

pub(super) fn ordinary_envelope(envelope: &[u8]) -> Option<Box<[u8]>> {
    let limits = limits(envelope)?;
    let replay = Replay::from_bytes(envelope, &limits).ok()?;
    if replay.provider != Provider::OpenAi {
        return None;
    }
    let (copy, cleared) = replay.ordinary_reasoning_bytes(&limits).ok()?;
    if cleared && copy.len() < envelope.len() { Some(copy) } else { None }
}

pub(super) fn ordinary_turn(bytes: &[u8], limits: &smith::Limits) -> Option<Box<[u8]>> {
    let source = smith::Limits { opaque_bytes: smith::CEILINGS.opaque_bytes, ..*limits };
    let mut turn = smith::Turn::decode(&source, &mut Reader::new(bytes)).ok()?;
    let mut cleared = false;
    for message in turn.messages.iter_mut() {
        for block in message.blocks.iter_mut() {
            match block {
                smith::Block::Opaque(opaque) => {
                    if let Some(copy) = ordinary_envelope(&opaque.bytes) {
                        opaque.bytes = copy;
                        cleared = true;
                    }
                }
                smith::Block::Text(_) | smith::Block::Refusal(_) | smith::Block::Call(_) | smith::Block::Result(_) => {}
            }
        }
    }
    if cleared { turn.encode(limits).ok() } else { None }
}
