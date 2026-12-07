//! Calls and tool records derived from the table (tools contract, 6.2, 8.1).
use crate::jig::{
    argv::{self, Usage},
    call::{Call, Source, Value, Values},
    key::Name,
    table::{Argument, Bound, Keyed, Kind, Limits, Occurs, Place, Tool, bound},
};
use alloc::boxed::Box;
use jig_client::contract::QueryOrder;
use skein_json::{
    Document, Kind as JsonKind, tokenizer,
    writer::{self, Encoder},
};
use skein_lib::{List, Writer};
/// An encoded record exceeds its bound or contains non-UTF-8 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    Long,
    Text,
}
/// Decode and check one call; stdin may be used only once.
pub fn call(table: &[&Tool], bytes: &[u8], from: Source, limits: &Limits) -> Result<Call, Usage> {
    if skein_lib::len_u64(bytes.len()) > limits.ask_bytes {
        return Err(Usage::Json);
    }
    let doc = document(bytes)?;
    let fields = members(&doc, 0)?;
    let mut name = None;
    let mut arguments = None;
    for (key, at) in &fields {
        match text(&doc, *key)? {
            b"tool" => {
                require(&doc, *at, JsonKind::String)?;
                name = Some(text(&doc, *at)?);
            }
            b"arguments" => arguments = Some(*at),
            _ => return Err(Usage::Json),
        }
    }
    let name = name.ok_or(Usage::Json)?;
    for (index, row) in table.iter().enumerate() {
        if row.name == name && row.reach == super::table::Reach::Retired {
            return Err(Usage::Retired { tool: u8::try_from(index).or(Err(Usage::Tool))? });
        }
    }
    let arguments = members(&doc, arguments.ok_or(Usage::Json)?)?;
    let mut error = Usage::Tool;
    for (index, tool) in table.iter().enumerate() {
        if tool.name != name {
            continue;
        }
        let index = u8::try_from(index).or(Err(Usage::Tool))?;
        for (form, specs) in tool.forms.iter().enumerate() {
            let form = u8::try_from(form).or(Err(Usage::Tool))?;
            match decode(table, &doc, &arguments, specs, limits) {
                Ok(Decoded { values, key }) => {
                    let call = Call { tool: index, form, values, key };
                    match argv::check(table, &call, limits) {
                        Ok(()) => {
                            if from == Source::Stdin {
                                for slot in &call.values {
                                    if *slot == Some(Values::One(Value::Stdin)) {
                                        return Err(Usage::Stdin);
                                    }
                                }
                            }
                            return Ok(call);
                        }
                        Err(failed) => error = failed.at(index, form),
                    }
                }
                Err(failed) => error = failed.at(index, form),
            }
        }
    }
    Err(error)
}
/// The call object, its arguments object, and an argument's array.
pub const CALL_DEPTH: u32 = 3;

fn document(bytes: &[u8]) -> Result<Document, Usage> {
    document_depth(bytes, CALL_DEPTH)
}
pub fn document_depth(bytes: &[u8], depth: u32) -> Result<Document, Usage> {
    let length = u32::try_from(bytes.len()).or(Err(Usage::Json))?;
    if length == u32::MAX {
        return Err(Usage::Json);
    }
    let limits = tokenizer::Limits { depth, string: length, number: 20, chunk: length.max(1), length };
    skein_json::parse(bytes, &limits, &skein_json::document::Limits { tokens: length, text: length })
        .or(Err(Usage::Json))
}
fn require(doc: &Document, at: u32, kind: JsonKind) -> Result<(), Usage> {
    if doc.token(at).ok_or(Usage::Json)?.kind == kind { Ok(()) } else { Err(Usage::Json) }
}
fn text(doc: &Document, at: u32) -> Result<&[u8], Usage> {
    doc.text(doc.token(at).ok_or(Usage::Json)?).ok_or(Usage::Json)
}
/// Direct member positions; structural depth, never Compact's text end.
fn members(doc: &Document, start: u32) -> Result<List<(u32, u32)>, Usage> {
    require(doc, start, JsonKind::ObjectStart)?;
    let mut fields = List::with_capacity(doc.len());
    let mut depth = 0_u32;
    for at in start.checked_add(1).ok_or(Usage::Json)?..doc.len() {
        match doc.token(at).ok_or(Usage::Json)?.kind {
            JsonKind::Key if depth == 0 => {
                for (key, _) in &fields {
                    if text(doc, *key)? == text(doc, at)? {
                        return Err(Usage::Json);
                    }
                }
                fields.push((at, at.checked_add(1).ok_or(Usage::Json)?)).or(Err(Usage::Json))?;
            }
            JsonKind::ObjectStart | JsonKind::ArrayStart => depth = depth.checked_add(1).ok_or(Usage::Json)?,
            JsonKind::ObjectEnd | JsonKind::ArrayEnd => {
                if depth == 0 {
                    return Ok(fields);
                }
                depth = depth.checked_sub(1).ok_or(Usage::Json)?;
            }
            JsonKind::Key
            | JsonKind::String
            | JsonKind::Number
            | JsonKind::True
            | JsonKind::False
            | JsonKind::Null
            | JsonKind::Long => {}
        }
    }
    Err(Usage::Json)
}
struct Decoded {
    values: Box<[Option<Values>]>,
    key: Option<Name>,
}
fn decode(
    table: &[&Tool],
    doc: &Document,
    fields: &List<(u32, u32)>,
    specs: &[Argument],
    limits: &Limits,
) -> Result<Decoded, Usage> {
    let mut values = List::with_capacity(u32::try_from(specs.len()).or(Err(Usage::Json))?);
    let mut key = None;
    for (name, at) in fields {
        let name = text(doc, *name)?;
        let mut known = name == b"key";
        if name == b"key" {
            require(doc, *at, JsonKind::String)?;
            key = Some(Name::new(text(doc, *at)?).ok_or(Usage::KeyName { tool: 0 })?);
        }
        for spec in specs {
            known |= argument_name(spec.name).as_ref() == name;
        }
        if !known {
            return Err(Usage::Json);
        }
    }
    for (argument, spec) in specs.iter().enumerate() {
        let argument = u8::try_from(argument).or(Err(Usage::Tool))?;
        let mut found = None;
        for (key, at) in fields {
            if text(doc, *key)? == argument_name(spec.name).as_ref() {
                found = Some(*at);
            }
        }
        let value = match found {
            Some(at) => Some(match decode_values(table, doc, at, spec, argument, limits) {
                Ok(value) => value,
                Err(Usage::Json) => return Err(Usage::Kind { tool: 0, form: 0, argument }),
                Err(why) => return Err(why),
            }),
            None if spec.kind == Kind::Order => Some(Values::One(Value::Order(QueryOrder::Number))),
            None => None,
        };
        values.push(value).or(Err(Usage::Json))?;
    }
    let mut values = values.into_boxed();
    argv::defaults(specs, &mut values, limits);
    Ok(Decoded { values, key })
}
fn decode_values(
    table: &[&Tool],
    doc: &Document,
    at: u32,
    spec: &Argument,
    argument: u8,
    limits: &Limits,
) -> Result<Values, Usage> {
    let Occurs::Repeated { most } = spec.occurs else {
        return Ok(Values::One(decode_value(table, doc, at, spec, limits)?));
    };
    require(doc, at, JsonKind::ArrayStart)?;
    let mut values = List::with_capacity(most);
    for index in at.checked_add(1).ok_or(Usage::Json)?..doc.len() {
        if doc.token(index).ok_or(Usage::Json)?.kind == JsonKind::ArrayEnd {
            return Ok(Values::Many(values.into_boxed()));
        }
        let value = decode_value(table, doc, index, spec, limits)?;
        values.push(value).or(Err(Usage::Many { tool: 0, form: 0, argument }))?;
    }
    Err(Usage::Json)
}
fn decode_value(table: &[&Tool], doc: &Document, at: u32, spec: &Argument, limits: &Limits) -> Result<Value, Usage> {
    if spec.place == Place::Switch {
        require(doc, at, JsonKind::True)?;
        return Ok(Value::Switch);
    }
    let kind = doc.token(at).ok_or(Usage::Json)?.kind;
    match spec.kind {
        Kind::Amount | Kind::Number | Kind::NumberRange { .. } | Kind::Count | Kind::Places | Kind::Duration => {
            require(doc, at, JsonKind::Number)?;
        }
        Kind::Project { .. } | Kind::NameOrNumber { .. } if kind == JsonKind::Number => {}
        Kind::Word { .. }
        | Kind::Text
        | Kind::NameOrNumber { .. }
        | Kind::NamedNumber { .. }
        | Kind::Literal
        | Kind::File
        | Kind::Path
        | Kind::Content { .. }
        | Kind::Proposal
        | Kind::Finding
        | Kind::Digest
        | Kind::Sha256
        | Kind::Worker
        | Kind::Condition
        | Kind::Project { .. }
        | Kind::Turn
        | Kind::Process
        | Kind::Cursor
        | Kind::Group
        | Kind::Order
        | Kind::Tool => require(doc, at, JsonKind::String)?,
    }
    let bytes = text(doc, at)?;
    if spec.kind.is_content() {
        return Ok(Value::Text(Box::from(bytes)));
    }
    // JSON durations are integer seconds, never argv's suffixed words.
    if spec.kind == Kind::Duration || kind == JsonKind::Number {
        for byte in bytes {
            if !byte.is_ascii_digit() {
                return Err(Usage::Json);
            }
        }
    }
    if spec.kind == Kind::Amount {
        return argv::value::decode(table, Kind::Number, Bound::None, bytes).ok_or(Usage::Json);
    }
    argv::value::decode(table, spec.kind, bound(spec, limits), bytes).ok_or(Usage::Json)
}
/// Measure then encode a checked call, with its row and form unchanged.
pub fn write_call(table: &[&Tool], call: &Call) -> Result<Box<[u8]>, Refusal> {
    let key = if let Some(key) = &call.key { Some(key.bytes()) } else { None };
    write(table, call, key)
}
/// Write a displayed call with a new, unfilled request key instead of any input key.
pub fn write_call_with_key(table: &[&Tool], call: &Call, key: &[u8]) -> Result<Box<[u8]>, Refusal> {
    write(table, call, Some(key))
}
fn write(table: &[&Tool], call: &Call, key: Option<&[u8]>) -> Result<Box<[u8]>, Refusal> {
    let limits = writer::Limits { depth: 3, length: u32::MAX };
    let mut measured = Encoder::measure(&limits);
    encode_call(table, call, key, &mut measured)?;
    let length = measured_length(measured)?;
    let mut output = Encoder::write(length, &limits);
    encode_call(table, call, key, &mut output)?;
    Ok(output.finish())
}
pub fn measured_length(encoder: Encoder) -> Result<u32, Refusal> {
    match encoder.measured() {
        Ok(length) => Ok(length),
        Err(writer::Refusal::TooLong | writer::Refusal::TooDeep) => Err(Refusal::Long),
        Err(writer::Refusal::Text | writer::Refusal::Number) => Err(Refusal::Text),
    }
}
fn encode_call(table: &[&Tool], call: &Call, key: Option<&[u8]>, out: &mut Encoder) -> Result<(), Refusal> {
    let row = table.get(usize::from(call.tool)).ok_or(Refusal::Text)?;
    let specs = row.forms.get(usize::from(call.form)).ok_or(Refusal::Text)?;
    out.object_start();
    out.key(b"tool");
    out.string(row.name);
    out.key(b"arguments");
    out.object_start();
    for (spec, values) in specs.iter().zip(&call.values) {
        match values {
            Some(Values::One(Value::Order(QueryOrder::Number))) | None => {}
            Some(Values::One(value)) => {
                out.key(&argument_name(spec.name));
                encode_value(table, spec, value, out)?;
            }
            Some(Values::Many(values)) => {
                out.key(&argument_name(spec.name));
                out.array_start();
                for value in values {
                    encode_value(table, spec, value, out)?;
                }
                out.array_end();
            }
        }
    }
    if let Some(key) = key {
        out.key(b"key");
        out.string(key);
    }
    out.object_end();
    out.object_end();
    Ok(())
}
fn encode_value(table: &[&Tool], spec: &Argument, value: &Value, out: &mut Encoder) -> Result<(), Refusal> {
    match value {
        Value::Placeholder(word) if spec.kind.is_content() && *word == spec.shown => out.string(b"CONTENTS"),
        Value::Placeholder(word) => out.string(word),
        Value::Switch => out.boolean(true),
        Value::Number(n) => out.unsigned(*n),
        Value::Project(crate::jig::call::Project::Number(n)) => out.unsigned(u64::from(*n)),
        Value::Duration(d) => out.unsigned(d.as_nanos().checked_div(1_000_000_000).ok_or(Refusal::Text)?),
        Value::SettingsFile(_)
        | Value::Word(_)
        | Value::Text(_)
        | Value::Stdin
        | Value::File(_)
        | Value::Proposal(_)
        | Value::Digest(_)
        | Value::Sha256(_)
        | Value::Condition(_)
        | Value::Project(_)
        | Value::Turn(_)
        | Value::Cursor(_)
        | Value::Group(_)
        | Value::Order(_)
        | Value::Tool(_) => {
            let bytes = argv::value::encode(table, spec.kind, value).or(Err(Refusal::Text))?;
            out.string(&bytes);
        }
    }
    Ok(())
}
/// All table fields, including every form, for help TOOL --json.
pub fn write_tool(tool: &Tool, limits: &Limits) -> Result<Box<[u8]>, Refusal> {
    let encoding = writer::Limits { depth: 5, length: u32::MAX };
    let mut measured = Encoder::measure(&encoding);
    encode_tool(tool, limits, &mut measured);
    let length = measured_length(measured)?;
    let mut output = Encoder::write(length, &encoding);
    encode_tool(tool, limits, &mut output);
    Ok(output.finish())
}
pub fn encode_tool(tool: &Tool, limits: &Limits, out: &mut Encoder) {
    out.object_start();
    for (key, text) in [
        (b"name".as_slice(), tool.name),
        (b"line", tool.line),
        (b"prints", tool.prints),
        (b"notes", tool.notes),
        (b"result", tool.result),
    ] {
        out.key(key);
        out.string(text);
    }
    out.key(b"area");
    out.unsigned(u64::from(tool.area));
    out.key(b"keyed");
    out.string(match tool.keyed {
        Keyed::Never => b"never",
        Keyed::Optional => b"optional",
        Keyed::Required => b"required",
    });
    out.key(b"forms");
    out.array_start();
    for form in tool.forms {
        out.array_start();
        for spec in *form {
            encode_argument(spec, limits, out);
        }
        out.array_end();
    }
    out.array_end();
    out.object_end();
}
fn kind_word(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Number | Kind::NumberRange { .. } => b"number",
        Kind::NameOrNumber { .. } => b"name_or_number",
        Kind::Amount => b"amount",
        Kind::Count | Kind::Places => b"count",
        Kind::Word { .. } => b"word",
        Kind::Text => b"text",
        Kind::Literal => b"literal",
        Kind::File => b"file",
        Kind::Path => b"path",
        Kind::Content { .. } => b"content",
        Kind::Duration => b"duration",
        Kind::Proposal => b"proposal",
        Kind::Finding => b"finding",
        Kind::Digest => b"digest",
        Kind::Sha256 => b"sha256",
        Kind::Worker => b"worker",
        Kind::NamedNumber { .. } => b"string",
        Kind::Condition => b"condition",
        Kind::Project { .. } => b"project",
        Kind::Turn => b"turn",
        Kind::Process => b"process",
        Kind::Cursor => b"cursor",
        Kind::Group => b"group",
        Kind::Order => b"order",
        Kind::Tool => b"tool",
    }
}

/// JSON member names use snake case; argv keeps its flag spelling.
#[must_use]
pub fn argument_name(name: &[u8]) -> Box<[u8]> {
    let mut out = Writer::new(name.len());
    for byte in name {
        out.put(&[if *byte == b'-' { b'_' } else { *byte }]).expect("one byte per name byte");
    }
    out.finish()
}

fn prefixes_json(prefixes: &[&[u8]], out: &mut Encoder) {
    out.key(b"prefixes");
    out.array_start();
    for prefix in prefixes {
        out.string(prefix);
    }
    out.array_end();
}

fn encode_bound(bound: Bound, out: &mut Encoder) {
    match bound {
        Bound::None => out.null(),
        Bound::Numbers { least, most } => {
            out.object_start();
            out.key(b"least");
            out.unsigned(least);
            out.key(b"most");
            out.unsigned(most);
            out.object_end();
        }
        Bound::Bytes { most } => {
            out.object_start();
            out.key(b"bytes");
            out.unsigned(most);
            out.object_end();
        }
        Bound::Seconds { least, most } => {
            out.object_start();
            if least != 0 {
                out.key(b"least");
                out.unsigned(least);
            }
            out.key(b"seconds");
            out.unsigned(most);
            out.object_end();
        }
    }
}

fn encode_argument(spec: &Argument, limits: &Limits, out: &mut Encoder) {
    out.object_start();
    let name = argument_name(spec.name);
    for (key, text) in [(b"name".as_slice(), name.as_ref()), (b"shown", spec.shown), (b"line", spec.line)] {
        out.key(key);
        out.string(text);
    }
    out.key(b"place");
    out.string(match spec.place {
        Place::Positional => b"positional",
        Place::Flag => b"flag",
        Place::Switch => b"switch",
    });
    out.key(b"kind");
    out.string(kind_word(spec.kind));
    out.key(b"bound");
    encode_bound(bound(spec, limits), out);
    match spec.kind {
        Kind::Word { set } => {
            out.key(b"set");
            out.array_start();
            for word in set {
                out.string(word);
            }
            out.array_end();
        }
        Kind::NumberRange { min, max } | Kind::NameOrNumber { min, max } => {
            out.key(b"min");
            out.unsigned(min);
            out.key(b"max");
            out.unsigned(max);
        }
        Kind::NamedNumber { words, prefixes, min, max } => {
            out.key(b"set");
            out.array_start();
            for word in words {
                out.string(word);
            }
            out.array_end();
            prefixes_json(prefixes, out);
            out.key(b"min");
            out.unsigned(min);
            out.key(b"max");
            out.unsigned(max);
        }
        Kind::Number
        | Kind::Amount
        | Kind::Count
        | Kind::Places
        | Kind::Text
        | Kind::Literal
        | Kind::File
        | Kind::Path
        | Kind::Content { .. }
        | Kind::Duration
        | Kind::Proposal
        | Kind::Finding
        | Kind::Digest
        | Kind::Sha256
        | Kind::Worker
        | Kind::Condition
        | Kind::Project { .. }
        | Kind::Turn
        | Kind::Process
        | Kind::Cursor
        | Kind::Group
        | Kind::Order
        | Kind::Tool => {}
    }
    out.key(b"occurs");
    out.string(match spec.occurs {
        Occurs::Required => b"required",
        Occurs::Optional => b"optional",
        Occurs::Repeated { .. } => b"repeated",
    });
    match spec.occurs {
        Occurs::Repeated { most } => {
            out.key(b"most");
            out.unsigned(u64::from(most));
        }
        Occurs::Required | Occurs::Optional => {}
    }
    out.object_end();
}
