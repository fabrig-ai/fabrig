//! Startup stream admission (smith/docs/design/protocol/programs-claude-code.md, sections 1.1 and 1.5).
//! Retains no stream state; checks complete init lines and encodes user and control input.

use crate::mcp::{self, json};
use alloc::boxed::Box;
use core::ops::Range;
use skein_json::{Document, Kind, collector, tokenizer, writer::Encoder};
use skein_lib::{Decimal, Writer};
use smith_domain::llm;

pub(super) fn limits(bound: u32, depth: u32, tokens: u32) -> collector::Limits {
    collector::Limits {
        tokenizer: tokenizer::Limits {
            depth,
            string: bound,
            number: 32.min(bound),
            chunk: 4096.min(bound),
            length: bound,
        },
        tokens,
        text: bound,
        skip: u64::from(bound),
    }
}

pub(super) fn collect(bytes: &[u8], depth: u32, tokens: u32) -> Option<Document> {
    json::collect_limited(bytes, limits(u32::try_from(bytes.len()).ok()?, depth, tokens))
}

pub(super) fn text_message(text: &[u8], maximum: u32) -> Option<Box<[u8]>> {
    let quoted = json::quote(text, maximum)?;
    let bytes = skein_lib::bytes::concat(&[
        b"{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":",
        &quoted,
        b"}}\n",
    ]);
    if bytes.len() > usize::try_from(maximum).ok()? {
        return None;
    }
    Some(bytes)
}

/// Validated tool and server arrays in a decoded init document, excluding their delimiters.
pub(super) struct Inventory {
    pub tools: Range<u32>,
    pub servers: Range<u32>,
}

/// The MCP handshake problem in an otherwise well-formed init.
pub(super) enum Handshake {
    /// No server was listed.
    MissingServer,
    /// The agent's only server was listed but not connected.
    Disconnected,
    /// The list named a foreign server or more than one server.
    UnexpectedServers,
    /// The list omitted a declared MCP tool.
    MissingTools,
    /// The list named a foreign, unknown or repeated MCP tool.
    UnexpectedTools,
}

impl Handshake {
    pub fn detail(&self) -> Box<[u8]> {
        let reason: &[u8] = match self {
            Self::MissingServer => b"no MCP server listed",
            Self::Disconnected => b"smith's MCP server is not connected",
            Self::UnexpectedServers => b"unexpected MCP server set",
            Self::MissingTools => b"missing MCP tools",
            Self::UnexpectedTools => b"unexpected or repeated MCP tools",
        };
        skein_lib::bytes::concat(&[b"smith: the program started without smith's tools: ", reason])
    }
}

fn array_elements(document: &Document, name: &[u8]) -> Option<Range<u32>> {
    let array = json::field(document, 0, name)?;
    if document.token(array)?.kind != Kind::ArrayStart {
        return None;
    }
    Some(array.checked_add(1)?..json::after(document, array)?.checked_sub(1)?)
}

pub(super) fn inventory(document: &Document) -> Option<Inventory> {
    let tools = array_elements(document, b"tools")?;
    for index in tools.clone() {
        json::text(document, index)?;
    }
    let servers = array_elements(document, b"mcp_servers")?;
    let mut index = servers.start;
    for _ in 0..document.len() {
        if index == servers.end {
            return Some(Inventory { tools, servers });
        }
        json::text_in(document, json::field(document, index, b"name"))?;
        json::text_in(document, json::field(document, index, b"status"))?;
        index = json::after(document, index)?;
    }
    None
}

/// Claude Code's system/init (`protocol/programs-claude-code.md`, 1.5) hides the
/// permission-prompt tool even though it remains callable. Accept it absent
/// or listed once, alongside every declared server tool.
pub(super) fn checked_init(document: &Document, inventory: &Inventory, tools: &[mcp::Tool]) -> Result<(), Handshake> {
    let server = inventory.servers.start;
    if inventory.servers.is_empty() {
        return Err(Handshake::MissingServer);
    }
    if json::after(document, server) != Some(inventory.servers.end)
        || json::text_in(document, json::field(document, server, b"name")) != Some(mcp::SERVER)
    {
        return Err(Handshake::UnexpectedServers);
    }
    if json::text_in(document, json::field(document, server, b"status")) != Some(b"connected") {
        return Err(Handshake::Disconnected);
    }
    let mut count = 0_usize;
    let mut prompt_listed = false;
    for index in inventory.tools.clone() {
        let name = json::text(document, index).expect("validated tool name");
        let suffix = match name.strip_prefix(b"mcp__smith__") {
            Some(suffix) => suffix,
            None if !name.starts_with(b"mcp__") => continue,
            None => return Err(Handshake::UnexpectedTools),
        };
        let mut known = suffix == mcp::PROMPT_TOOL;
        if known {
            prompt_listed = true;
        }
        for tool in tools {
            if suffix == tool.name.as_ref() {
                known = true;
            }
        }
        if !known {
            return Err(Handshake::UnexpectedTools);
        }
        // A repeated name cannot satisfy a missing declared tool.
        for earlier in inventory.tools.start..index {
            if json::text(document, earlier) == Some(name) {
                return Err(Handshake::UnexpectedTools);
            }
        }
        count = count.checked_add(1).expect("count bounded by stream tokens");
    }
    if count.checked_sub(usize::from(prompt_listed)) != Some(tools.len()) {
        return Err(Handshake::MissingTools);
    }
    Ok(())
}

pub(super) fn user_message(prompt: &llm::Prompt, maximum: u32) -> Option<Box<[u8]>> {
    let limits = skein_json::writer::Limits { depth: 8, length: maximum.checked_sub(1)? };
    let mut measure = Encoder::measure(&limits);
    user(&mut measure, prompt);
    let length = measure.measured().ok()?;
    let mut write = Encoder::write(length, &limits);
    user(&mut write, prompt);
    Some(skein_lib::bytes::concat(&[&write.finish(), b"\n"]))
}

fn user(json: &mut Encoder, prompt: &llm::Prompt) {
    json.object_start();
    json.key(b"type");
    json.string(b"user");
    json.key(b"message");
    json.object_start();
    json.key(b"role");
    json.string(b"user");
    json.key(b"content");
    json.array_start();
    for message in &prompt.messages {
        for block in &message.content {
            match block {
                llm::Block::Text { text, .. } => {
                    json.object_start();
                    json.key(b"type");
                    json.string(b"text");
                    json.key(b"text");
                    json.string(text);
                    json.object_end();
                }
                llm::Block::Opaque { .. }
                | llm::Block::Refusal { .. }
                | llm::Block::ToolCall { .. }
                | llm::Block::ToolResult { .. } => {}
            }
        }
    }
    json.array_end();
    json.object_end();
    json.object_end();
}

// "smith-" and the largest u64's twenty decimal digits.
pub(super) fn interrupt_id(sequence: u64) -> Box<[u8]> {
    let digits = Decimal::of(sequence);
    let mut writer = Writer::new(6_usize.checked_add(digits.as_bytes().len()).expect("interrupt id"));
    writer.put(b"smith-").expect("id prefix");
    writer.put(digits.as_bytes()).expect("id digits");
    writer.finish()
}

pub(super) fn interrupt_request(sequence: u64, maximum: u32) -> Option<Box<[u8]>> {
    let id = interrupt_id(sequence);
    let limits = skein_json::writer::Limits { depth: 8, length: maximum.checked_sub(1)? };
    let mut measure = Encoder::measure(&limits);
    interrupt(&mut measure, &id);
    let length = measure.measured().ok()?;
    let mut write = Encoder::write(length, &limits);
    interrupt(&mut write, &id);
    Some(skein_lib::bytes::concat(&[&write.finish(), b"\n"]))
}

fn interrupt(json: &mut Encoder, id: &[u8]) {
    json.object_start();
    json.key(b"type");
    json.string(b"control_request");
    json.key(b"request_id");
    json.string(id);
    json.key(b"request");
    json.object_start();
    json.key(b"subtype");
    json.string(b"interrupt");
    json.object_end();
    json.object_end();
}

#[cfg(test)]
pub(super) fn init(bytes: &[u8], tools: &[mcp::Tool], depth: u32, tokens: u32) -> bool {
    let document = collect(bytes, depth, tokens).expect("init fixture decodes");
    let inventory = inventory(&document).expect("well-formed init inventory");
    super::builtins::init_error(
        &document,
        inventory.tools.clone(),
        smith_domain::tools::Grants { inspect: false, modify: false, shell: false },
        false,
    )
    .is_none()
        && checked_init(&document, &inventory, tools).is_ok()
}

#[cfg(test)]
pub(super) mod tests;
