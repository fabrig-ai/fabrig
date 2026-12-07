//! Owed program results (smith/docs/design/protocol/programs-claude-code.md, sections 1.4–1.5; smith/docs/design/domain/tools.md, section 10).
//! A bounded table retains provider identity, result credit and its current place.
//! It knows no paths or program policy. Preparation makes stand-ins immediately;
//! result patches consume their credit, and forgetting settles the remaining stand-ins.

use super::{By, Conversation, Session, Slot, State as SessionState, ToolCalls, Tools, addressed, history};
use crate::facts::{FactKind, Facts, ToolCall, ToolSource};
use crate::llm::{Block, Decoded, Returned};
use crate::{Domain, Limits, Request};
use alloc::boxed::Box;
use core::mem::{self, size_of};
use skein_lib::{Env, Id, List, Map, Queue, Token};

const STAND_IN: &[u8] = b"smith: the program wrote no result for this call";

#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    Slot { index: u32 },
    Result { message: u32, block: u32 },
}

/// A program tool result still in the transcript or owed by the provider.
#[derive(Debug)]
pub struct Claim {
    place: Place,
    // The map key owns the id; metadata.id stays empty until an observation is emitted.
    metadata: ToolCall,
    block: u32,
    state: State,
}

/// A program result keeps receiving credit until answered or its stand-in is settled.
#[derive(Debug)]
enum State {
    New { credit: u64, kept_bytes: u64 },
    Waiting { credit: u64, kept_bytes: u64 },
    Forgotten { kept_bytes: u64 },
    Settled { kept_bytes: u64 },
}

impl State {
    fn receiving(&self) -> Option<(u64, u64)> {
        match self {
            Self::New { credit, kept_bytes } | Self::Waiting { credit, kept_bytes } => Some((*credit, *kept_bytes)),
            Self::Forgotten { .. } | Self::Settled { .. } => None,
        }
    }

    fn kept(&self) -> bool {
        match self {
            Self::New { .. } | Self::Waiting { .. } => false,
            Self::Forgotten { .. } | Self::Settled { .. } => true,
        }
    }
}

#[derive(Debug)]
pub(super) struct Owed {
    entries: Map<Box<[u8]>, Claim>,
}

impl Claim {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_receiving(&self) -> Option<(u64, u64)> {
        self.state.receiving()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_call(&self) -> &ToolCall {
        &self.metadata
    }
}

impl Owed {
    pub(super) fn inspection_entries(&self) -> &Map<Box<[u8]>, Claim> {
        &self.entries
    }

    pub(super) fn with_capacity(calls: u32) -> Owed {
        Owed { entries: Map::with_capacity(calls) }
    }

    pub(super) fn is_empty(&self) -> bool {
        for (_, claim) in &self.entries {
            if !claim.state.kept() {
                return false;
            }
        }
        true
    }

    pub(super) fn inspection_credit(&self) -> Option<u64> {
        let mut held = 0_u64;
        for (_, claim) in &self.entries {
            if let Some((credit, kept_bytes)) = claim.state.receiving() {
                let unused = credit.checked_sub(kept_bytes)?;
                held = held.checked_add(unused)?;
            }
        }
        Some(held)
    }

    pub(super) fn moved(&mut self, message: u32) {
        for index in 0..self.entries.len() {
            let key = self
                .entries
                .iter()
                .nth(usize::try_from(index).expect("bounded entry"))
                .expect("entry exists")
                .0
                .clone();
            let claim = self.entries.get_mut(&key).expect("entry exists");
            claim.place = match claim.place {
                Place::Slot { index } => Place::Result { message, block: index },
                place @ Place::Result { .. } => place,
            };
        }
    }
}

pub(super) fn prepare(
    conversation: &mut Conversation,
    session: Id<Session>,
    calls: &mut ToolCalls,
    tools: &mut Tools,
    limits: &Limits,
) {
    let message = conversation.transcript.last().expect("assistant precedes its results");
    let mut builtins = 0_u32;
    let mut others = 0_u32;
    for part in &message.content {
        if super::restore::result(conversation, part).is_some() {
            continue;
        }
        let Some(call) = part.tool_call() else { continue };
        match &call.call {
            Decoded::Builtin { .. } => builtins = builtins.checked_add(1).expect("bounded calls"),
            Decoded::Owned { .. }
            | Decoded::Delegated { .. }
            | Decoded::Invalid { .. }
            | Decoded::Refused { .. }
            | Decoded::Historical => {
                others = others.checked_add(1).expect("bounded calls");
            }
        }
    }
    let credit = if builtins == 0 {
        0
    } else {
        let available = limits
            .history_bytes
            .checked_sub(conversation.bytes)
            .expect("history fits")
            .checked_sub(conversation.reserved)
            .expect("reservations fit")
            .checked_sub(history::minimum(limits).checked_mul(u64::from(others)).expect("bounded future results"))
            .expect("provider left future calls an answer")
            .checked_sub(u64::try_from(size_of::<Block>()).expect("block fits"))
            .expect("summary room");
        super::delegated_credit(limits).min(available.checked_div(u64::from(builtins)).expect("positive calls"))
    };
    for (position, block) in message.content.iter().enumerate() {
        if super::restore::result(conversation, block).is_some() {
            tools.slots.push(Slot::Unstarted).expect("one slot per resumed call");
            continue;
        }
        let Some(call) = block.tool_call() else { continue };
        match &call.call {
            Decoded::Builtin { effect } => {
                let metadata = ToolCall {
                    owner: Token::new(0),
                    id: call.id.clone(),
                    name: call.name.clone(),
                    source: ToolSource::Workspace,
                    effect: *effect,
                    deadline: conversation.expires,
                    input_bytes: skein_lib::len_u64(call.input.len()),
                };
                let position = u32::try_from(position).expect("bounded block");
                let run = super::observed_run(calls, session, tools.slots.len(), position, By::Program, metadata);
                let mut metadata = calls.runs.get(run).expect("issued program observation").metadata.clone();
                metadata.id = Box::default();
                calls.runs.retire(run);
                let result =
                    history::cut_result(Returned::Text { text: STAND_IN.into(), error: true, replay: None }, credit);
                let kept_bytes = super::returned_cost(&result).expect("bounded stand-in");
                let claim = Claim {
                    place: Place::Slot { index: tools.slots.len() },
                    metadata,
                    block: position,
                    state: State::New { credit, kept_bytes },
                };
                let previous =
                    conversation.builtin.entries.insert(call.id.clone(), claim).expect("one entry per completion call");
                assert!(previous.is_none(), "provider call ids are unique within a completion");
                tools
                    .slots
                    .push(Slot::Done { result: Block::ToolResult { id: call.id.clone(), result } })
                    .expect("one slot per call");
                conversation.reserved = conversation
                    .reserved
                    .checked_add(credit.checked_sub(kept_bytes).expect("stand-in fits credit"))
                    .expect("reserved result room");
                conversation.bytes = conversation.bytes.checked_add(kept_bytes).expect("stand-in fits history");
            }
            Decoded::Owned { .. }
            | Decoded::Delegated { .. }
            | Decoded::Invalid { .. }
            | Decoded::Refused { .. }
            | Decoded::Historical => {
                tools.slots.push(Slot::Unstarted).expect("one slot per call");
            }
        }
    }
}

/// A late answer schedules no calls; builtins retain their observed stand-ins.
pub(super) fn late(
    conversation: &mut Conversation,
    session: Id<Session>,
    calls: &mut ToolCalls,
    count: u32,
    limits: &Limits,
) -> Tools {
    let mut tools = Tools {
        after: super::After::Complete,
        slots: List::with_capacity(count),
        running: 0,
        batch: None,
        next: 0,
        failed: None,
        reached: 0,
    };
    prepare(conversation, session, calls, &mut tools, limits);
    tools
}

/// Mark stand-ins settled before a completion, close, failure or window replacement.
pub(super) fn forget(conversation: &mut Conversation) {
    for index in 0..conversation.builtin.entries.len() {
        let key = conversation
            .builtin
            .entries
            .iter()
            .nth(usize::try_from(index).expect("bounded entry"))
            .expect("entry exists")
            .0
            .clone();
        let claim = conversation.builtin.entries.get_mut(&key).expect("entry exists");
        let state = mem::replace(&mut claim.state, State::Settled { kept_bytes: 0 });
        claim.state = match state {
            State::New { credit, kept_bytes } => {
                release(&mut conversation.reserved, &key, credit, kept_bytes);
                State::Forgotten { kept_bytes }
            }
            State::Waiting { credit, kept_bytes } => {
                release(&mut conversation.reserved, &key, credit, kept_bytes);
                State::Settled { kept_bytes }
            }
            state @ (State::Forgotten { .. } | State::Settled { .. }) => state,
        };
    }
}

/// Emit starts before any terminal, and release only identities already settled.
pub(super) fn follow(conversation: &mut Conversation, facts: &mut Facts) {
    for index in 0..conversation.builtin.entries.len() {
        let id = conversation
            .builtin
            .entries
            .iter()
            .nth(usize::try_from(index).expect("bounded entry"))
            .expect("entry exists")
            .0
            .clone();
        let claim = conversation.builtin.entries.get_mut(&id).expect("entry exists");
        let mut metadata = claim.metadata.clone();
        metadata.id.clone_from(&id);
        let state = mem::replace(&mut claim.state, State::Settled { kept_bytes: 0 });
        claim.state = match state {
            State::New { credit, kept_bytes } => {
                started(facts, conversation.opener, claim.block, &metadata);
                State::Waiting { credit, kept_bytes }
            }
            State::Forgotten { kept_bytes } => {
                started(facts, conversation.opener, claim.block, &metadata);
                answered(facts, conversation.opener, kept_bytes, &metadata);
                State::Settled { kept_bytes }
            }
            State::Settled { kept_bytes } => {
                answered(facts, conversation.opener, kept_bytes, &metadata);
                State::Settled { kept_bytes }
            }
            state @ State::Waiting { .. } => state,
        };
    }
    for _ in 0..conversation.builtin.entries.capacity() {
        let mut settled = None;
        for (id, claim) in &conversation.builtin.entries {
            if claim.state.kept() {
                settled = Some(id.clone());
                break;
            }
        }
        match settled {
            Some(id) => {
                conversation.builtin.entries.remove(&id);
            }
            None => break,
        }
    }
}

pub(crate) fn result(
    domain: &mut Domain,
    env: &Env<Limits>,
    session: Token,
    id: Box<[u8]>,
    text: Box<[u8]>,
    error: bool,
    out: &mut Queue<Request>,
) {
    let Some(session_id) = addressed(&domain.sessions, session) else {
        return;
    };
    let current = domain.sessions.get_mut(session_id).expect("addressed session");
    let conversation = &mut current.conversation;
    let claim = match conversation.builtin.entries.remove(&id) {
        Some(claim) if claim.state.receiving().is_some() => claim,
        Some(_) | None => return,
    };
    let (credit, kept_bytes) = claim.state.receiving().expect("only an owed claim accepts a result");
    let answer = history::cut_result(Returned::Text { text, error, replay: None }, credit);
    let bytes = super::returned_cost(&answer).expect("a program result cut to its own credit fits in u64");
    assert!(bytes <= credit, "program claim {id:?} fits its result credit");
    let block = match claim.place {
        Place::Slot { index } => {
            let tools = match &mut current.state {
                SessionState::Tooling { tools } | SessionState::Resting { tools } => tools,
                SessionState::Closing { tools, .. } => tools.as_mut().expect("closing slots retained"),
                SessionState::Completing { .. }
                | SessionState::Backoff { .. }
                | SessionState::Yielded { .. }
                | SessionState::Closed => {
                    unreachable!("owed slot lives with tools")
                }
            };
            match tools.slots.get_mut(index).expect("owed slot") {
                Slot::Done { result } => result,
                Slot::Running { .. } | Slot::Unstarted | Slot::Withheld => unreachable!("built-in is done immediately"),
            }
        }
        Place::Result { message, block } => conversation
            .transcript
            .get_mut(message)
            .expect("owed message")
            .content
            .get_mut(usize::try_from(block).expect("bounded block"))
            .expect("owed block"),
    };
    match block {
        Block::ToolResult { id: held, result } => {
            assert!(*held == id, "program claim {id:?} owns its recorded result place");
            assert!(super::returned_cost(result) == Some(kept_bytes), "program claim {id:?} owns the counted stand-in");
            *result = answer;
        }
        Block::ToolCall(_) | Block::Text { .. } | Block::Refusal { .. } | Block::Opaque { .. } => {
            unreachable!("owed result place")
        }
    }
    let recorded = block.clone();
    release(&mut conversation.reserved, &id, credit, kept_bytes);
    conversation.bytes =
        conversation.bytes.checked_sub(kept_bytes).expect("the program claim's stand-in is counted in history");
    let fits = super::charge(conversation, Some(bytes), &env.limits);
    assert!(fits, "program claim {id:?} consumes only its reserved result room");
    super::tell::result(conversation, &recorded, out);
    let mut metadata = claim.metadata;
    metadata.id = id;
    domain.facts.push_call(env.now, FactKind::BuiltinAnswered { opener: conversation.opener, bytes, error }, &metadata);
    let in_history = match claim.place {
        Place::Result { .. } => true,
        Place::Slot { .. } => false,
    };
    if conversation.builtin.is_empty() && in_history {
        let mark = out.len();
        if let Some(end) = super::tell_turn(conversation, out) {
            current.state = super::finish(end);
        }
        super::conclude(domain, env, session_id, out, mark);
    }
}

pub(super) fn finish_closing(conversation: &mut Conversation, tools: Option<Tools>) {
    let Some(tools) = tools else {
        return;
    };
    conversation.builtin.moved(conversation.transcript.len());
    let message = conversation.transcript.last().expect("assistant recorded before tooling");
    let mut results = List::with_capacity(tools.slots.len());
    let mut slots = tools.slots.into_boxed().into_iter();
    for part in &message.content {
        let Some(call) = part.tool_call() else { continue };
        match slots.next().expect("one prepared slot per call") {
            Slot::Done { result } => results.push(result).expect("result slot"),
            Slot::Unstarted => results
                .push(Block::ToolResult {
                    id: call.id.clone(),
                    result: Returned::NotRun { why: crate::llm::NotRun::Stopped },
                })
                .expect("stopped result slot"),
            Slot::Withheld => {}
            Slot::Running { .. } => unreachable!("closing waits for active calls"),
        }
    }
    if !results.is_empty() {
        history::append_results(conversation, results.into_boxed());
    }
}

/// A window replacement takes the old turn with its stand-ins before adding its instruction.
pub(super) fn keep_turn(conversation: &mut Conversation, out: &mut Queue<Request>) -> Option<crate::End> {
    forget(conversation);
    super::tell_turn(conversation, out)
}

fn release(reserved: &mut u64, id: &[u8], credit: u64, kept_bytes: u64) {
    assert!(kept_bytes <= credit, "program claim {id:?} counts its stand-in within its result credit");
    let held = credit.checked_sub(kept_bytes).expect("the program claim's stand-in fits its credit");
    *reserved = reserved.checked_sub(held).expect("the session total includes each live program claim's unused credit");
}

fn started(facts: &mut Facts, opener: Token, block: u32, metadata: &ToolCall) {
    facts.push_call(facts.now(), FactKind::BuiltinStarted { opener, block }, metadata);
}

fn answered(facts: &mut Facts, opener: Token, bytes: u64, metadata: &ToolCall) {
    facts.push_call(facts.now(), FactKind::BuiltinAnswered { opener, bytes, error: true }, metadata);
}
