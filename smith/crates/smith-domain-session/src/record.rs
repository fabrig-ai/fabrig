//! Concrete session history (smith/docs/design/domain/session.md, section 3). Encoding these
//! versioned values into bytes belongs to the protocol layer, never the domain.

use crate::{
    Spec,
    llm::{Affinity, Block, DisplayReplay, Endpoint, Message, Role, Usage},
};
use alloc::boxed::Box;

/// Concrete session transcript version emitted and accepted at the domain boundary.
pub const VERSION: u16 = smith_transcript::wire::VERSION;

/// Session-issued position of an opener call in its concrete logical transcript.
/// This fixed name survives ticket translation; provider ids and callback tokens
/// are not its identity. The host scopes it by the logical run, never a live slab.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Origin {
    /// One-based accepted completion sequence, including a restored prefix.
    /// Checked exhaustion refuses the next completion's effects.
    pub sequence: u32,
    /// Zero-based assistant block position, including preceding non-call blocks.
    /// The receiving session bounds message storage and refuses unrepresentable block counts before effects.
    pub position: u32,
}

/// Charter rates per `unit` tokens; a completion rounds its combined charge once
/// (smith/docs/design/domain/session.md, section 6). The opener sends them; overflow ends pricing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Prices {
    /// Integer price for fresh input tokens per unit.
    pub input: u64,
    /// Price for cache-read input tokens in the configured unit.
    pub cached: u64,
    /// Separate cache-write rate; absent writes use `input`.
    pub cache_write: Option<u64>,
    /// Integer price for output tokens per unit.
    pub output: u64,
    /// Token denominator for checked, upward-rounded integer pricing; zero is refused.
    pub unit: u32,
}

impl Prices {
    /// The highest input, cached and cache-write rate, reserved before provider work.
    #[must_use]
    pub const fn reserved_input(self) -> u64 {
        let highest = if self.cached > self.input { self.cached } else { self.input };
        match self.cache_write {
            Some(write) => {
                if write > highest {
                    write
                } else {
                    highest
                }
            }
            None => highest,
        }
    }

    /// Charge reported usage once; missing input/output requires the caller's
    /// recorded reservation instead. Missing cache counts add no reported charge.
    #[must_use]
    pub fn price(self, usage: Usage) -> Option<u64> {
        if self.unit == 0 {
            return None;
        }
        let input = u128::from(usage.input_tokens?).checked_mul(u128::from(self.input))?;
        let written = u128::from(usage.cache_write_tokens.unwrap_or(0))
            .checked_mul(u128::from(self.cache_write.unwrap_or(self.input)))?;
        let cached = u128::from(usage.cache_read_tokens.unwrap_or(0)).checked_mul(u128::from(self.cached))?;
        let output = u128::from(usage.output_tokens?).checked_mul(u128::from(self.output))?;
        let sum = input.checked_add(cached)?.checked_add(written)?.checked_add(output)?;
        let unit = u128::from(self.unit);
        let rounded = sum.checked_div(unit)?.checked_add(u128::from(sum.checked_rem(unit)? != 0))?;
        u64::try_from(rounded).ok()
    }
}

/// The selected provider speed and the names and rates it may serve under.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Speed {
    pub name: Box<[u8]>,
    pub also: Box<[Box<[u8]>]>,
    pub prices: Prices,
}

impl Speed {
    pub(crate) fn owned_bytes(&self) -> Option<u64> {
        let cell = u64::try_from(size_of::<Box<[u8]>>()).ok()?;
        let mut bytes = skein_lib::len_u64(self.name.len());
        for name in &self.also {
            bytes = bytes.checked_add(cell)?.checked_add(skein_lib::len_u64(name.len()))?;
        }
        Some(bytes)
    }
}

/// Parent-owned concrete opening, validated before any tools or provider effect.
/// `transcript: None` starts fresh under the same reservation and terminal rules.
#[derive(PartialEq, Eq, Debug)]
pub struct Opening {
    /// The original session opening, validated before replaying any history.
    pub spec: Spec,
    /// The saved window's previous model, for compaction before the charter model answers.
    pub window_llm: Option<Llm>,
    /// Provider dialect/schema identity, paired with the configured endpoint.
    pub dialect: u32,
    /// Immutable integer prices for charging each accepted completion.
    pub prices: Prices,
    pub speed: Option<Speed>,
    /// Allowance supplied at admission, checked before starting more work.
    pub budget: u64,
    /// Optional concrete history admitted before any provider work.
    pub transcript: Option<Transcript>,
    /// Results the host supplied for calls in the last saved turn.
    pub answered: Box<[Answered]>,
    /// A cut answer to drive before asking another completion.
    pub cut: Option<Cut>,
    /// The name of the one call this opener may have withheld when the conversation
    /// last closed (session.md, 3), restored as withheld; `None` withholds none.
    pub withheld: Option<Box<[u8]>>,
}

/// A classified cut answer and the results already told (domain/turn-parts.md, 5).
#[derive(PartialEq, Eq, Debug)]
pub struct Cut {
    /// Whole turns preceding the cut answer, retained if its parts are unusable.
    pub previous: u32,
    /// Answers held by the parts, including those before a child window.
    pub answers: u32,
    /// The original supplied opening, not this activation's recomposition.
    pub system: Option<Box<[u8]>>,
    pub usage: Usage,
    /// Display reference recorded with the cut answer, if any.
    pub context_reference: Option<u32>,
    /// The waking text is already the resumed wait result.
    pub waking_in_result: bool,
    /// The answer's messages counted from the previous whole turn.
    pub messages: u32,
    /// Fresh classifications, retaining the answer's provider blocks and positions.
    pub content: Box<[Block]>,
    pub results: Box<[Block]>,
}

/// A window's declared model and rates, supplied by the root for its compaction.
#[derive(PartialEq, Eq, Debug)]
pub struct Llm {
    pub effort: Option<Box<[u8]>>,
    pub model: Box<[u8]>,
    pub window: u32,
    pub output: u32,
    pub prices: Prices,
    pub speed: Option<Speed>,
}

/// One post-transcript result, keyed by the saved completion and block position.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Answered {
    /// The call's position in the last saved assistant message.
    pub origin: Origin,
    /// The result rendered by the parent in the same form as a live result.
    pub result: crate::llm::Returned,
}

/// The transport that wrote an opening, preserved by the parent in saved history.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Backend {
    /// The provider connection served the session directly.
    Direct,
    /// The named program served the session's provider traffic.
    Program { name: Box<[u8]> },
}

/// What a window's opening turn records (smith/docs/design/protocol/transcript.md, sections 2 and 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Opener {
    /// Exact supplied system text; absent when the archived record did not retain it.
    pub system: Option<Box<[u8]>>,
    pub affinity: Affinity,
    pub account: Option<u32>,
    pub backend: Backend,
}

/// The session's turn kind, including the affinity of each window opener
/// (smith/docs/design/protocol/transcript.md, sections 2 and 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    /// The conversation's first settled completion, opening its first window.
    First(Box<Opener>),
    /// A settled ordinary completion after the window's opener.
    Ordinary,
    /// A settled compaction, opening another window with the same affinity.
    Window(Box<Opener>),
}

impl Kind {
    /// Whether the host may begin a saved transcript at this turn.
    #[must_use]
    pub const fn opens_window(&self) -> bool {
        match self {
            Kind::First(_) | Kind::Window(_) => true,
            Kind::Ordinary => false,
        }
    }
}

/// A settled completion and its surrounding messages. Assistant call names,
/// provider ids and input bytes are concrete; delegated result bytes are too.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Turn {
    /// Concrete transcript encoding version; unsupported versions are refused.
    pub version: u16,
    pub kind: Kind,
    pub endpoint: Option<Endpoint>,
    pub model: Box<[u8]>,
    pub effort: Option<Box<[u8]>>,
    /// Configured provider dialect identity; replay requires an exact match.
    pub dialect: u32,
    /// Monotonic turn sequence within the concrete transcript.
    pub sequence: u32,
    pub usage: Usage,
    /// Display reference in tokens, not provider capacity or a limit on the next prompt.
    pub context_reference: Option<u32>,
    /// Cumulative spend of this activation, children included.
    pub spent: u64,
    /// Highest job number issued across the conversation; zero before its first.
    pub jobs: u32,
    pub messages: Box<[Message]>,
}

/// Optional replay carried beside a whole turn handoff, never in the record schema.
#[derive(PartialEq, Eq, Debug)]
pub struct TurnDisplay {
    pub(crate) message: u32,
    replay: Box<[DisplayReplay]>,
    bytes: u64,
}

impl TurnDisplay {
    /// Accept ordered, distinct attachment positions on the source's opaque blocks.
    #[must_use]
    pub fn new(message: u32, replay: Box<[DisplayReplay]>, source: &[Block]) -> Option<TurnDisplay> {
        if replay.is_empty() || replay.len() > source.len() {
            return None;
        }
        let mut bytes = skein_lib::len_u64(replay.len()).checked_mul(skein_lib::len_u64(size_of::<DisplayReplay>()))?;
        let mut next = 0;
        for entry in &replay {
            if entry.block < next {
                return None;
            }
            next = entry.block.checked_add(1)?;
            match source.get(usize::try_from(entry.block).ok()?)? {
                Block::Opaque { bytes } if bytes.len() < entry.bytes.len() => {}
                Block::Opaque { .. }
                | Block::Text { .. }
                | Block::Refusal { .. }
                | Block::ToolCall(_)
                | Block::ToolResult { .. } => return None,
            }
            bytes = bytes.checked_add(skein_lib::len_u64(entry.bytes.len()))?;
        }
        Some(TurnDisplay { message, replay, bytes })
    }

    /// Full alternate ownership before publication, not just the extra display text.
    #[must_use]
    pub const fn owned_bytes(&self) -> u64 {
        self.bytes
    }

    /// Swap envelopes in the archival copy, keeping the ordinary bytes for a possible fallback.
    /// A mismatched turn is left untouched. Call again to undo a successful swap.
    #[must_use]
    pub fn exchange(&mut self, turn: &mut Turn) -> bool {
        match &turn.kind {
            Kind::Window(_) => return false,
            Kind::First(_) | Kind::Ordinary => {}
        }
        let Some(message) = turn.messages.get_mut(skein_lib::usize_of(self.message)) else { return false };
        if message.role != Role::Assistant {
            return false;
        }
        for entry in &self.replay {
            match message.content.get(skein_lib::usize_of(entry.block)) {
                Some(Block::Opaque { .. }) => {}
                Some(Block::Text { .. } | Block::Refusal { .. } | Block::ToolCall(_) | Block::ToolResult { .. })
                | None => {
                    return false;
                }
            }
        }
        for entry in &mut self.replay {
            match message.content.get_mut(skein_lib::usize_of(entry.block)).expect("validated archival position") {
                Block::Opaque { bytes } => core::mem::swap(bytes, &mut entry.bytes),
                Block::Text { .. } | Block::Refusal { .. } | Block::ToolCall(_) | Block::ToolResult { .. } => {
                    unreachable!("validated archival block")
                }
            }
        }
        true
    }
}

/// A turn's answer, one call result, or a sub-agent's window (domain/turn-parts.md, section 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartKind {
    /// The conversation's completion answered.
    Answer,
    /// One call ended.
    Result,
    /// A sub-agent compacted its conversation.
    Window,
}

/// A conversation's part, told before the whole turn.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Part {
    pub thread: u32,
    pub call: u32,
    pub kind: PartKind,
    pub body: Turn,
}

/// A part as a start hands it back: the activation and turn it was told in.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Resumed {
    pub activation: u64,
    pub turn: u32,
    pub part: Part,
}

impl Turn {
    /// Checked ownership of this turn's opener, message envelopes and their payloads.
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        let backend = match &self.kind {
            Kind::First(opener) | Kind::Window(opener) => u64::try_from(size_of::<Opener>())
                .ok()?
                .checked_add(match &opener.backend {
                    Backend::Direct => 0,
                    Backend::Program { name } => skein_lib::len_u64(name.len()),
                })?
                .checked_add(match &opener.system {
                    Some(system) => skein_lib::len_u64(system.len()),
                    None => 0,
                })?,
            Kind::Ordinary => 0,
        };
        messages_bytes(&self.messages)?
            .checked_add(backend)?
            .checked_add(skein_lib::len_u64(self.model.len()))?
            .checked_add(match &self.effort {
                Some(effort) => skein_lib::len_u64(effort.len()),
                None => 0,
            })
    }
}

/// Concrete versioned session history; a different provider window is carried over.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Transcript {
    /// Concrete transcript encoding version; unsupported versions are refused.
    pub version: u16,
    pub endpoint: Option<Endpoint>,
    /// Configured provider dialect identity; replay requires an exact match.
    pub dialect: u32,
    /// Settled concrete turns, oldest first, validated within the transcript byte cap.
    pub turns: Box<[Turn]>,
}

/// Reason admission or transcript replay was rejected before unsupported history could run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    /// The durable format version is unsupported.
    Version,
    /// Input has invalid syntax or violates the codec's structural contract.
    Malformed,
    /// History contains a live ticket rather than concrete replay data.
    Unresolved,
    /// A configured ownership, count or encoded-byte cap would be exceeded.
    TooLarge,
}

impl Transcript {
    /// Complete retained history ownership, including allocated Turn and Message
    /// envelopes separately from block/payload storage. The protocol bounds
    /// input counts; the root checks this count before retaining Start context,
    /// while session performs the semantic admission before any effects.
    /// `None` means checked ownership arithmetic overflow; the caller refuses
    /// before retaining the history or starting effects.
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        let mut bytes = u64::try_from(size_of::<Turn>()).ok()?.checked_mul(skein_lib::len_u64(self.turns.len()))?;
        for turn in &self.turns {
            bytes = bytes.checked_add(turn.owned_bytes()?)?;
        }
        Some(bytes)
    }
}

fn messages_bytes(messages: &[Message]) -> Option<u64> {
    let mut bytes = u64::try_from(size_of::<Message>()).ok()?.checked_mul(skein_lib::len_u64(messages.len()))?;
    for message in messages {
        bytes = bytes.checked_add(crate::session::content_cost(&message.content)?)?;
    }
    Some(bytes)
}

/// Whether an answer's concrete messages follow the supplied window (turn-parts.md, 5).
#[must_use]
pub fn cut_follows(history: &Transcript, answer: &Turn, limits: &crate::Limits) -> bool {
    crate::session::cut_follows(history, answer, limits)
}
