//! Typed, bounded turns, decoded below the domain; client/domain/client/conversations.md.
//! No transcript library or wire bytes enter the domain. Calls retain the tool and
//! input as written; the outcome is a summary and optional jig object references.
use super::{ApplicationPart, ObjectKey, Text};
use skein_lib::List;
/// The most bytes in an admitted tool name (client/domain/client/README.md, 11).
pub const CALL_NAME: u32 = 64;
/// The client view of one committed model turn.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Turn {
    pub kind: TurnKind,
    pub messages: List<Message>,
    pub used: Usage,
    /// A display reference in tokens, not a provider limit.
    pub context_reference: Option<u32>,
    pub spent: u64,
    pub read_through: Option<u64>,
    /// Some messages, blocks or text did not fit the receiving limits.
    pub cut: bool,
    /// The model its completion was made with and the effort it asked for
    /// (client/domain/client/conversations.md); none where the turn names no model.
    pub llm: Option<super::ModelEffort>,
}

/// Whether the turn is an ordinary completion or opens a compacted window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TurnKind {
    Ordinary,
    Window,
}

/// The outcome of reading a committed turn (client/domain/client/conversations.md).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TurnRead {
    Decoded(Turn),
    Undecodable { why: TurnProblem },
}
/// Why the protocol layer could not read this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TurnProblem {
    Version { found: u16 },
    Malformed,
    TooLarge { bytes: u64 },
}
impl TurnRead {
    /// The supplied decoded content, when reading succeeded.
    #[must_use]
    pub fn decoded(&self) -> Option<&Turn> {
        match self {
            Self::Decoded(turn) => Some(turn),
            Self::Undecodable { .. } => None,
        }
    }
}

/// What a turn consumed, in integer units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    /// Tokens read from the cache.
    pub cached: u64,
    /// Tokens written to the cache.
    pub cache_written: u64,
}

/// A speaker and its blocks.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Message {
    pub speaker: Speaker,
    pub blocks: List<Block>,
}

/// The speaker of one turn message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Speaker {
    /// The person.
    Person,
    /// The agent.
    Assistant,
    /// A tool result.
    Tool,
    /// Instructions.
    System,
}

/// A message block to show.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    /// Words as written.
    Text(Text),
    /// Optional reasoning summary for a human-facing activity display.
    Thinking(Text),
    /// An uninterpreted provider block, with its dialect and byte count.
    Opaque { dialect: Text, size: u64 },
    /// A tool call.
    Call(Call),
    /// A tool result summary.
    Result { call: u64, summary: Text, failed: bool },
}

/// A tool call with its verbatim input and summary.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Call {
    pub number: u64,
    pub tool: Text,
    pub input: Text,
    pub outcome: Option<Text>,
    pub failed: bool,
    /// The stored result's shapes word, absent without a result or for a live call.
    pub answer: Option<&'static [u8]>,
    pub objects: List<ObjectKey>,
    pub parts: List<ApplicationPart>,
}

/// Receiving bounds for a decoded turn; total text counts every retained field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TurnLimits {
    pub messages: u32,
    pub blocks: u32,
    pub text: u32,
    /// The most bytes of a call's outcome line, within `text`'s budget.
    pub outcome: u32,
}
