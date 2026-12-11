//! Committed turns use the engine's transcript codec (client/domain/contract/README.md, 8).
use super::{List, bytes, c, problem, w};
use smith_transcript::Record;
use smith_transcript::v8 as t;

pub(super) fn turn_bytes(value: &c::TurnRead) -> Result<w::TurnBytes, w::Problem> {
    let bytes = match value {
        c::TurnRead::Decoded(value) => turn(value)?,
        c::TurnRead::Undecodable { why: c::TurnProblem::Version { found } } => found.to_be_bytes().into(),
        c::TurnRead::Undecodable { why: c::TurnProblem::Malformed } => Box::new([]),
        c::TurnRead::Undecodable { why: c::TurnProblem::TooLarge { bytes } } => {
            return Ok(w::TurnBytes::TooLarge(w::TurnTooLarge { bytes: *bytes }));
        }
    };
    Ok(w::TurnBytes::Carried(w::TurnCarried { bytes }))
}

fn turn(value: &c::Turn) -> Result<Box<[u8]>, w::Problem> {
    let limits = &t::CEILINGS;
    let messages = turn_messages(value)?;
    let usage = t::Usage {
        input: Some(value.used.input),
        output: Some(value.used.output),
        cache_read: Some(value.used.cached),
        cache_write: Some(value.used.cache_written),
        reasoning: None,
    };
    let (model, effort) = match &value.llm {
        Some(llm) => {
            (bytes::copy_of(llm.model.bytes()), llm.effort.as_ref().map(|effort| bytes::copy_of(effort.bytes())))
        }
        None => (bytes::copy_of(&[]), None),
    };
    let turn = t::Turn {
        context_reference: value.context_reference,
        system: None,
        kind: match value.kind {
            c::TurnKind::Ordinary => t::TurnKind::Ordinary,
            c::TurnKind::Window => t::TurnKind::Window,
        },
        opening: None,
        endpoint: Box::new([]),
        model,
        effort,
        dialect: 3,
        place: 0,
        usage,
        spent: value.spent,
        jobs: 0,
        messages,
    };
    turn.encode(limits).map_err(|_| problem())
}

fn has_result(turn: &c::Turn, number: u64) -> bool {
    turn.messages.iter().any(|message| {
        message.blocks.iter().any(|block| matches!(block, c::Block::Result { call, .. } if *call == number))
    })
}

fn result(call: u64, text: &c::Text, failed: bool) -> t::Block {
    let said = t::Said { text: bytes::copy_of(text.bytes()), error: failed };
    t::Block::Result(t::ToolResult {
        id: bytes::copy_of(skein_lib::Decimal::of(call).as_bytes()),
        returned: t::Returned::Said(said),
    })
}

fn turn_messages(value: &c::Turn) -> Result<List<t::Message>, w::Problem> {
    let mut messages = Vec::new();
    for message in &value.messages {
        let role = match message.speaker {
            c::Speaker::Person => t::Role::User,
            c::Speaker::Assistant => t::Role::Assistant,
            c::Speaker::Tool | c::Speaker::System => return Err(problem()),
        };
        let mut blocks = Vec::new();
        for block_source in &message.blocks {
            let Some(block) = turn_block(block_source)? else { continue };
            blocks.push(block);
            if let c::Block::Call(call) = block_source
                && let Some(outcome) = &call.outcome
                && !has_result(value, call.number)
            {
                blocks.push(result(call.number, outcome, call.failed));
            }
        }
        messages.push(t::Message { role, blocks: List::from_boxed(blocks.into_boxed_slice()) });
    }
    Ok(List::from_boxed(messages.into_boxed_slice()))
}

fn turn_block(block_source: &c::Block) -> Result<Option<t::Block>, w::Problem> {
    let limits = &t::CEILINGS;
    Ok(Some(match block_source {
        c::Block::Thinking(_) => return Ok(None),
        c::Block::Text(value) => t::Block::Text(t::Text { text: bytes::copy_of(value.bytes()), replay: None }),
        c::Block::Call(value) => t::Block::Call(t::Call {
            id: bytes::copy_of(skein_lib::Decimal::of(value.number).as_bytes()),
            name: bytes::copy_of(value.tool.bytes()),
            input: bytes::copy_of(value.input.bytes()),
            replay: None,
        }),
        c::Block::Result { call, summary, failed } => result(*call, summary, *failed),
        c::Block::Opaque { dialect, size } => {
            let dialect =
                core::str::from_utf8(dialect.bytes()).map_err(|_| problem())?.parse::<u32>().map_err(|_| problem())?;
            if *size > u64::from(limits.opaque_bytes) {
                return Err(problem());
            }
            t::Block::Opaque(t::Opaque {
                dialect,
                bytes: vec![0; usize::try_from(*size).map_err(|_| problem())?].into_boxed_slice(),
            })
        }
    }))
}
