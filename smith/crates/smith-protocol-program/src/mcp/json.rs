//! Bounded JSON collection and spelling for protocol/programs-claude-code.md, section 1.3.
//! The collector retains complete values; subtree spelling preserves numbers
//! and decoded strings without guessing spans in escaped source text.

use super::{CallId, PROMPT_TOOL, Refused, Tool, Up};
use alloc::boxed::Box;
use skein_json::{Document, Kind, collector, tokenizer, writer::Encoder};
use skein_lib::List;

fn limits(bound: u32) -> collector::Limits {
    collector::Limits {
        tokenizer: tokenizer::Limits { depth: bound, string: bound, number: bound, chunk: bound, length: bound },
        tokens: bound.checked_add(2).expect("JSON token sentinel fits"),
        text: bound,
        skip: u64::from(bound),
    }
}

pub(crate) fn collect(bytes: &[u8]) -> Option<Document> {
    let bound = u32::try_from(bytes.len()).ok()?;
    if bound == 0 || bound > u32::MAX.checked_sub(2)? {
        return None;
    }
    collect_limited(bytes, limits(bound))
}

pub(crate) fn collect_limited(bytes: &[u8], limits: collector::Limits) -> Option<Document> {
    if limits.tokenizer.chunk == 0 || limits.tokenizer.length == u32::MAX {
        return None;
    }
    skein_json::parse(
        bytes,
        &limits.tokenizer,
        &skein_json::document::Limits { tokens: limits.tokens, text: limits.text },
    )
    .ok()
}

pub(crate) fn after(document: &Document, start: u32) -> Option<u32> {
    document.value_end(start)
}

pub(crate) fn field(document: &Document, object: u32, name: &[u8]) -> Option<u32> {
    let first = document.member(object, name)?;
    let mut next = document.value_end(first)?;
    for _ in 0..document.len() {
        let key = document.token(next)?;
        if key.kind == Kind::ObjectEnd {
            return Some(first);
        }
        if key.kind != Kind::Key || document.text(key)? == name {
            return None;
        }
        next = document.value_end(next.checked_add(1)?)?;
    }
    None
}

pub(crate) fn text(document: &Document, index: u32) -> Option<&[u8]> {
    let record = document.token(index)?;
    if record.kind == Kind::String { document.text(record) } else { None }
}

fn spell(encoder: &mut Encoder, document: &Document, start: u32, end: u32) {
    for index in start..end {
        let record = document.token(index).expect("validated subtree record");
        let text = document.text(record).expect("validated document text");
        match record.kind {
            Kind::ObjectStart => encoder.object_start(),
            Kind::ObjectEnd => encoder.object_end(),
            Kind::ArrayStart => encoder.array_start(),
            Kind::ArrayEnd => encoder.array_end(),
            Kind::Key => encoder.key(text),
            Kind::String => encoder.string(text),
            Kind::Number => encoder.number(text),
            Kind::True => encoder.boolean(true),
            Kind::False => encoder.boolean(false),
            Kind::Null => encoder.null(),
            Kind::Long => unreachable!("complete value filter retains every string"),
        }
    }
}

fn subtree_limits(document: &Document, length: u32) -> skein_json::writer::Limits {
    skein_json::writer::Limits { depth: document.len(), length }
}

/// Measure a canonical subtree without allocating its encoded bytes.
pub(crate) fn raw_length(document: &Document, index: u32) -> Option<u32> {
    let end = after(document, index)?;
    let limits = subtree_limits(document, u32::MAX);
    let mut measure = Encoder::measure(&limits);
    spell(&mut measure, document, index, end);
    measure.measured().ok()
}

pub(crate) fn raw(document: &Document, index: u32, bound: u32) -> Option<Box<[u8]>> {
    let end = after(document, index)?;
    let limits = subtree_limits(document, bound);
    let length = raw_length(document, index)?;
    if length > bound {
        return None;
    }
    let mut write = Encoder::write(length, &limits);
    spell(&mut write, document, index, end);
    Some(write.finish())
}

pub(crate) fn quote(bytes: &[u8], bound: u32) -> Option<Box<[u8]>> {
    let limits = skein_json::writer::Limits { depth: 1, length: bound };
    let mut measure = Encoder::measure(&limits);
    measure.string(bytes);
    let length = measure.measured().ok()?;
    let mut write = Encoder::write(length, &limits);
    write.string(bytes);
    Some(write.finish())
}

pub(crate) fn field_in(document: &Document, object: Option<u32>, name: &[u8]) -> Option<u32> {
    field(document, object?, name)
}

pub(crate) fn text_in(document: &Document, index: Option<u32>) -> Option<&[u8]> {
    text(document, index?)
}

// An absent type is narrowed to the object inputs smith already accepts.
// Explicit non-object types (including type arrays) are refused, not overwritten.
fn object_type(document: &Document) -> Option<bool> {
    if document.token(0)?.kind != Kind::ObjectStart {
        return None;
    }
    let mut typed = false;
    let mut next = 1;
    for _ in 0..document.len() {
        let key = document.token(next)?;
        if key.kind == Kind::ObjectEnd {
            return Some(typed);
        }
        let value = next.checked_add(1)?;
        if [b"oneOf".as_slice(), b"allOf", b"anyOf"].contains(&document.text(key)?) {
            return None;
        }
        if document.text(key)? == b"type" {
            if typed || text(document, value) != Some(b"object".as_slice()) {
                return None;
            }
            typed = true;
        }
        next = after(document, value)?;
    }
    None
}

fn spell_object(encoder: &mut Encoder, document: &Document) {
    encoder.object_start();
    encoder.key(b"type");
    encoder.string(b"object");
    spell(encoder, document, 1, document.len().checked_sub(1).expect("schema object end"));
    encoder.object_end();
}

fn object_schema(document: &Document, bound: u32) -> Option<Box<[u8]>> {
    let limits = subtree_limits(document, bound);
    let mut measure = Encoder::measure(&limits);
    spell_object(&mut measure, document);
    let length = measure.measured().ok()?;
    let mut write = Encoder::write(length, &limits);
    spell_object(&mut write, document);
    Some(write.finish())
}

/// The API requires an object root with alternatives nested beneath a property.
pub(crate) fn outcome_schema(schema: &[u8], bound: u32) -> Option<Box<[u8]>> {
    smith_protocol_llm::outcome_schema(schema, bound).ok()
}

/// Find the sole required outcome member before encoding it under the receiving bound.
pub(crate) fn outcome_value(document: &Document, object: u32) -> Option<u32> {
    let input = field(document, object, b"outcome")?;
    if input != object.checked_add(2)? || document.token(after(document, input)?)?.kind != Kind::ObjectEnd {
        return None;
    }
    Some(input)
}

/// Only the single required outcome member crosses into finish decoding.
pub(crate) fn outcome_input(document: &Document, object: u32, bound: u32) -> Option<Box<[u8]>> {
    raw(document, outcome_value(document, object)?, bound)
}

/// Program children read only (protocol/programs-claude-code.md, 1.10); every other schema byte is kept.
pub(crate) fn sub_agent_schema(schema: &[u8]) -> Box<[u8]> {
    let families = br#"["inspect","modify","shell"]"#;
    let start = skein_lib::bytes::find(schema, families).expect("direct sub_agent tool families");
    let end = start.checked_add(families.len()).expect("enum within direct schema");
    skein_lib::bytes::concat(&[
        schema.get(..start).expect("prefix before enum"),
        br#"["inspect"]"#,
        schema.get(end..).expect("suffix after enum"),
    ])
}

pub(super) fn tools(tools: Box<[Tool]>, bound: u32) -> Result<Box<[skein_mcp::Tool]>, Refused> {
    let count = u32::try_from(tools.len()).ok().ok_or(Refused::TooLarge)?;
    let capacity = count.checked_add(1).ok_or(Refused::TooLarge)?;
    let mut listed = List::with_capacity(capacity);
    for mut tool in tools {
        if tool.input_schema.len() > skein_lib::usize_of(bound)
            || !skein_lib::bytes::is_utf8(&tool.name)
            || !skein_lib::bytes::is_utf8(&tool.description)
        {
            return Err(Refused::TooLarge);
        }
        let Some(schema) = collect(&tool.input_schema) else {
            return Err(Refused::Schema { tool: tool.name });
        };
        match object_type(&schema) {
            Some(typed) if tool.name.as_ref() != PROMPT_TOOL => {
                if !typed {
                    tool.input_schema = object_schema(&schema, bound).ok_or(Refused::TooLarge)?;
                }
            }
            Some(_) | None => return Err(Refused::Schema { tool: tool.name }),
        }
        listed.push(listed_tool(tool)).expect("one slot per tool");
    }
    listed.push(listed_tool(Tool {
        name: Box::from(PROMPT_TOOL),
        description: Box::from(b"Ask smith before a built-in tool".as_slice()),
        input_schema: Box::from(br#"{"type":"object","properties":{"tool_name":{"type":"string"},"input":{"type":"object"},"tool_use_id":{"type":"string"}},"required":["tool_name","input"]}"#.as_slice()),
    })).expect("one slot for the prompt tool");
    Ok(listed.into_boxed())
}

fn listed_tool(tool: Tool) -> skein_mcp::Tool {
    skein_mcp::Tool {
        name: tool.name,
        description: tool.description,
        input_schema: tool.input_schema,
        read_only: None,
        destructive: None,
        idempotent: None,
        open_world: None,
    }
}

// Given::Tools records this spelling, including the bytes of a schema that
// came with an object type. Wire lists are rendered separately by skein-mcp.
pub(super) fn tool_list(tools: &[skein_mcp::Tool], bound: u32) -> Result<Box<[u8]>, Refused> {
    let mut bytes = List::with_capacity(bound);
    put(&mut bytes, b"{\"tools\":[")?;
    let mut separator: &[u8] = b"";
    for tool in tools {
        let name = quote(&tool.name, bound).ok_or(Refused::TooLarge)?;
        let description = quote(&tool.description, bound).ok_or(Refused::TooLarge)?;
        for part in [
            separator,
            b"{\"name\":",
            &name,
            b",\"description\":",
            &description,
            b",\"inputSchema\":",
            &tool.input_schema,
            b"}",
        ] {
            put(&mut bytes, part)?;
        }
        separator = b",";
    }
    put(&mut bytes, b"]}")?;
    Ok(bytes.into_boxed())
}

fn put(bytes: &mut List<u8>, part: &[u8]) -> Result<(), Refused> {
    for byte in part {
        match bytes.push(*byte) {
            Ok(()) => {}
            Err(_) => return Err(Refused::TooLarge),
        }
    }
    Ok(())
}

pub(super) fn prompt(call: CallId, arguments: &[u8], bound: u32) -> Option<Up> {
    let document = collect(arguments)?;
    let tool_name = text_in(&document, field(&document, 0, b"tool_name"))?;
    let input = field(&document, 0, b"input")?;
    if document.token(input)?.kind != Kind::ObjectStart {
        return None;
    }
    let tool_use_id = match text_in(&document, field(&document, 0, b"tool_use_id")) {
        Some(id) => Some(Box::from(id)),
        None => None,
    };
    Some(Up::Prompt { call, tool_name: Box::from(tool_name), input: raw(&document, input, bound)?, tool_use_id })
}
