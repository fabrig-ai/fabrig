//! Content as translated for the observed provider request and received completion.
//! No replay envelope or credential enters an observation. The caller supplies
//! the bounded conversation cursor; `prompt` copies only the new part, and
//! `completion` preserves provider block order before policy decoding replaces
//! cut calls. Contracts: protocol/events.md, sections 3.5, 3.11 and 5.3.

use alloc::boxed::Box;

use skein_lib::{List, Time, Token};
use smith_events::{Block, Completion, Message, Prompt, Role};

use crate::{Cause, Error, Refusal};

/// One request's content selection, supplied by its service before translation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Observation {
    /// The first request in the current window includes system and tool names.
    pub first: bool,
    /// Already recorded history messages, including completed assistant messages.
    pub messages: u32,
}

/// A bounded protocol observation, drained by the service before its terminal.
#[derive(Debug)]
pub enum Measure {
    /// The observed translated request's new part, before the connection consumes it.
    Prompt { at: Time, owner: Token, prompt: Prompt },
    /// The provider's completion before tool decoding replaces cut inputs.
    Completion { at: Time, owner: Token, completion: Completion },
    /// A text or refusal piece; the service joins its request's response identity.
    Delta { at: Time, owner: Token, block: u32, text: Box<[u8]> },
    /// A provider names the call whose input is being written for the channel.
    Call { at: Time, owner: Token, index: u32, id: Box<[u8]>, name: Box<[u8]> },
    /// A provider appends bytes to a named call's input for the channel.
    Arguments { at: Time, owner: Token, index: u32, bytes: Box<[u8]> },
    /// A program reports a failed attempt and begins its next attempt.
    Retried { at: Time, owner: Token, status: Option<u16>, retry_ms: Option<u64> },
    /// The worker stopped asking for summaries on one Responses tuple; carries no tuple or provider text.
    SummaryUnsupported { at: Time },
    /// The connection's observed transport measures, including absent observations.
    Terminal { owner: Token, measures: skein_llm_connection::Measures },
}

pub(crate) fn prompt(
    input: &skein_llm::Prompt,
    observation: Observation,
    limits: &skein_llm::client::Limits,
) -> Result<Prompt, Error> {
    let (system, tools) = if observation.first {
        let mut tools = List::with_capacity(u32::try_from(input.tools.len()).or(Err(Error::Limit))?);
        for tool in &input.tools {
            tools.push(tool.name.clone()).expect("one name per admitted tool");
        }
        (Some(input.instructions.clone()), Some(tools))
    } else {
        (None, None)
    };
    let since = usize::try_from(observation.messages).expect("u32 fits usize");
    let appended = input.messages.get(since..).ok_or(Error::Invalid { cause: Cause::Smith(Refusal::Observation) })?;
    let mut messages = List::with_capacity(u32::try_from(appended.len()).or(Err(Error::Limit))?);
    for message in appended {
        let role = match message.role {
            skein_llm::Role::User => Role::User,
            skein_llm::Role::Assistant => Role::Assistant,
        };
        messages.push(Message { role, blocks: blocks(&message.content, limits)? }).expect("admitted new part");
    }
    Ok(Prompt { system, tools, messages })
}

pub(crate) fn completion(
    input: &skein_llm::Completion,
    limits: &skein_llm::client::Limits,
) -> Result<Completion, Error> {
    Ok(Completion { blocks: blocks(&input.content, limits)? })
}

fn blocks(input: &[skein_llm::Block], limits: &skein_llm::client::Limits) -> Result<List<Block>, Error> {
    let mut output = List::with_capacity(u32::try_from(input.len()).or(Err(Error::Limit))?);
    for block in input {
        let observed = match block {
            skein_llm::Block::Text { text, replay: _ } => Block::Text { text: text.clone() },
            skein_llm::Block::Refusal { text, replay: _ } => Block::Refusal { text: text.clone() },
            skein_llm::Block::ToolCall { id, name, arguments, replay: _ } => {
                Block::Call { call: id.clone(), tool: name.clone(), input: arguments.clone() }
            }
            skein_llm::Block::Oversize { id, name, bytes } => {
                Block::Oversized { call: id.clone(), tool: name.clone(), bytes: *bytes }
            }
            skein_llm::Block::Cut { id, name, arguments } => {
                Block::Cut { call: id.clone(), tool: name.clone(), input: arguments.clone() }
            }
            skein_llm::Block::ToolResult { id, text, is_error } => {
                Block::Result { call: id.clone(), error: *is_error, text: text.clone() }
            }
            skein_llm::Block::Reasoning { replay } => {
                let replay_limits = crate::limits::replay_limits(limits).ok_or(Error::Limit)?;
                let encoded = match replay.to_bytes(&replay_limits) {
                    Ok(encoded) => encoded,
                    Err(error) => return Err(Error::from_client(error)),
                };
                Block::Opaque { bytes: skein_lib::len_u64(encoded.len()) }
            }
            skein_llm::Block::Dropped { bytes } => Block::Opaque { bytes: *bytes },
        };
        output.push(observed).expect("one observation per admitted block");
    }
    Ok(output)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "deterministic test fixtures use ordinary Rust parsing and containers"
    )]
    fn typed_prompt_capture_preserves_text_and_tool_input_without_a_credential() {
        let input = skein_llm::Prompt {
            model: b"model".to_vec().into(),
            instructions: b"system instructions".to_vec().into(),
            tools: Box::new([]),
            choice: skein_llm::ToolChoice::Auto,
            messages: Box::new([skein_llm::Message {
                role: skein_llm::Role::User,
                content: Box::new([
                    skein_llm::Block::Text { text: b"request".to_vec().into(), replay: None },
                    skein_llm::Block::ToolCall {
                        id: b"id".to_vec().into(),
                        name: b"inspect".to_vec().into(),
                        arguments: b"input".to_vec().into(),
                        replay: None,
                    },
                ]),
            }]),
            reasoning_effort: None,
            speed: None,
            affinity: None,
            max_output_tokens: Some(10),
        };
        let captured = prompt(&input, Observation { first: true, messages: 0 }, &skein_llm_kit::limits())
            .expect("bounded translated prompt");
        assert_eq!(captured.system.as_deref(), Some(b"system instructions".as_slice()));
        assert_eq!(captured.tools.expect("first request carries its names").len(), 0);
        assert_eq!(captured.messages.get(0).expect("observed task").role, Role::User);
        assert_eq!(
            captured.messages.get(0).expect("observed task").blocks.as_slice(),
            &[
                Block::Text { text: b"request".to_vec().into() },
                Block::Call {
                    call: b"id".to_vec().into(),
                    tool: b"inspect".to_vec().into(),
                    input: b"input".to_vec().into()
                },
            ]
        );
    }

    #[test]
    #[expect(
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "deterministic test fixtures use ordinary Rust parsing and containers"
    )]
    fn completed_content_preserves_cut_arguments_and_provider_block_order() {
        let input = skein_llm::Completion {
            content: vec![
                skein_llm::Block::Text { text: b"first".to_vec().into(), replay: None },
                skein_llm::Block::Cut {
                    id: b"cut".to_vec().into(),
                    name: b"shell".to_vec().into(),
                    arguments: b"{\"command\":".to_vec().into(),
                },
                skein_llm::Block::Oversize { id: b"big".to_vec().into(), name: b"write".to_vec().into(), bytes: 8193 },
                skein_llm::Block::Dropped { bytes: 65537 },
                skein_llm::Block::Refusal { text: b"last".to_vec().into(), replay: None },
            ]
            .into_boxed_slice(),
            stop: skein_llm::Stop::MaxTokens,
            usage: skein_llm::Usage { input: None, output: None, cache_read: None, cache_write: None, reasoning: None },
            served: None,
        };
        let observed = completion(&input, &skein_llm_kit::limits()).expect("valid deterministic fixture");
        assert_eq!(
            observed.blocks.as_slice(),
            &[
                Block::Text { text: b"first".to_vec().into() },
                Block::Cut {
                    call: b"cut".to_vec().into(),
                    tool: b"shell".to_vec().into(),
                    input: b"{\"command\":".to_vec().into()
                },
                Block::Oversized { call: b"big".to_vec().into(), tool: b"write".to_vec().into(), bytes: 8193 },
                Block::Opaque { bytes: 65537 },
                Block::Refusal { text: b"last".to_vec().into() },
            ]
        );
    }

    #[test]
    #[expect(
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "deterministic test fixtures use ordinary Rust parsing and containers"
    )]
    fn request_new_parts_omit_previous_completions_and_retries_are_empty() {
        let mut input = skein_llm::Prompt {
            model: b"model".to_vec().into(),
            instructions: b"observed system".to_vec().into(),
            tools: Box::new([]),
            choice: skein_llm::ToolChoice::Auto,
            messages: vec![skein_llm::Message {
                role: skein_llm::Role::User,
                content: vec![skein_llm::Block::Text { text: b"task".to_vec().into(), replay: None }].into(),
            }]
            .into(),
            reasoning_effort: None,
            speed: None,
            affinity: None,
            max_output_tokens: None,
        };
        let limits = skein_llm_kit::limits();
        let first =
            prompt(&input, Observation { first: true, messages: 0 }, &limits).expect("valid deterministic fixture");
        assert_eq!(first.system.as_deref(), Some(b"observed system".as_slice()));
        assert_eq!(first.tools.expect("valid deterministic fixture").len(), 0);
        assert_eq!(first.messages.len(), 1);
        let mut messages = input.messages.to_vec();
        messages.push(skein_llm::Message {
            role: skein_llm::Role::Assistant,
            content: vec![skein_llm::Block::Text {
                text: b"already in response.completed".to_vec().into(),
                replay: None,
            }]
            .into(),
        });
        messages.push(skein_llm::Message {
            role: skein_llm::Role::User,
            content: vec![skein_llm::Block::ToolResult {
                id: b"call".to_vec().into(),
                text: b"observed rendered result [cut]".to_vec().into(),
                is_error: true,
            }]
            .into(),
        });
        input.messages = messages.into();
        let next =
            prompt(&input, Observation { first: false, messages: 2 }, &limits).expect("valid deterministic fixture");
        assert_eq!(next.system, None);
        assert_eq!(next.tools, None);
        assert_eq!(
            next.messages.as_slice(),
            &[Message {
                role: Role::User,
                blocks: {
                    let mut blocks = List::with_capacity(1);
                    blocks
                        .push(Block::Result {
                            call: b"call".to_vec().into(),
                            error: true,
                            text: b"observed rendered result [cut]".to_vec().into(),
                        })
                        .expect("valid deterministic fixture");
                    blocks
                }
            }]
        );
        let retry =
            prompt(&input, Observation { first: false, messages: 3 }, &limits).expect("valid deterministic fixture");
        assert!(retry.messages.is_empty());
        assert_eq!(retry.system, None);
        assert_eq!(retry.tools, None);
        assert_eq!(
            prompt(&input, Observation { first: false, messages: 4 }, &limits),
            Err(Error::Invalid { cause: Cause::Smith(Refusal::Observation) })
        );
    }
}
