//! Program content observations (smith/docs/design/protocol/events.md, 3.5, 3.10–3.11;
//! smith/docs/design/protocol/programs-claude-code.md, 1.5).
//! Holds one hand-off's new user text or one stream line's measures. No native
//! transport timings are inferred. The service drains through `pop_measure`.

use super::Complete;
use super::{Backend, Bound, Rejection, policy, turns};
use crate::mcp::json;
use alloc::boxed::Box;
use skein_json::Document;
use skein_lib::{List, Time, Token};
use smith_domain::llm;
use smith_events::{Block, Completion, Message, Prompt, Role};
use smith_protocol_llm::{self as protocol, Measure};

pub(super) const MEASURES: u32 = 16;
const PROGRAM_TOOLS: usize = policy::BUILTINS.len() + 1;

pub(super) fn capacity(settings: &super::Settings) -> Option<u32> {
    MEASURES.checked_add(settings.receiving.max_completion_blocks)
}

impl Backend {
    /// The number of observations waiting for the owner to drain.
    #[must_use]
    pub fn pending_measures(&self) -> u32 {
        self.measures.len()
    }

    /// Drain one bounded observation before consuming the corresponding domain terminal.
    pub fn pop_measure(&mut self) -> Option<Measure> {
        self.measures.pop()
    }

    pub(super) fn begin_prompt(&mut self, observed: bool) {
        self.prompt_pending = None;
        self.prompt_due = observed;
    }

    pub(super) fn first_prompt_measure(&mut self, _at: Time) {
        let prompt = match self.current.request() {
            Some(Complete { prompt, observation: Some(_), .. }) => prompt,
            Some(Complete { observation: None, .. }) | None => return,
        };
        let mut count = 0_u32;
        for message in &prompt.messages {
            for block in &message.content {
                match block {
                    llm::Block::Text { .. } => count = count.checked_add(1).expect("admitted prompt blocks"),
                    llm::Block::Opaque { .. }
                    | llm::Block::Refusal { .. }
                    | llm::Block::ToolCall { .. }
                    | llm::Block::ToolResult { .. } => {}
                }
            }
        }
        let mut blocks = List::with_capacity(count);
        for message in &prompt.messages {
            for block in &message.content {
                match block {
                    llm::Block::Text { text, .. } => {
                        blocks.push(Block::Text { text: text.clone() }).expect("counted text");
                    }
                    llm::Block::Opaque { .. }
                    | llm::Block::Refusal { .. }
                    | llm::Block::ToolCall { .. }
                    | llm::Block::ToolResult { .. } => {}
                }
            }
        }
        self.prompt_pending = Some(blocks);
    }

    pub(super) fn prompt_measure(&mut self, at: Time, text: Option<&[u8]>) {
        if !self.prompt_due {
            return;
        }
        match text {
            None => {}
            Some(text) => self.prompt_text_measure(at, text.into()),
        }
    }

    pub(super) fn prompt_text_measure(&mut self, _at: Time, text: Box<[u8]>) {
        if !self.prompt_due {
            return;
        }
        let mut blocks = List::with_capacity(1);
        blocks.push(Block::Text { text }).expect("one user text");
        self.prompt_pending = Some(blocks);
    }

    pub(super) fn flush_prompt_measure(&mut self, at: Time) {
        let blocks = self.prompt_pending.take();
        self.offer_prompt(at, blocks);
    }

    fn offer_prompt(&mut self, at: Time, blocks: Option<List<Block>>) {
        if !core::mem::replace(&mut self.prompt_due, false) {
            return;
        }
        let (owner, prompt, observation) = match self.current.request() {
            Some(Complete { owner, prompt, observation: Some(observation), .. }) => (*owner, prompt, observation),
            Some(Complete { observation: None, .. }) | None => return,
        };
        let (system, tools) = if self.compaction() {
            (Some(prompt.system.clone()), Some(List::with_capacity(0)))
        } else if observation.first {
            let server = self.tools();
            let mut names = List::with_capacity(
                u32::try_from(server.len())
                    .expect("bounded names")
                    .checked_add(u32::try_from(PROGRAM_TOOLS).expect("six built-ins plus permission tool"))
                    .expect("built-ins and permission tool"),
            );
            for tool in server {
                names.push(tool.name).expect("server inventory");
            }
            names.push(crate::mcp::PROMPT_TOOL.into()).expect("permission tool");
            for tool in policy::BUILTINS {
                if tool.granted(prompt.tools) {
                    names.push(tool.name().into()).expect("six built-ins");
                }
            }
            (Some(prompt.system.clone()), Some(names))
        } else {
            (None, None)
        };
        let mut messages = List::with_capacity(1);
        if let Some(blocks) = blocks {
            messages.push(Message { role: Role::User, blocks }).expect("one sent user line");
        }
        self.measures.push(Measure::Prompt { at, owner, prompt: Prompt { system, tools, messages } });
    }

    pub(super) fn terminal_measure(&mut self, at: Time, owner: Token) {
        self.flush_deltas(at);
        self.flush_prompt_measure(at);
        self.measures.push(Measure::Terminal { owner, measures: protocol::Measures::none() });
    }

    pub(super) fn completion_measure(&mut self, at: Time, owner: Token, completion: &llm::Completion) {
        self.flush_prompt_measure(at);
        match self.current.request() {
            Some(Complete { observation: Some(_), .. }) => {}
            Some(Complete { observation: None, .. }) | None => return,
        }
        let mut blocks = List::with_capacity(u32::try_from(completion.content.len()).expect("bounded blocks"));
        for block in &completion.content {
            let block = match block {
                llm::Said::Text { text, .. } => Block::Text { text: text.clone() },
                llm::Said::Refusal { text, .. } => Block::Refusal { text: text.clone() },
                llm::Said::ToolCall { id, name, input, .. } => {
                    Block::Call { call: id.clone(), tool: name.clone(), input: input.clone() }
                }
                llm::Said::Opaque { bytes } => Block::Opaque { bytes: skein_lib::len_u64(bytes.len()) },
            };
            blocks.push(block).expect("one capture per block");
        }
        self.measures.push(Measure::Completion { at, owner, completion: Completion { blocks } });
    }

    pub(super) fn partial_measure(&mut self, at: Time, document: &Document, event: u32) -> Result<(), Rejection> {
        let Some(Complete { owner, deltas, .. }) = self.current.request() else { return Ok(()) };
        let owner = *owner;
        let deltas = *deltas;
        if (!deltas.text && !deltas.input) || self.current.owner() != Some(owner) {
            return Ok(());
        }
        match json::text_in(document, json::field(document, event, b"type")) {
            Some(b"content_block_start") if deltas.input => self.partial_call(at, owner, document, event)?,
            Some(b"content_block_stop") if deltas.text => self.flush_delta(at, turns::event_index(document, event)?),
            Some(b"message_stop") if deltas.text => self.flush_deltas(at),
            Some(b"content_block_delta") => self.partial_delta(at, owner, deltas, document, event)?,
            Some(_) | None => {}
        }
        Ok(())
    }

    fn partial_call(&mut self, at: Time, owner: Token, document: &Document, event: u32) -> Result<(), Rejection> {
        let block = json::field(document, event, b"content_block");
        if json::text_in(document, json::field_in(document, block, b"type")) != Some(b"tool_use") {
            return Ok(());
        }
        let index = turns::event_index(document, event)?;
        let id = json::text_in(document, json::field_in(document, block, b"id")).ok_or(Rejection::Malformed)?;
        let name = json::text_in(document, json::field_in(document, block, b"name")).ok_or(Rejection::Malformed)?;
        self.measures.push(Measure::Call { at, owner, index, id: id.into(), name: turns::tool_name(name).into() });
        Ok(())
    }

    fn partial_delta(
        &mut self,
        at: Time,
        owner: Token,
        wanted: protocol::Deltas,
        document: &Document,
        event: u32,
    ) -> Result<(), Rejection> {
        let delta = json::field(document, event, b"delta");
        let field: &[u8] = match json::text_in(document, json::field_in(document, delta, b"type")) {
            Some(b"text_delta") if wanted.text => b"text",
            Some(b"input_json_delta") if wanted.input => b"partial_json",
            Some(_) | None => return Ok(()),
        };
        let bytes = json::text_in(document, json::field_in(document, delta, field)).ok_or(Rejection::Malformed)?;
        let index = turns::event_index(document, event)?;
        turns::check_bound(
            Bound::Delta,
            skein_lib::len_u64(bytes.len()),
            u64::from(self.settings.translation.client.answer),
        )?;
        turns::check_bound(
            Bound::Blocks,
            u64::from(index).saturating_add(1),
            u64::from(self.settings.receiving.max_completion_blocks),
        )?;
        if field == b"text" {
            self.text_delta(at, owner, index, bytes).ok_or(Rejection::Malformed)?;
        } else {
            self.measures.push(Measure::Arguments { at, owner, index, bytes: bytes.into() });
        }
        Ok(())
    }

    pub(super) fn retry_measure(&mut self, at: Time, document: &Document) {
        self.flush_prompt_measure(at);
        self.flush_deltas(at);
        if let Some(owner) = self.current.owner() {
            let status = match turns::number(document, json::field(document, 0, b"error_status")) {
                Some(status) => u16::try_from(status).ok(),
                None => None,
            };
            let retry_ms = turns::number(document, json::field(document, 0, b"retry_delay_ms"));
            self.measures.push(Measure::Retried { at, owner, status, retry_ms });
        }
    }
}
