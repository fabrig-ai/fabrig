//! Lossless rendering of completion requests in the world's replay trace
//! (smith/docs/design/testing.md, section 6).
//! Long resumed prompts can repeat large text blocks at successive boundaries.
//! For uniform byte lists, write the decimal spelling once and copy it in bulk.

use std::fmt::{self, Debug, Formatter};

use smith_domain::{
    Lower, Request,
    llm::{Block, Message, Prompt},
};

pub(super) struct Outgoing<'a>(pub &'a Request);

impl Debug for Outgoing<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            return self.0.fmt(f);
        }
        let Request::Lower(Lower::Complete {
            owner,
            name,
            grant,
            prompt,
            deadlines,
            max_completion_bytes,
            max_completion_blocks,
            max_failure_bytes,
            decoded_call_bytes,
        }) = self.0
        else {
            return self.0.fmt(f);
        };
        f.write_str("Lower(")?;
        f.debug_struct("Complete")
            .field("owner", owner)
            .field("name", name)
            .field("grant", grant)
            .field("prompt", &PromptTrace(prompt))
            .field("deadlines", deadlines)
            .field("max_completion_bytes", max_completion_bytes)
            .field("max_completion_blocks", max_completion_blocks)
            .field("max_failure_bytes", max_failure_bytes)
            .field("decoded_call_bytes", decoded_call_bytes)
            .finish()?;
        f.write_str(")")
    }
}

struct PromptTrace<'a>(&'a Prompt);

impl Debug for PromptTrace<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Prompt {
            purpose,
            asker,
            endpoint,
            affinity,
            model,
            effort,
            speed,
            system,
            tools,
            namespace,
            served,
            choice,
            messages,
            max_tokens,
        } = self.0;
        f.debug_struct("Prompt")
            .field("purpose", purpose)
            .field("asker", asker)
            .field("endpoint", endpoint)
            .field("affinity", affinity)
            .field("model", model)
            .field("effort", effort)
            .field("speed", speed)
            .field("system", &ByteList(system))
            .field("tools", tools)
            .field("namespace", namespace)
            .field("served", served)
            .field("choice", choice)
            .field("messages", &fmt::from_fn(|f| f.debug_list().entries(messages.iter().map(MessageTrace)).finish()))
            .field("max_tokens", max_tokens)
            .finish()
    }
}

struct MessageTrace<'a>(&'a Message);

impl Debug for MessageTrace<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Message { role, content } = self.0;
        f.debug_struct("Message")
            .field("role", role)
            .field("content", &fmt::from_fn(|f| f.debug_list().entries(content.iter().map(BlockTrace)).finish()))
            .finish()
    }
}

struct BlockTrace<'a>(&'a Block);

impl Debug for BlockTrace<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.0 {
            Block::Text { text, replay } => {
                f.debug_struct("Text").field("text", &ByteList(text)).field("replay", replay).finish()
            }
            Block::Refusal { text, replay } => {
                f.debug_struct("Refusal").field("text", &ByteList(text)).field("replay", replay).finish()
            }
            Block::Opaque { bytes } => f.debug_struct("Opaque").field("bytes", &ByteList(bytes)).finish(),
            Block::ToolCall { .. } | Block::ToolResult { .. } => self.0.fmt(f),
        }
    }
}

struct ByteList<'a>(&'a [u8]);

// A chunk large enough to use bulk slice comparisons rather than visiting
// every byte separately. Short lists keep the usual formatter.
const CHUNK: usize = 256;

fn uniform(bytes: &[u8]) -> Option<u8> {
    if bytes.len() < CHUNK {
        return None;
    }
    let &byte = bytes.first()?;
    let sample = [byte; CHUNK];
    let (chunks, rest) = bytes.as_chunks::<CHUNK>();
    if !chunks.iter().all(|chunk| *chunk == sample) {
        return None;
    }
    (rest == &sample[..rest.len()]).then_some(byte)
}

impl Debug for ByteList<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Some(byte) = uniform(self.0) else { return self.0.fmt(f) };
        let beginning = format!("{byte}, ").repeat(self.0.len() - 1);
        write!(f, "[{beginning}{byte}]")
    }
}

#[cfg(test)]
mod tests {
    use super::{ByteList, CHUNK};

    #[test]
    fn bulk_decimal_bytes_match_slice_debug_with_and_without_repetition() {
        const WITH_REMAINDER: usize = CHUNK + 1;
        let mut mixed = vec![12; WITH_REMAINDER];
        *mixed.last_mut().expect("remainder byte") = 255;
        for bytes in [vec![0; CHUNK], vec![12; WITH_REMAINDER], vec![255; WITH_REMAINDER], mixed] {
            assert_eq!(format!("{:?}", ByteList(&bytes)), format!("{bytes:?}"));
        }
    }
}
