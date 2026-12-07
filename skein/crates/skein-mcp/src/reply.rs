//! Compact replies and the proof at startup (skein/docs/design/net/mcp.md, 5, 6, 8 and 10).

use alloc::boxed::Box;

use skein_json::{
    Document,
    writer::{Encoder, Limits, Refusal},
};
use skein_lib::{bytes, len_u64};

use crate::{About, Answer, Bounds, Refused, Revision, Tool};

const HEAD: &[u8] = b"{\"jsonrpc\":\"2.0\"";
const ID: &[u8] = b",\"id\":";
const RESULT: &[u8] = b",\"result\":";
const ERROR: &[u8] = b",\"error\":";
const END: &[u8] = b"}\n";
const BUSY: &[u8] = b": calls in flight are at their bound; call again once one is answered";
const TOO_LARGE: &[u8] = b": the answer passed its bound";

fn envelope_len(id_len: Option<u32>, branch: &[u8]) -> u64 {
    let ids = match id_len {
        Some(len) => len_u64(ID.len()).saturating_add(u64::from(len)),
        None => 0,
    };
    len_u64(HEAD.len()).saturating_add(ids).saturating_add(len_u64(branch.len())).saturating_add(len_u64(END.len()))
}

fn envelope(id: Option<&[u8]>, branch: &[u8], body: &[u8]) -> Box<[u8]> {
    match id {
        Some(id) => bytes::concat(&[HEAD, ID, id, branch, body, END]),
        None => bytes::concat(&[HEAD, branch, body, END]),
    }
}

fn result(id: &[u8], body: &[u8]) -> Box<[u8]> {
    envelope(Some(id), RESULT, body)
}

fn result_len(id_len: u32, body_len: u32) -> u64 {
    envelope_len(Some(id_len), RESULT).saturating_add(u64::from(body_len))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Fault {
    code: i64,
    message: &'static [u8],
}

impl Fault {
    pub(super) const LINE: Self = Self::new(-32600, b"Invalid Request: the line passed its bound");
    pub(super) const PARSE: Self = Self::new(-32700, b"Parse error");
    pub(super) const DEPTH: Self = Self::new(-32600, b"Invalid Request: nested past its bound");
    pub(super) const ARRAY: Self =
        Self::new(-32600, b"Invalid Request: a batch, which only 2025-03-26 takes, after initialize");
    pub(super) const EMPTY_BATCH: Self = Self::new(-32600, b"Invalid Request: an empty batch");
    pub(super) const BATCH_BOUND: Self = Self::new(-32600, b"Invalid Request: the batch passed its bound");
    pub(super) const OBJECT: Self = Self::new(-32600, b"Invalid Request");
    pub(super) const ID: Self =
        Self::new(-32600, b"Invalid Request: an id is a string or an integer, within its bound");
    pub(super) const JSONRPC: Self = Self::new(-32600, b"Invalid Request: no jsonrpc \"2.0\"");
    pub(super) const METHOD_TYPE: Self = Self::new(-32600, b"Invalid Request: no method");
    pub(super) const IN_FLIGHT: Self = Self::new(-32600, b"Invalid Request: a request with this id is in flight");
    pub(super) const PARAMS: Self = Self::new(-32602, b"Invalid params: params is not an object");
    pub(super) const PROTOCOL_VERSION: Self =
        Self::new(-32602, b"Invalid params: io.modelcontextprotocol/protocolVersion is not a version");
    pub(super) const CAPABILITIES: Self =
        Self::new(-32602, b"Invalid params: no io.modelcontextprotocol/clientCapabilities object");
    const UNSUPPORTED: Self = Self::new(-32022, b"Unsupported protocol version");
    pub(super) const INITIALIZED: Self = Self::new(-32600, b"Invalid Request: initialize was answered already");
    pub(super) const LEGACY_VERSION: Self = Self::new(-32602, b"Invalid params: initialize names no protocolVersion");
    pub(super) const NO_PROTOCOL: Self = Self::new(-32602, b"Invalid params: no params._meta[\"io.modelcontextprotocol/protocolVersion\"]; this server serves 2026-07-28 with it, and 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 after initialize");
    pub(super) const METHOD: Self = Self::new(-32601, b"Method not found");
    pub(super) const CURSOR: Self = Self::new(-32602, b"Invalid params: this server issues no cursor");
    pub(super) const TOOL: Self = Self::new(-32602, b"Invalid params: no tool of that name");
    pub(super) const ARGUMENTS: Self = Self::new(-32602, b"Invalid params: arguments is not an object");

    const WITHOUT_ID: [Self; 8] = [
        Self::LINE,
        Self::PARSE,
        Self::DEPTH,
        Self::ARRAY,
        Self::EMPTY_BATCH,
        Self::BATCH_BOUND,
        Self::OBJECT,
        Self::ID,
    ];
    const WITH_ID: [Self; 13] = [
        Self::JSONRPC,
        Self::METHOD_TYPE,
        Self::IN_FLIGHT,
        Self::PARAMS,
        Self::PROTOCOL_VERSION,
        Self::CAPABILITIES,
        Self::INITIALIZED,
        Self::LEGACY_VERSION,
        Self::NO_PROTOCOL,
        Self::METHOD,
        Self::CURSOR,
        Self::TOOL,
        Self::ARGUMENTS,
    ];
    const LIMITS: Limits = Limits { depth: 3, length: u32::MAX };

    const fn new(code: i64, message: &'static [u8]) -> Self {
        Self { code, message }
    }

    fn spell(self, json: &mut Encoder, requested: Option<&[u8]>) {
        json.object_start();
        json.key(b"code");
        json.signed(self.code);
        json.key(b"message");
        json.string(self.message);
        if let Some(version) = requested {
            json.key(b"data");
            json.object_start();
            supported_versions(json, b"supported");
            json.key(b"requested");
            json.string(version);
            json.object_end();
        }
        json.object_end();
    }

    fn measured(self, requested: Option<&[u8]>) -> u32 {
        let mut measure = Encoder::measure(&Self::LIMITS);
        self.spell(&mut measure, requested);
        measure.measured().expect("startup proved every refusal fits")
    }

    fn write(self, id: Option<&[u8]>, requested: Option<&[u8]>) -> Box<[u8]> {
        let len = self.measured(requested);
        let mut write = Encoder::write(len, &Self::LIMITS);
        self.spell(&mut write, requested);
        envelope(id, ERROR, &write.finish())
    }

    pub(super) fn line(self, id: Option<&[u8]>) -> Box<[u8]> {
        self.write(id, None)
    }

    pub(super) fn unsupported(id: &[u8], version: &[u8]) -> Box<[u8]> {
        Self::UNSUPPORTED.write(Some(id), Some(version))
    }

    fn prove(bounds: Bounds) -> Result<(), Refused> {
        let bound = u64::from(bounds.answer_bytes);
        let without_id = envelope_len(None, ERROR);
        for fault in Self::WITHOUT_ID {
            if without_id.saturating_add(u64::from(fault.measured(None))) > bound {
                return Err(Refused::TooLarge);
            }
        }
        let with_id = envelope_len(Some(bounds.id_bytes), ERROR);
        for fault in Self::WITH_ID {
            if with_id.saturating_add(u64::from(fault.measured(None))) > bound {
                return Err(Refused::TooLarge);
            }
        }
        let unsupported = with_id.saturating_add(u64::from(Self::UNSUPPORTED.measured(Some(b""))));
        // A decoded version byte can take six bytes in the error. The empty string has the quotes already.
        if unsupported.saturating_add(u64::from(bounds.name_bytes).saturating_mul(6)) > bound {
            return Err(Refused::TooLarge);
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct ListedTool {
    pub tool: Tool,
    pub schema: Document,
}

#[derive(Debug)]
pub(super) struct Builtins {
    ping: Box<[u8]>,
    discover: Box<[u8]>,
    initialized: [Box<[u8]>; 4],
    lists: [Box<[u8]>; 3],
    busy: [Box<[u8]>; 2],
    too_large: [Box<[u8]>; 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Fixed {
    Ping,
    Discover,
    Initialize(Revision),
    List(Revision),
    Busy(Revision),
    TooLarge(Revision),
}

impl Builtins {
    pub(super) fn new(about: &About, tools: &[ListedTool], bounds: Bounds) -> Result<Self, Refused> {
        Fault::prove(bounds)?;
        let max_envelope = u32::try_from(envelope_len(Some(bounds.id_bytes), RESULT)).ok().ok_or(Refused::TooLarge)?;
        let length = bounds.answer_bytes.checked_sub(max_envelope).ok_or(Refused::TooLarge)?;
        let limits = Limits { depth: length, length };
        let ping = build(Fixed::Ping, about, tools, limits)?;
        let discover = build(Fixed::Discover, about, tools, limits)?;
        let initialized = [
            build(Fixed::Initialize(Revision::Nov2024), about, tools, limits)?,
            build(Fixed::Initialize(Revision::Mar2025), about, tools, limits)?,
            build(Fixed::Initialize(Revision::Jun2025), about, tools, limits)?,
            build(Fixed::Initialize(Revision::Nov2025), about, tools, limits)?,
        ];
        let lists = [
            build(Fixed::List(Revision::Nov2024), about, tools, limits)?,
            build(Fixed::List(Revision::Mar2025), about, tools, limits)?,
            build(Fixed::List(Revision::Modern), about, tools, limits)?,
        ];
        let busy = [
            build(Fixed::Busy(Revision::Nov2024), about, tools, limits)?,
            build(Fixed::Busy(Revision::Modern), about, tools, limits)?,
        ];
        let too_large = [
            build(Fixed::TooLarge(Revision::Nov2024), about, tools, limits)?,
            build(Fixed::TooLarge(Revision::Modern), about, tools, limits)?,
        ];
        Ok(Self { ping, discover, initialized, lists, busy, too_large })
    }

    pub(super) fn line(&self, id: &[u8], fixed: Fixed) -> Box<[u8]> {
        let body = match fixed {
            Fixed::Ping => &self.ping,
            Fixed::Discover => &self.discover,
            Fixed::Initialize(revision) => {
                let [old, march, june, newest] = &self.initialized;
                match revision {
                    Revision::Nov2024 => old,
                    Revision::Mar2025 => march,
                    Revision::Jun2025 => june,
                    Revision::Nov2025 => newest,
                    Revision::Modern => unreachable!("modern requests have no initialize"),
                }
            }
            Fixed::List(revision) => {
                let [old, annotated, modern] = &self.lists;
                match revision {
                    Revision::Nov2024 => old,
                    Revision::Mar2025 | Revision::Jun2025 | Revision::Nov2025 => annotated,
                    Revision::Modern => modern,
                }
            }
            Fixed::Busy(revision) => era(&self.busy, revision),
            Fixed::TooLarge(revision) => era(&self.too_large, revision),
        };
        result(id, body)
    }
}

fn era(values: &[Box<[u8]>; 2], revision: Revision) -> &[u8] {
    let [legacy, modern] = values;
    if revision == Revision::Modern { modern } else { legacy }
}

fn build(fixed: Fixed, about: &About, tools: &[ListedTool], limits: Limits) -> Result<Box<[u8]>, Refused> {
    let mut measure = Encoder::measure(&limits);
    fixed_body(&mut measure, fixed, about, tools);
    let len = measure.measured().ok().ok_or(Refused::TooLarge)?;
    let mut write = Encoder::write(len, &limits);
    fixed_body(&mut write, fixed, about, tools);
    Ok(write.finish())
}

fn fixed_body(json: &mut Encoder, fixed: Fixed, about: &About, tools: &[ListedTool]) {
    json.object_start();
    match fixed {
        Fixed::Ping => {}
        Fixed::Discover => {
            complete(json);
            supported_versions(json, b"supportedVersions");
            capabilities(json, true);
            instructions(json, about);
            cache(json, about);
            server_meta(json, about);
        }
        Fixed::Initialize(revision) => {
            json.key(b"protocolVersion");
            json.string(revision.version());
            capabilities(json, false);
            json.key(b"serverInfo");
            server_info(json, about);
            instructions(json, about);
        }
        Fixed::List(revision) => {
            let modern = revision == Revision::Modern;
            if modern {
                complete(json);
            }
            tool_list(json, tools, revision);
            if modern {
                cache(json, about);
                server_meta(json, about);
            }
        }
        Fixed::Busy(revision) => tool_members(json, about, revision, &[&about.name, BUSY], true, None),
        Fixed::TooLarge(revision) => tool_members(json, about, revision, &[&about.name, TOO_LARGE], true, None),
    }
    json.object_end();
}

fn supported_versions(json: &mut Encoder, key: &[u8]) {
    json.key(key);
    json.array_start();
    json.string(Revision::Modern.version());
    json.array_end();
}

fn complete(json: &mut Encoder) {
    json.key(b"resultType");
    json.string(b"complete");
}

fn capabilities(json: &mut Encoder, modern: bool) {
    json.key(b"capabilities");
    json.object_start();
    json.key(b"tools");
    json.object_start();
    if !modern {
        json.key(b"listChanged");
        json.boolean(false);
    }
    json.object_end();
    json.object_end();
}

fn instructions(json: &mut Encoder, about: &About) {
    if let Some(instructions) = &about.instructions {
        json.key(b"instructions");
        json.string(instructions);
    }
}

fn cache(json: &mut Encoder, about: &About) {
    json.key(b"ttlMs");
    json.unsigned(u64::from(about.ttl_ms));
    json.key(b"cacheScope");
    json.string(b"private");
}

fn server_info(json: &mut Encoder, about: &About) {
    json.object_start();
    json.key(b"name");
    json.string(&about.name);
    json.key(b"version");
    json.string(&about.version);
    json.object_end();
}

fn server_meta(json: &mut Encoder, about: &About) {
    json.key(b"_meta");
    json.object_start();
    json.key(b"io.modelcontextprotocol/serverInfo");
    server_info(json, about);
    json.object_end();
}

fn tool_list(json: &mut Encoder, tools: &[ListedTool], revision: Revision) {
    json.key(b"tools");
    json.array_start();
    for listed in tools {
        let tool = &listed.tool;
        json.object_start();
        json.key(b"name");
        json.string(&tool.name);
        json.key(b"description");
        json.string(&tool.description);
        json.key(b"inputSchema");
        json.document(&listed.schema);
        if revision != Revision::Nov2024 {
            annotations(json, tool);
        }
        json.object_end();
    }
    json.array_end();
}

fn annotations(json: &mut Encoder, tool: &Tool) {
    if tool.read_only.is_none() && tool.destructive.is_none() && tool.idempotent.is_none() && tool.open_world.is_none()
    {
        return;
    }
    json.key(b"annotations");
    json.object_start();
    for hint in [
        (b"readOnlyHint".as_slice(), tool.read_only),
        (b"destructiveHint".as_slice(), tool.destructive),
        (b"idempotentHint".as_slice(), tool.idempotent),
        (b"openWorldHint".as_slice(), tool.open_world),
    ] {
        let (key, value) = hint;
        if let Some(value) = value {
            json.key(key);
            json.boolean(value);
        }
    }
    json.object_end();
}

fn tool_members(
    json: &mut Encoder,
    about: &About,
    revision: Revision,
    text: &[&[u8]],
    error: bool,
    structured: Option<&Document>,
) {
    let modern = revision == Revision::Modern;
    if modern {
        complete(json);
    }
    json.key(b"content");
    json.array_start();
    json.object_start();
    json.key(b"type");
    json.string(b"text");
    json.key(b"text");
    json.string_parts(text);
    json.object_end();
    json.array_end();
    json.key(b"isError");
    json.boolean(error);
    if let Some(structured) = structured {
        json.key(b"structuredContent");
        json.document(structured);
    }
    if modern {
        server_meta(json, about);
    }
}

/// The same result spelling for measurement and writing, including where the structured value is absent.
fn tool_body(json: &mut Encoder, about: &About, revision: Revision, answer: &Answer, structured: Option<&Document>) {
    json.object_start();
    tool_members(json, about, revision, &[&answer.text], answer.error, structured);
    json.object_end();
}

pub(super) fn tool_measured(
    about: &About,
    revision: Revision,
    answer: &Answer,
    structured: Option<&Document>,
    id: &[u8],
) -> u64 {
    let limits = tool_limits(structured);
    let mut measure = Encoder::measure(&limits);
    tool_body(&mut measure, about, revision, answer, structured);
    let body = match measure.measured() {
        Ok(body) => body,
        Err(Refusal::TooLong) => return u64::MAX,
        Err(Refusal::Text | Refusal::Number | Refusal::TooDeep) => {
            unreachable!("validated tool answer fits the measuring encoder's text and depth")
        }
    };
    let id_len = u32::try_from(id.len()).expect("the request id passed its bound");
    result_len(id_len, body)
}

fn tool_limits(structured: Option<&Document>) -> Limits {
    let depth = match structured {
        Some(value) => value.len().saturating_add(1).max(3),
        None => 3,
    };
    Limits { depth, length: u32::MAX }
}

fn body_length(id: &[u8], whole: u64) -> u32 {
    let id_len = u32::try_from(id.len()).expect("the request id passed its bound");
    let body = whole.checked_sub(envelope_len(Some(id_len), RESULT)).expect("the measured line includes its envelope");
    u32::try_from(body).expect("only a line within the bound is written")
}

pub(super) fn tool_line(
    about: &About,
    revision: Revision,
    answer: &Answer,
    structured: Option<&Document>,
    id: &[u8],
    whole: u64,
) -> Box<[u8]> {
    let limits = tool_limits(structured);
    let len = body_length(id, whole);
    let mut write = Encoder::write(len, &limits);
    tool_body(&mut write, about, revision, answer, structured);
    result(id, &write.finish())
}
