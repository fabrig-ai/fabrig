use crate::openai::{DecodeError, Json, Limits, json};
use alloc::boxed::Box;
use skein_json::{Document, Kind, writer::Encoder};
use skein_lib::{List, bytes, usize_of};

pub(crate) const VERBOSITY: &[u8] = b"low";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    User,
    Assistant,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Input {
    Message { role: Role, text: Box<[u8]>, id: Option<Box<[u8]>>, phase: Option<Box<[u8]>>, refusal: bool },
    FunctionCall { call_id: Box<[u8]>, item_id: Option<Box<[u8]>>, name: Box<[u8]>, arguments: Box<[u8]> },
    FunctionOutput { call_id: Box<[u8]>, output: Box<[u8]> },
    Opaque { value: Json },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Tool {
    pub name: Box<[u8]>,
    pub description: Box<[u8]>,
    pub schema: Json,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Request {
    pub model: Box<[u8]>,
    pub instructions: Box<[u8]>,
    pub tools: Box<[Tool]>,
    pub input: Box<[Input]>,
    pub effort: Option<Box<[u8]>>,
    /// Whether to ask for an automatic reasoning summary when effort is set.
    pub reasoning_summary: bool,
    pub prompt_cache_key: Option<Box<[u8]>>,
    /// Requested serving tier, in the provider's vocabulary.
    pub service_tier: Option<Box<[u8]>>,
    pub choice: crate::ToolChoice,
}
pub fn encode_request(request: &Request, limits: &Limits) -> Result<Box<[u8]>, DecodeError> {
    let len = measure_request(request, limits)?;
    let bounded = skein_json::writer::Limits { depth: limits.depth, length: limits.request };
    let mut write = Encoder::write(len, &bounded);
    write_request(&mut write, request, limits);
    Ok(write.finish())
}
/// Validates and measures without allocating the request's body.
pub fn measure_request(request: &Request, limits: &Limits) -> Result<u32, DecodeError> {
    validate(request, limits)?;
    let bounded = skein_json::writer::Limits { depth: limits.depth, length: limits.request };
    let mut measure = Encoder::measure(&bounded);
    write_request(&mut measure, request, limits);
    crate::openai::common::measured(measure, bounded, crate::Cap::Request)
}
fn validate(request: &Request, limits: &Limits) -> Result<(), DecodeError> {
    if let Some(tier) = &request.service_tier
        && !crate::speed::valid(tier)
    {
        return Err(DecodeError::Malformed);
    }
    if request.tools.len() > usize_of(limits.tools) {
        return Err(DecodeError::limit(crate::Cap::Tools, limits.tools));
    }
    if request.input.len() > usize_of(limits.history_items) {
        return Err(DecodeError::limit(crate::Cap::HistoryItems, limits.history_items));
    }
    for tool in &request.tools {
        if json::kind(tool.schema.view(), 0) != Some(Kind::ObjectStart) {
            return Err(DecodeError::WrongType);
        }
    }
    for input in &request.input {
        match input {
            Input::Opaque { value } => {
                let mut next = 0;
                for _token in 0..json::len(value.view()) {
                    if super::response::reasoning::replay_item(value, &mut next)?.is_none() {
                        break;
                    }
                }
            }
            Input::Message { role, refusal, .. } => match role {
                Role::User if *refusal => return Err(DecodeError::WrongType),
                Role::User | Role::Assistant => {}
            },
            Input::FunctionCall { .. } | Input::FunctionOutput { .. } => {}
        }
    }
    Ok(())
}
pub(crate) fn write_tools(out: &mut Encoder, tools: &[Tool]) {
    out.array_start();
    for tool in tools {
        out.object_start();
        out.key(b"type");
        out.string(b"function");
        out.key(b"name");
        out.string(&tool.name);
        out.key(b"description");
        out.string(&tool.description);
        out.key(b"parameters");
        tool.schema.write(out);
        out.key(b"strict");
        out.boolean(false);
        out.object_end();
    }
    out.array_end();
}
fn write_request(out: &mut Encoder, request: &Request, limits: &Limits) {
    out.object_start();
    out.key(b"model");
    out.string(&request.model);
    out.key(b"instructions");
    out.string(&request.instructions);
    out.key(b"stream");
    out.boolean(true);
    out.key(b"store");
    out.boolean(false);
    out.key(b"include");
    out.array_start();
    out.string(b"reasoning.encrypted_content");
    out.array_end();
    out.key(b"tools");
    write_tools(out, &request.tools);
    out.key(b"tool_choice");
    out.string(match &request.choice {
        crate::ToolChoice::Auto | crate::ToolChoice::Only(_) => b"auto",
        crate::ToolChoice::None => b"none",
    });
    out.key(b"parallel_tool_calls");
    out.boolean(limits.calls_per_response > 1);
    out.key(b"input");
    out.array_start();
    for input in &request.input {
        write_input(out, input);
    }
    out.array_end();
    write_reasoning_options(out, request.effort.as_deref(), request.reasoning_summary);
    if let Some(key) = &request.prompt_cache_key {
        out.key(b"prompt_cache_key");
        out.string(key);
    }
    if let Some(tier) = &request.service_tier {
        out.key(b"service_tier");
        out.string(tier);
    }
    out.key(b"text");
    out.object_start();
    out.key(b"verbosity");
    out.string(VERBOSITY);
    out.object_end();
    out.object_end();
}
pub(crate) fn write_reasoning_options(out: &mut Encoder, effort: Option<&[u8]>, summary: bool) {
    if let Some(effort) = effort {
        out.key(b"reasoning");
        out.object_start();
        out.key(b"effort");
        out.string(effort);
        if summary {
            out.key(b"summary");
            out.string(b"auto");
        }
        out.object_end();
    }
}

/// The replay keeps the native item and its member order, but not the readable summary.
pub(crate) fn write_replay_item(out: &mut Encoder, view: (&Document, json::Span), reasoning: bool) {
    if !reasoning {
        json::write_view(out, view);
        return;
    }
    out.object_start();
    let mut at = 1_u32;
    let mut has_summary = false;
    for _step in 0..json::len(view) {
        if json::kind(view, at) == Some(Kind::ObjectEnd) {
            break;
        }
        let key = json::record_text(view, at).expect("admitted object key");
        let value = at.checked_add(1).expect("a key has a value");
        out.key(key);
        if key == b"summary" {
            at = json::span(view, value).expect("admitted summary value");
            has_summary = true;
            out.array_start();
            out.array_end();
        } else {
            let member = json::value_at(view, value).expect("admitted object member");
            at = value.checked_add(json::len(member)).expect("member end fits within the view");
            json::write_view(out, member);
        }
    }
    if !has_summary {
        out.key(b"summary");
        out.array_start();
        out.array_end();
    }
    out.object_end();
}

fn write_opaque(out: &mut Encoder, value: &Json) {
    let mut next = 0;
    for _token in 0..json::len(value.view()) {
        let Some(item) = super::response::reasoning::replay_item(value, &mut next).expect("admitted replay objects")
        else {
            break;
        };
        let reasoning = match item.0.member(json::offset(item), b"type") {
            Some(kind) => match item.0.token(kind) {
                Some(token) => token.kind == Kind::String && item.0.text(token) == Some(b"reasoning"),
                None => false,
            },
            None => false,
        };
        write_replay_item(out, item, reasoning);
    }
}

fn write_input(out: &mut Encoder, input: &Input) {
    match input {
        Input::Opaque { value } => write_opaque(out, value),
        Input::Message { role, text, id, phase, refusal } => {
            out.object_start();
            out.key(b"type");
            out.string(b"message");
            out.key(b"role");
            out.string(match role {
                Role::User => b"user",
                Role::Assistant => b"assistant",
            });
            if let Some(id) = id {
                out.key(b"id");
                out.string(id);
            }
            if let Some(phase) = phase {
                out.key(b"phase");
                out.string(phase);
            }
            out.key(b"content");
            out.array_start();
            out.object_start();
            out.key(b"type");
            out.string(match role {
                Role::User => b"input_text",
                Role::Assistant => {
                    if *refusal {
                        b"refusal"
                    } else {
                        b"output_text"
                    }
                }
            });
            out.key(if *refusal { b"refusal" } else { b"text" });
            out.string(text);
            out.object_end();
            out.array_end();
            out.object_end();
        }
        Input::FunctionCall { call_id, item_id, name, arguments } => {
            out.object_start();
            out.key(b"type");
            out.string(b"function_call");
            out.key(b"call_id");
            out.string(call_id);
            if let Some(id) = item_id {
                out.key(b"id");
                out.string(id);
            }
            out.key(b"name");
            out.string(name);
            out.key(b"arguments");
            out.string(arguments);
            out.object_end();
        }
        Input::FunctionOutput { call_id, output } => {
            out.object_start();
            out.key(b"type");
            out.string(b"function_call_output");
            out.key(b"call_id");
            out.string(call_id);
            out.key(b"output");
            out.string(output);
            out.object_end();
        }
    }
}
pub fn decode_request(value: &Json, limits: &Limits) -> Result<Request, DecodeError> {
    let mut admission = Encoder::measure(&skein_json::writer::Limits { depth: limits.depth, length: limits.request });
    value.write(&mut admission);
    let _length = crate::openai::common::measured(
        admission,
        skein_json::writer::Limits { depth: limits.depth, length: limits.request },
        crate::Cap::Request,
    )?;
    let tokens = value.view();
    if !json::boolean(json::value_at(tokens, json::required(tokens, b"stream")?)?)?
        || json::boolean(json::value_at(tokens, json::required(tokens, b"store")?)?)?
    {
        return Err(DecodeError::Malformed);
    }
    let instructions = json::text(json::value_at(tokens, json::required(tokens, b"instructions")?)?)?;
    let model = json::text(json::value_at(tokens, json::required(tokens, b"model")?)?)?;
    let mut tools = List::with_capacity(limits.tools);
    if let Some(values) = json::optional_at(tokens, json::field(tokens, b"tools")?)? {
        for &offset in &json::array_limit(values, limits.tools, crate::Cap::Tools)? {
            let tool = json::value_at(values, offset)?;
            if json::text_ref(json::value_at(tool, json::required(tool, b"type")?)?)? != b"function" {
                return Err(DecodeError::WrongType);
            }
            let description = match json::optional_at(tool, json::field(tool, b"description")?)? {
                Some(value) => json::text(value)?,
                None => bytes::copy_of(b""),
            };
            let tool = Tool {
                name: json::text(json::value_at(tool, json::required(tool, b"name")?)?)?,
                description,
                schema: Json::from_view(
                    json::value_at(tool, json::required(tool, b"parameters")?)?,
                    &limits.request_document(),
                )?,
            };
            if tools.push(tool).is_err() {
                return Err(DecodeError::limit(crate::Cap::Tools, limits.tools));
            }
        }
    }
    let values = json::value_at(tokens, json::required(tokens, b"input")?)?;
    let mut input = List::with_capacity(limits.history_items);
    for &offset in &json::array_limit(values, limits.history_items, crate::Cap::HistoryItems)? {
        let item = read_input(json::value_at(values, offset)?, limits)?;
        if input.push(item).is_err() {
            return Err(DecodeError::limit(crate::Cap::HistoryItems, limits.history_items));
        }
    }
    let mut effort = None;
    let mut reasoning_summary = false;
    if let Some(reasoning) = json::optional_at(tokens, json::field(tokens, b"reasoning")?)? {
        effort = optional_text(reasoning, b"effort")?;
        if let Some(summary) = json::optional_at(reasoning, json::field(reasoning, b"summary")?)? {
            reasoning_summary = json::text_ref(summary) == Ok(b"auto".as_slice());
        }
    }
    let choice = match json::optional_at(tokens, json::field(tokens, b"tool_choice")?)? {
        Some(value) => match json::text_ref(value)? {
            b"auto" => crate::ToolChoice::Auto,
            b"none" => crate::ToolChoice::None,
            _ => return Err(DecodeError::WrongType),
        },
        None => crate::ToolChoice::Auto,
    };
    let prompt_cache_key = optional_text(tokens, b"prompt_cache_key")?;
    let request = Request {
        model,
        instructions,
        tools: tools.into_boxed(),
        input: input.into_boxed(),
        effort,
        reasoning_summary,
        prompt_cache_key,
        service_tier: optional_text(tokens, b"service_tier")?,
        choice,
    };
    validate(&request, limits)?;
    Ok(request)
}
pub(crate) use crate::wire::json::optional_text;
fn read_input(tokens: (&Document, json::Span), limits: &Limits) -> Result<Input, DecodeError> {
    let kind = match json::optional_at(tokens, json::field(tokens, b"type")?)? {
        Some(value) => json::text_ref(value)?,
        None => b"message",
    };
    match kind {
        b"message" => {
            let role = match json::text_ref(json::value_at(tokens, json::required(tokens, b"role")?)?)? {
                b"user" => Role::User,
                b"assistant" => Role::Assistant,
                _ => return Err(DecodeError::WrongType),
            };
            let values = json::value_at(tokens, json::required(tokens, b"content")?)?;
            let mut text = List::with_capacity(limits.request);
            let mut refusal = false;
            let mut content_kind: Option<bool> = None;
            for &offset in &json::array_limit(values, limits.history_items, crate::Cap::HistoryItems)? {
                let part = json::value_at(values, offset)?;
                let kind = json::text_ref(json::value_at(part, json::required(part, b"type")?)?)?;
                let key = match kind {
                    b"input_text" | b"output_text" => b"text".as_slice(),
                    b"refusal" => {
                        refusal = true;
                        b"refusal"
                    }
                    _ => return Err(DecodeError::WrongType),
                };
                let is_refusal = kind == b"refusal";
                if let Some(previous) = content_kind
                    && previous != is_refusal
                {
                    return Err(DecodeError::WrongType);
                }
                content_kind = Some(is_refusal);
                crate::openai::common::append(
                    &mut text,
                    json::text_ref(json::value_at(part, json::required(part, key)?)?)?,
                    crate::Cap::Request,
                )?;
            }
            Ok(Input::Message {
                role,
                text: text.into_boxed(),
                id: optional_text(tokens, b"id")?,
                phase: optional_text(tokens, b"phase")?,
                refusal,
            })
        }
        b"function_call" => Ok(Input::FunctionCall {
            call_id: json::text(json::value_at(tokens, json::required(tokens, b"call_id")?)?)?,
            item_id: optional_text(tokens, b"id")?,
            name: json::text(json::value_at(tokens, json::required(tokens, b"name")?)?)?,
            arguments: json::text(json::value_at(tokens, json::required(tokens, b"arguments")?)?)?,
        }),
        b"function_call_output" => Ok(Input::FunctionOutput {
            call_id: json::text(json::value_at(tokens, json::required(tokens, b"call_id")?)?)?,
            output: json::text(json::value_at(tokens, json::required(tokens, b"output")?)?)?,
        }),
        _ => Ok(Input::Opaque { value: Json::from_view(tokens, &limits.request_document())? }),
    }
}
