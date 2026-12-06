//! Whole-window replacement (smith/docs/design/domain/session-context.md, section 1.2). The session
//! keeps opener text aside while the provider summarises the old history.
//! This module knows no provider wire form or run policy. Admission, `start`,
//! `open_window` and the content-free facts are the session's call sites.

use alloc::boxed::Box;
use core::mem::{self, size_of};
use skein_lib::{List, Queue, Writer};

use super::{Conversation, End, Limits, Request, content_cost, payload_cost, release_provider, spec_cost};
use crate::llm::{Block, Evidence, Failure, Limit, Message, Role, Stop, Usage};
use crate::window::{self, Admission, Bytes, State as WindowState, Window};

const REASONING_NOT_CARRIED: &[u8] = b"[reasoning not carried over]";

/// Opener text waits beside the old history until its new window opens.
#[derive(Debug)]
pub(super) enum Compaction {
    Idle,
    /// A kept window can compact on its previous model until the new model answers.
    ModelChange {
        previous: crate::record::Llm,
    },
    /// A restored foreign window awaits compaction on the charter's LLM.
    CarryOver,
    Asking {
        held: List<Box<[u8]>>,
        announced: bool,
        next: Option<crate::record::Llm>,
    },
}

impl Compaction {
    pub(super) const fn asking(&self) -> bool {
        match self {
            Self::Idle | Self::ModelChange { .. } | Self::CarryOver => false,
            Self::Asking { .. } => true,
        }
    }

    pub(super) const fn previous_model(&self) -> Option<&crate::record::Llm> {
        match self {
            Self::ModelChange { previous } => Some(previous),
            Self::Idle | Self::CarryOver | Self::Asking { .. } => None,
        }
    }
}

/// Remember the retained window's own model without changing ordinary requests.
fn remember_model(
    conversation: &mut Conversation,
    llm: crate::record::Llm,
    bytes: &mut u64,
) -> Result<(), crate::record::Refusal> {
    use crate::record::Refusal;
    let effort_bytes = match &llm.effort {
        Some(effort) => effort.len(),
        None => 0,
    };
    if llm.model.is_empty()
        || llm.model.len() > crate::llm::MODEL_BYTES
        || effort_bytes > crate::llm::EFFORT_BYTES
        || llm.window == 0
        || llm.output == 0
        || llm.prices.unit == 0
    {
        return Err(Refusal::Malformed);
    }
    *bytes = bytes.checked_add(model_bytes(&llm).ok_or(Refusal::TooLarge)?).ok_or(Refusal::TooLarge)?;
    conversation.compaction = Compaction::ModelChange { previous: llm };
    Ok(())
}

fn swap_model(conversation: &mut Conversation, llm: crate::record::Llm) -> crate::record::Llm {
    crate::record::Llm {
        effort: mem::replace(&mut conversation.effort, llm.effort),
        model: mem::replace(&mut conversation.model, llm.model),
        window: mem::replace(&mut conversation.model_window, llm.window),
        output: mem::replace(&mut conversation.output, llm.output),
        prices: mem::replace(&mut conversation.spending.prices, llm.prices),
        speed: mem::replace(&mut conversation.spending.speed, llm.speed),
    }
}

/// A new ordinary answer replaces the old model's baseline. So does losing the native session.
pub(super) fn forget_model(conversation: &mut Conversation) {
    if let Some(previous) = conversation.compaction.previous_model() {
        let bytes = model_bytes(previous).expect("retained model was counted");
        conversation.bytes = conversation.bytes.checked_sub(bytes).expect("retained model is charged");
        conversation.compaction = Compaction::Idle;
    }
}

fn model_bytes(llm: &crate::record::Llm) -> Option<u64> {
    skein_lib::len_u64(llm.model.len())
        .checked_add(match &llm.effort {
            Some(effort) => skein_lib::len_u64(effort.len()),
            None => 0,
        })?
        .checked_add(match &llm.speed {
            Some(speed) => speed.owned_bytes()?,
            None => 0,
        })
}

pub(super) fn due(conversation: &mut Conversation, limits: &Limits) -> bool {
    match conversation.compaction {
        Compaction::CarryOver => return true,
        Compaction::Idle | Compaction::ModelChange { .. } | Compaction::Asking { .. } => {}
    }
    conversation.window.appended = Bytes(appended_bytes(conversation).unwrap_or(u64::MAX));
    match prompt_bytes(conversation) {
        Some(bytes) => {
            window::check(
                &conversation.window,
                bytes,
                conversation.protocol_allowance,
                limits.token_bytes,
                conversation.model_window,
                limits.threshold,
            ) == Admission::Compact
        }
        None => true,
    }
}

fn appended_bytes(conversation: &Conversation) -> Option<u64> {
    let mut bytes = 0_u64;
    for message in conversation.transcript.iter().skip(usize::try_from(conversation.window.following).ok()?) {
        for block in &message.content {
            bytes = bytes.checked_add(payload_cost(block)?)?;
        }
    }
    Some(bytes)
}

/// Count the same owned prompt form as the session's emitted request without copying it.
pub(super) fn prompt_bytes(conversation: &Conversation) -> Option<u64> {
    prompt_prefix_bytes(conversation, usize::try_from(conversation.transcript.len()).ok()?)
}

pub(super) fn prompt_prefix_bytes(conversation: &Conversation, messages: usize) -> Option<u64> {
    let mut bytes = skein_lib::len_u64(conversation.model.len())
        .checked_add(skein_lib::len_u64(conversation.system.len()))?
        .checked_add(conversation.namespace.owned_bytes()?)?;
    if let Some(effort) = &conversation.effort {
        bytes = bytes.checked_add(skein_lib::len_u64(effort.len()))?;
    }
    if let Some(speed) = &conversation.spending.speed {
        bytes = bytes.checked_add(skein_lib::len_u64(speed.name.len()))?;
    }
    for message in conversation.transcript.iter().take(messages) {
        for block in &message.content {
            bytes = bytes.checked_add(payload_cost(block)?)?;
        }
    }
    Some(bytes)
}

pub(super) fn instruction_bytes(conversation: &Conversation) -> usize {
    if !conversation.compaction.asking() {
        return conversation.summary.len();
    }
    conversation
        .transcript
        .last()
        .expect("summary message")
        .content
        .first()
        .expect("summary block")
        .text()
        .expect("summary instruction is text")
        .len()
}

pub(super) fn window_limit(conversation: &Conversation, evidence: Evidence, attempts: u32) -> End {
    let failure = Failure::Limit { which: Limit::Window, bound: u64::from(conversation.model_window) };
    End::Failed { failure, evidence, attempts, detail: Box::default() }
}

/// A restored window can compact even if its own first ordinary answer has not been made.
pub(super) const fn can_start(conversation: &Conversation) -> bool {
    match conversation.compaction {
        Compaction::ModelChange { .. } | Compaction::CarryOver => true,
        Compaction::Asking { .. } => false,
        Compaction::Idle => match conversation.window.stage {
            WindowState::Fresh => false,
            WindowState::Used => true,
        },
    }
}

/// Move only opener text appended after the retained history out of the request.
pub(super) fn start(
    conversation: &mut Conversation,
    limits: &Limits,
    evidence: Evidence,
    attempts: u32,
) -> Option<End> {
    if !can_start(conversation) {
        return Some(window_limit(conversation, evidence, attempts));
    }
    conversation.display = None;
    super::builtin::forget(conversation);
    let mut blocks = 0_u32;
    for message in &conversation.transcript {
        blocks = blocks.checked_add(super::count(message.content.len())).expect("validated window block bound");
    }
    let mut held = List::with_capacity(blocks.checked_add(1).expect("held offers fit u32"));
    let previous = mem::replace(&mut conversation.transcript, List::with_capacity(limits.history_messages));
    for (index, message) in previous.into_boxed().into_iter().enumerate() {
        if index < usize::try_from(conversation.window.following).expect("u32 fits") || message.role == Role::Assistant
        {
            conversation.transcript.push(message).expect("one old message per slot");
            continue;
        }
        let mut kept = List::with_capacity(u32::try_from(message.content.len()).expect("bounded blocks"));
        for block in message.content {
            match block {
                Block::Text { text, .. } => {
                    conversation.bytes = conversation
                        .bytes
                        .checked_sub(u64::try_from(size_of::<Block>()).expect("block cell fits"))
                        .expect("held text releases its history block");
                    held.push(text).expect("one offer fits its history");
                }
                block @ (Block::ToolResult { .. }
                | Block::ToolCall(_)
                | Block::Refusal { .. }
                | Block::Opaque { .. }) => {
                    kept.push(block).expect("one kept slot per old block");
                }
            }
        }
        if !kept.is_empty() {
            conversation
                .transcript
                .push(Message { role: message.role, content: kept.into_boxed() })
                .expect("one old message per slot");
        }
    }
    // The instruction moves from the spec into history; its bytes were already charged.
    let cell = u64::try_from(size_of::<Block>()).expect("summary cell fits");
    let Some(place) = super::history::Place::at(conversation, 0) else {
        return Some(window_limit(conversation, evidence, attempts));
    };
    if !super::blocks_fit(conversation, 1, limits) || !super::charge(conversation, Some(cell), limits) {
        return Some(window_limit(conversation, evidence, attempts));
    }
    let text = mem::replace(&mut conversation.summary, Box::new([]));
    let content: Box<[Block]> = Box::new([Block::Text { text, replay: None }]);
    place.append(conversation, Message { role: Role::User, content }, "compaction instruction admission");
    let next = match mem::replace(&mut conversation.compaction, Compaction::Idle) {
        Compaction::Idle | Compaction::CarryOver => None,
        Compaction::ModelChange { previous } => Some(swap_model(conversation, previous)),
        Compaction::Asking { .. } => unreachable!("a window compacts once"),
    };
    conversation.compaction = Compaction::Asking { held, announced: false, next };
    None
}

/// Open the replacement from an accepted text summary; its terminal classification is the caller's.
pub(super) fn open_window(
    conversation: &mut Conversation,
    text: Box<[u8]>,
    usage: Usage,
    limits: &Limits,
    out: &mut Queue<Request>,
) -> Option<End> {
    release_provider(conversation);
    let Some(number) = conversation.window.number.checked_add(1) else {
        return Some(super::history::sequence_limit());
    };
    let asking = Compaction::Asking { held: List::with_capacity(0), announced: true, next: None };
    let (held, next) = match mem::replace(&mut conversation.compaction, asking) {
        Compaction::Asking { held, next, .. } => (held, next),
        Compaction::Idle | Compaction::ModelChange { .. } | Compaction::CarryOver => {
            unreachable!("a summary answers a compaction")
        }
    };
    let count = held.len().checked_add(3).expect("held offer plus task, preamble and summary fits u32");
    let summary_bytes = skein_lib::len_u64(text.len());
    let mut content = List::with_capacity(count);
    content.push(Block::Text { text: conversation.task.clone(), replay: None }).expect("task slot");
    content.push(Block::Text { text: conversation.preamble.clone(), replay: None }).expect("preamble slot");
    content.push(Block::Text { text, replay: None }).expect("summary slot");
    for text in held.into_boxed() {
        content.push(Block::Text { text, replay: None }).expect("one held message per slot");
    }
    let content = content.into_boxed();
    let last = conversation.transcript.len().checked_sub(1).expect("summary instruction is last");
    let message = conversation.transcript.get_mut(last).expect("summary instruction is retained");
    conversation.summary = match message.content.first_mut().expect("one summary text") {
        Block::Text { text, .. } => mem::replace(text, Box::new([])),
        Block::Refusal { .. } | Block::ToolCall(_) | Block::ToolResult { .. } | Block::Opaque { .. } => {
            unreachable!("a compaction asks with the summary text last")
        }
    };
    let summary_tokens = usage.output_tokens.unwrap_or(u64::from(conversation.output));
    if let Some(llm) = next {
        let _previous = swap_model(conversation, llm);
    }
    let Some(bytes) = new_bytes(conversation, &content) else {
        return Some(super::history::limit(limits.history_bytes));
    };
    if super::count(content.len()) > limits.history_blocks {
        return Some(super::history::limit(u64::from(limits.history_blocks)));
    }
    if bytes > limits.history_bytes {
        return Some(super::history::limit(limits.history_bytes));
    }
    conversation.compaction = Compaction::Idle;
    conversation.window_turn = true;
    conversation.transcript = List::with_capacity(limits.history_messages);
    let place =
        super::history::Place::at(conversation, 0).expect("validated history limits admit the window opening message");
    place.append(conversation, Message { role: Role::User, content }, "replacement window admission");
    conversation.bytes = bytes;
    conversation.window = Window::fresh(number, summary_tokens);
    conversation.window.summary_bytes = summary_bytes;
    conversation.cursor.told = 0;
    super::tell_turn(conversation, out)
}

fn new_bytes(conversation: &Conversation, content: &[Block]) -> Option<u64> {
    spec_cost(&conversation.model, &conversation.system, &conversation.delegated, content)?
        .checked_add(match &conversation.backend {
            crate::record::Backend::Direct => 0,
            crate::record::Backend::Program { name } => skein_lib::len_u64(name.len()),
        })?
        .checked_add(conversation.namespace.owned_bytes()?)?
        .checked_add(super::ticket_bytes(&conversation.choice))?
        .checked_add(super::choice_bytes(conversation.choice_names.as_deref()))?
        .checked_add(conversation.final_turn.note_bytes())?
        .checked_add(skein_lib::len_u64(conversation.task.len()))?
        .checked_add(skein_lib::len_u64(conversation.summary.len()))?
        .checked_add(skein_lib::len_u64(conversation.preamble.len()))?
        .checked_add(match &conversation.effort {
            Some(effort) => skein_lib::len_u64(effort.len()),
            None => 0,
        })?
        .checked_add(match &conversation.spending.speed {
            Some(speed) => speed.owned_bytes()?,
            None => 0,
        })
}

pub(super) fn answered(
    conversation: &mut Conversation,
    id: skein_lib::Id<super::Session>,
    completion: crate::llm::Completion,
    env: &skein_lib::Env<Limits>,
    out: &mut Queue<Request>,
) -> super::State {
    match accept(conversation, completion, &env.limits, out) {
        Some(end) => super::finish(end),
        None => super::ask(conversation, id, 0, env, out),
    }
}

pub(super) fn accept(
    conversation: &mut Conversation,
    completion: crate::llm::Completion,
    limits: &Limits,
    out: &mut Queue<Request>,
) -> Option<End> {
    match content_cost(&completion.content) {
        Some(bytes)
            if bytes <= limits.completion_bytes
                && super::count(completion.content.len()) <= limits.completion_blocks => {}
        Some(_) | None => {
            release_provider(conversation);
            return Some(super::history::completion_limit(conversation, &completion.content, limits));
        }
    }
    let mut refused = completion.stop == Stop::Refusal;
    let mut text = false;
    for block in &completion.content {
        match block {
            Block::Refusal { .. } => refused = true,
            Block::Text { text: bytes, .. } => {
                for byte in bytes {
                    if !byte.is_ascii_whitespace() {
                        text = true;
                    }
                }
            }
            Block::ToolCall(_) | Block::ToolResult { .. } | Block::Opaque { .. } => {}
        }
    }
    let fault = if refused {
        Some(crate::NoSummary::Refused)
    } else if !text {
        Some(match completion.stop {
            Stop::MaxTokens => crate::NoSummary::Truncated,
            Stop::EndTurn | Stop::ToolUse | Stop::Refusal => crate::NoSummary::Malformed,
        })
    } else {
        None
    };
    if let Some(fault) = fault {
        release_provider(conversation);
        super::clear_pending(conversation);
        return Some(End::NoSummary { fault });
    }
    let text = summary_text(&completion.content);
    open_window(conversation, text, completion.usage, limits, out)
}

/// Join only summary text blocks, leaving other answer text policies unchanged.
fn summary_text(content: &[Block]) -> Box<[u8]> {
    let mut length = 0_usize;
    let mut parts = 0_usize;
    for part in content {
        let Some(text) = part.text() else { continue };
        length = length.checked_add(text.len()).expect("bounded summary text");
        parts = parts.checked_add(1).expect("bounded summary blocks");
    }
    let separators = parts.saturating_sub(1).checked_mul(2).expect("bounded summary separators");
    let mut written = Writer::new(length.checked_add(separators).expect("bounded joined summary"));
    let mut first = true;
    for part in content {
        let Some(text) = part.text() else { continue };
        if !first {
            written.put(b"\n\n").expect("measured separator");
        }
        written.put(text).expect("measured text");
        first = false;
    }
    written.finish()
}

pub(super) fn follow(conversation: &mut Conversation, facts: &mut crate::facts::Facts, request: &Request) {
    let opener = conversation.opener;
    match request {
        Request::Complete { .. } => match &mut conversation.compaction {
            Compaction::Asking { announced, .. } if !*announced => {
                *announced = true;
                facts.push(crate::FactKind::compaction_started(
                    opener,
                    conversation.window.number,
                    &conversation.model,
                    conversation.model_window,
                    conversation.output,
                    conversation.effort.as_deref(),
                ));
            }
            Compaction::Asking { .. } | Compaction::Idle | Compaction::ModelChange { .. } | Compaction::CarryOver => {}
        },
        Request::Turn { turn, .. } => match turn.kind {
            crate::record::Kind::Window(_) => facts.push(crate::FactKind::CompactionEnded {
                opener,
                window: conversation.window.number,
                end: crate::Compacted::Opened,
            }),
            crate::record::Kind::First(_) | crate::record::Kind::Ordinary => {}
        },
        Request::Ended { .. } if conversation.compaction.asking() => {
            facts.push(crate::FactKind::CompactionEnded {
                opener,
                window: conversation.window.number,
                end: crate::Compacted::Failed,
            });
            conversation.compaction = Compaction::Idle;
        }
        Request::Ended { .. }
        | Request::Part { .. }
        | Request::JobsCancelled { .. }
        | Request::RateLimitWait { .. }
        | Request::RateLimitWaitDone { .. }
        | Request::RateLimitOutlastsSession { .. }
        | Request::Opened { .. }
        | Request::Yielded { .. }
        | Request::Used { .. }
        | Request::Priced { .. }
        | Request::Cancel { .. }
        | Request::Yield { .. }
        | Request::Io { .. }
        | Request::Job { .. }
        | Request::CancelIo { .. }
        | Request::Delegate { .. }
        | Request::Withdraw { .. } => {}
    }
}

pub(super) fn restore(
    conversation: &mut Conversation,
    transcript: &mut crate::record::Transcript,
    window_llm: Option<crate::record::Llm>,
    bytes: &mut u64,
) -> Result<(), crate::record::Refusal> {
    let first = transcript.turns.first().expect("validated nonempty transcript");
    let last = transcript.turns.last().expect("validated nonempty transcript");
    let reported_output = last.usage.output_tokens;
    let window_llm = match window_llm {
        Some(llm) if llm.model == last.model && llm.model != conversation.model => Some(llm),
        Some(_) | None => None,
    };
    let mut messages = 0_u32;
    let mut following = 0_u32;
    for turn in &transcript.turns {
        for message in &turn.messages {
            messages = messages.checked_add(1).ok_or(crate::record::Refusal::TooLarge)?;
            if message.role == Role::Assistant {
                following = messages;
            }
        }
    }
    for message in &first.messages {
        if message.role == Role::User {
            if let Some(block) = message.content.first()
                && let Some(text) = block.text()
            {
                *bytes = bytes
                    .checked_sub(skein_lib::len_u64(conversation.task.len()))
                    .ok_or(crate::record::Refusal::TooLarge)?
                    .checked_add(skein_lib::len_u64(text.len()))
                    .ok_or(crate::record::Refusal::TooLarge)?;
                conversation.task = skein_lib::bytes::copy_of(text);
            }
            break;
        }
    }
    match first.kind {
        crate::record::Kind::Window(_) if transcript.turns.len() == 1 => {
            conversation.window = Window::fresh(1, first.usage.output_tokens.unwrap_or(u64::from(conversation.output)));
            conversation.window.following = messages;
            if let Some(block) = first.messages.first().expect("one window message").content.get(2)
                && let Some(text) = block.text()
            {
                conversation.window.summary_bytes = skein_lib::len_u64(text.len());
            }
        }
        crate::record::Kind::First(_) | crate::record::Kind::Window(_) | crate::record::Kind::Ordinary => {
            conversation.window.completed(last.usage, conversation.output, following, 0);
        }
    }
    carry_over(conversation, transcript, bytes)?;
    if let Some(llm) = window_llm {
        match conversation.compaction {
            Compaction::Idle => {
                // The old answer may not have reported how much output it used.
                if reported_output.is_none() {
                    conversation.window.last_output = window::Tokens(u64::from(llm.output));
                }
                remember_model(conversation, llm, bytes)?;
            }
            Compaction::CarryOver => {}
            Compaction::ModelChange { .. } | Compaction::Asking { .. } => unreachable!("the window is opening"),
        }
    }
    Ok(())
}

/// Carry a foreign window onto the charter's LLM, pricing only its portable history.
fn carry_over(
    conversation: &mut Conversation,
    transcript: &mut crate::record::Transcript,
    bytes: &mut u64,
) -> Result<(), crate::record::Refusal> {
    use crate::record::{Kind, Refusal};
    let first = transcript.turns.first().expect("validated nonempty history");
    let same_opening = match &first.kind {
        Kind::First(opener) | Kind::Window(opener) => {
            opener.account == conversation.account && opener.backend == conversation.backend
        }
        Kind::Ordinary => unreachable!("validated opening kind"),
    };
    if transcript.endpoint == Some(conversation.endpoint)
        && transcript.dialect == conversation.cursor.dialect
        && same_opening
    {
        return Ok(());
    }
    let mut messages = 0_u32;
    for turn in &mut transcript.turns {
        for message in &mut turn.messages {
            messages = messages.checked_add(1).ok_or(Refusal::TooLarge)?;
            portable_message(message, bytes)?;
        }
    }
    conversation.window.stage = WindowState::Used;
    conversation.window.following = messages;
    conversation.compaction = Compaction::CarryOver;
    Ok(())
}

/// Replace the charged content cost, admitting growth as well as released bytes.
fn portable_message(message: &mut Message, bytes: &mut u64) -> Result<(), crate::record::Refusal> {
    use crate::record::Refusal;
    let before = content_cost(&message.content).ok_or(Refusal::TooLarge)?;
    let content = mem::replace(&mut message.content, Box::new([]));
    let mut kept = List::with_capacity(super::count(content.len()));
    for block in content {
        if let Some(block) = portable(block) {
            kept.push(block).expect("one retained slot per old block");
        }
    }
    message.content = if kept.is_empty() {
        Box::new([Block::Text { text: skein_lib::bytes::copy_of(REASONING_NOT_CARRIED), replay: None }])
    } else {
        kept.into_boxed()
    };
    let after = content_cost(&message.content).ok_or(Refusal::TooLarge)?;
    *bytes = bytes.checked_sub(before).ok_or(Refusal::TooLarge)?.checked_add(after).ok_or(Refusal::TooLarge)?;
    Ok(())
}

fn portable(block: Block) -> Option<Block> {
    match block {
        Block::Opaque { .. } => None,
        Block::Text { text, .. } => Some(Block::Text { text, replay: None }),
        Block::Refusal { text, .. } => Some(Block::Refusal { text, replay: None }),
        Block::ToolCall(mut call) => {
            call.replay = None;
            Some(Block::ToolCall(call))
        }
        Block::ToolResult { id, result } => {
            let result = match result {
                crate::llm::Returned::Text { text, error, .. } => {
                    crate::llm::Returned::Text { text, error, replay: None }
                }
                value @ (crate::llm::Returned::Owned { .. }
                | crate::llm::Returned::Invalid { .. }
                | crate::llm::Returned::NotRun { .. }
                | crate::llm::Returned::Withdrawn) => value,
            };
            Some(Block::ToolResult { id, result })
        }
    }
}

/// A missing persisted session carries even a fresh restored window over once.
pub(super) fn session_gone(conversation: &mut Conversation, limits: &Limits) -> Option<End> {
    if conversation.gone_window == Some(conversation.window.number) || conversation.compaction.asking() {
        return Some(End::Failed {
            failure: Failure::SessionGone,
            evidence: Evidence::Unsent,
            detail: Box::default(),
            attempts: 1,
        });
    }
    conversation.gone_window = Some(conversation.window.number);
    forget_model(conversation);
    let mut messages = conversation.transcript.len().saturating_sub(1);
    let mut bytes = conversation.bytes;
    for index in 0..conversation.transcript.len() {
        let message = conversation.transcript.get_mut(index).expect("history message");
        if message.role == Role::Assistant {
            messages = index.checked_add(1).expect("bounded history");
        }
        if portable_message(message, &mut bytes).is_err() {
            return Some(window_limit(conversation, Evidence::Unsent, 0));
        }
    }
    conversation.bytes = bytes;
    match bytes.checked_add(conversation.reserved) {
        Some(held) if held <= limits.history_bytes && super::blocks_fit(conversation, 0, limits) => {}
        Some(_) | None => return Some(window_limit(conversation, Evidence::Unsent, 0)),
    }
    conversation.window.stage = WindowState::Used;
    conversation.window.following = messages;
    conversation.compaction = Compaction::CarryOver;
    None
}
