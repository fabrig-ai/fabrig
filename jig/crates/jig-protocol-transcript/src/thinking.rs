//! Optional activity projection (jig/docs/design/client/domain/client/conversations.md, 2).
use jig_client_domain::contract::{Block, Message, Speaker, Text};
use skein_lib::{Intake, List, bytes::utf8_prefix, stream::Read, usize_of};
use skein_llm::{DocumentLimits, REASONING_SUMMARY_BYTES, REPLAY_HEADER_BYTES, Replay};
use smith_transcript::v8 as smith;

pub(super) fn prepend(source: &smith::Turn, messages: &mut List<Message>, blocks: u32, text: u32) {
    let bound = text.min(REASONING_SUMMARY_BYTES);
    if bound == 0 {
        return;
    }
    for message in messages.iter_mut() {
        if message.speaker != Speaker::Assistant {
            continue;
        }
        if message.blocks.len() < blocks
            && let Some(summary) = collect(source, bound)
        {
            let count = message.blocks.len().checked_add(1).expect("one spare block");
            let old = core::mem::replace(&mut message.blocks, List::with_capacity(count));
            message.blocks.push(Block::Thinking(summary)).expect("reserved display block");
            for block in old.into_boxed() {
                message.blocks.push(block).expect("ordinary blocks still fit");
            }
        }
        return;
    }
}

fn collect(source: &smith::Turn, bound: u32) -> Option<Text> {
    let mut output = Intake::with_capacity(bound);
    'messages: for message in &source.messages {
        if message.role != smith::Role::Assistant {
            continue;
        }
        for block in &message.blocks {
            if let Some(envelope) = envelope(block)
                && !append(envelope, bound, &mut output)
            {
                break 'messages;
            }
        }
    }
    let length = output.len();
    if length == 0 {
        return None;
    }
    Text::new(output.meet(Read::Fill(length))?, bound).ok()
}

fn envelope(block: &smith::Block) -> Option<&[u8]> {
    match block {
        smith::Block::Opaque(block) => Some(&block.bytes),
        smith::Block::Text(block) | smith::Block::Refusal(block) => Some(&block.replay.as_ref()?.bytes),
        smith::Block::Call(block) => Some(&block.replay.as_ref()?.bytes),
        smith::Block::Result(_) => None,
    }
}

fn replay_limits(envelope: &[u8]) -> Option<DocumentLimits> {
    // The carrier already bounded the whole envelope. Use the native profiles' nesting bound.
    let bytes = u32::try_from(envelope.len()).ok()?.checked_sub(REPLAY_HEADER_BYTES)?;
    Some(DocumentLimits { bytes, strings: bytes, tokens: bytes, depth: 32 })
}

// False when there is no room to carry any more of the joined UTF-8 prefix.
fn append(envelope: &[u8], bound: u32, output: &mut Intake) -> bool {
    let separator = u32::from(!output.is_empty());
    let room = bound.saturating_sub(output.len()).saturating_sub(separator);
    if room == 0 {
        return false;
    }
    let Some(limits) = replay_limits(envelope) else { return true };
    let Ok(replay) = Replay::from_bytes(envelope, &limits) else { return true };
    let summary = replay.reasoning_summary(REASONING_SUMMARY_BYTES);
    if summary.is_empty() {
        return true;
    }
    let prefix = utf8_prefix(&summary, usize_of(room));
    if prefix.is_empty() {
        return false;
    }
    if separator > 0 {
        output.append(b"\n").expect("separator priced");
    }
    output.append(prefix).expect("prefix priced");
    prefix.len() == summary.len()
}
