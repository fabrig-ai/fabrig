//! Contract-derived finish and delivery schemas and typed result decoding.
//! The service supplies the charter's admitted rules; this module keeps no
//! result policy or host state. The run judges every decoded value itself.
//! Contract: protocol/llm.md, sections 3 and 4; protocol/charter.md, section 2.1;
//! domain/run.md, section 7.

use alloc::boxed::Box;

use skein_json::writer::{self, Encoder};
use skein_json::{Document, Kind as JsonKind};
use skein_lib::List;
use smith_domain::{llm, run};

use crate::{Cause, Error, Limits};

/// A JSON Schema for each final form the admitted charter allows.
/// Host labels, item kinds and required fields are byte-exact.
pub fn finish_schema(contract: &run::outcome::OutcomeSpec, maximum: u32) -> Result<Box<[u8]>, Error> {
    let limits = schema_limits(16, maximum);
    let mut measure = Encoder::measure(&limits);
    encode_finish(&mut measure, contract);
    let length = match measure.measured() {
        Ok(length) => length,
        Err(refusal) => return Err(schema_error(refusal)),
    };
    let mut write = Encoder::write(length, &limits);
    encode_finish(&mut write, contract);
    Ok(write.finish())
}

/// Wrap finish alternatives in the object input schema served by both backends.
pub fn outcome_schema(alternatives: &[u8], maximum: u32) -> Result<Box<[u8]>, Error> {
    let prefix = br#"{"type":"object","properties":{"outcome":"#;
    let suffix = br#"},"required":["outcome"],"additionalProperties":false}"#;
    let length = prefix.len().checked_add(alternatives.len()).ok_or(Error::Limit)?;
    let length = length.checked_add(suffix.len()).ok_or(Error::Limit)?;
    if length > usize::try_from(maximum).or(Err(Error::Limit))? {
        return Err(Error::Limit);
    }
    Ok(skein_lib::bytes::concat(&[prefix, alternatives, suffix]))
}

/// The mid-run deliver tool's schema, from its separate Change grant.
pub fn deliver_schema(change: &run::outcome::ChangeSpec, maximum: u32) -> Result<Box<[u8]>, Error> {
    let limits = schema_limits(16, maximum);
    let mut measure = Encoder::measure(&limits);
    encode_deliver(&mut measure, change);
    let length = match measure.measured() {
        Ok(length) => length,
        Err(refusal) => return Err(schema_error(refusal)),
    };
    let mut write = Encoder::write(length, &limits);
    encode_deliver(&mut write, change);
    Ok(write.finish())
}

pub(crate) const fn schema_limits(depth: u32, length: u32) -> writer::Limits {
    writer::Limits { depth, length }
}

fn schema_error(refusal: writer::Refusal) -> Error {
    match refusal {
        writer::Refusal::Text | writer::Refusal::Number => {
            Error::Invalid { cause: Cause::Invalid(skein_llm::Invalid::Text) }
        }
        writer::Refusal::TooLong | writer::Refusal::TooDeep => Error::Limit,
    }
}

fn encode_finish(json: &mut Encoder, contract: &run::outcome::OutcomeSpec) {
    json.object_start();
    json.key(b"oneOf");
    json.array_start();
    if let Some(change) = &contract.change {
        change_branch(json, b"change", change);
    }
    if !contract.verdicts.is_empty() {
        json.object_start();
        json.key(b"oneOf");
        json.array_start();
        for rule in &contract.verdicts {
            verdict_branch(json, rule);
        }
        json.array_end();
        json.object_end();
    }
    if let Some(report) = &contract.report {
        text_branch(json, b"report", b"text", report);
    }
    if let Some(failure) = &contract.failure {
        text_branch(json, b"failure", b"reason", failure);
    }
    json.array_end();
    json.object_end();
}

fn encode_deliver(json: &mut Encoder, change: &run::outcome::ChangeSpec) {
    object_type(json);
    json.key(b"properties");
    json.object_start();
    json.key(b"fields");
    fields_schema(json, &change.fields);
    json.object_end();
    required(json, &[b"fields"]);
    json.object_end();
}

fn change_branch(json: &mut Encoder, form: &[u8], change: &run::outcome::ChangeSpec) {
    object_type(json);
    json.key(b"properties");
    json.object_start();
    const_string(json, b"form", form);
    json.key(b"fields");
    fields_schema(json, &change.fields);
    json.object_end();
    required(json, &[b"form", b"fields"]);
    json.object_end();
}

fn text_branch(json: &mut Encoder, form: &[u8], text_name: &[u8], text: &run::outcome::TextSpec) {
    object_type(json);
    json.key(b"properties");
    json.object_start();
    const_string(json, b"form", form);
    string_bounds(json, text_name, text.max, false);
    json.object_end();
    if !text.fields.is_empty() {
        json.key(b"fields");
        fields_schema(json, &text.fields);
    }
    json.object_end();
    if text.fields.is_empty() {
        required(json, &[b"form", text_name]);
    } else {
        required(json, &[b"form", text_name, b"fields"]);
    }
    json.object_end();
}

fn verdict_branch(json: &mut Encoder, verdict: &run::outcome::VerdictRule) {
    object_type(json);
    json.key(b"properties");
    json.object_start();
    const_string(json, b"form", b"verdict");
    const_string(json, b"label", &verdict.name);
    string_bounds(json, b"text", verdict.text_max, false);
    json.object_end();
    json.key(b"fields");
    fields_schema(json, &verdict.fields);
    json.key(b"items");
    json.object_start();
    json.key(b"type");
    json.string(b"array");
    json.key(b"minItems");
    json.unsigned(u64::from(verdict.items.min));
    json.key(b"maxItems");
    json.unsigned(u64::from(verdict.items.max));
    if !verdict.items.kinds.is_empty() {
        json.key(b"items");
        json.object_start();
        json.key(b"oneOf");
        json.array_start();
        for item in &verdict.items.kinds {
            item_branch(json, item);
        }
        json.array_end();
        json.object_end();
    }
    json.object_end();
    json.object_end();
    required(json, &[b"form", b"label", b"text", b"fields", b"items"]);
    json.object_end();
}

fn item_branch(json: &mut Encoder, item: &run::outcome::ItemRule) {
    object_type(json);
    json.key(b"properties");
    json.object_start();
    const_string(json, b"kind", &item.kind);
    json.key(b"fields");
    fields_schema(json, &item.fields);
    json.object_end();
    required(json, &[b"kind", b"fields"]);
    json.object_end();
}

fn fields_schema(json: &mut Encoder, fields: &[run::outcome::FieldRule]) {
    object_type(json);
    json.key(b"properties");
    json.object_start();
    for field in fields {
        bounded_string(json, field);
    }
    json.object_end();
    json.key(b"required");
    json.array_start();
    for field in fields {
        if !field.optional {
            json.string(&field.name);
        }
    }
    json.array_end();
    json.object_end();
}

fn object_type(json: &mut Encoder) {
    json.object_start();
    json.key(b"type");
    json.string(b"object");
}

fn bounded_string(json: &mut Encoder, field: &run::outcome::FieldRule) {
    string_bounds(json, &field.name, field.max, true);
    if let Some(line) = &field.line {
        let optional = if field.optional { b"optional; if given, ".as_slice() } else { b"" };
        let max = skein_lib::Decimal::of(u64::from(field.max));
        json.key(b"description");
        json.string_parts(&[optional, b"nonempty, at most ", max.as_bytes(), b" bytes. ", line]);
    }
    json.object_end();
}

fn string_bounds(json: &mut Encoder, name: &[u8], maximum: u32, nonempty: bool) {
    json.key(name);
    json.object_start();
    json.key(b"type");
    json.string(b"string");
    if nonempty {
        json.key(b"minLength");
        json.unsigned(1);
    }
    json.key(b"maxLength");
    json.unsigned(u64::from(maximum));
}

fn const_string(json: &mut Encoder, name: &[u8], value: &[u8]) {
    json.key(name);
    json.object_start();
    json.key(b"const");
    json.string(value);
    json.object_end();
}

fn required(json: &mut Encoder, names: &[&[u8]]) {
    json.key(b"required");
    json.array_start();
    for name in names {
        json.string(name);
    }
    json.array_end();
}

/// Decode a provider's declared result under a bounded admitted contract.
/// Shape and aggregate policy are validated by the run after this translation.
#[must_use]
pub fn decode_finish(input: &[u8], contract: &run::outcome::OutcomeSpec, limits: &Limits) -> llm::Decoded {
    let document = match crate::decode::admit(input, limits) {
        Ok(document) => document,
        Err(problem) => return llm::Decoded::Invalid { problem },
    };
    let document = document.document();
    let value = Value { start: 0, end: document.len() };
    let outcome = match declared(document, value, contract) {
        Ok(outcome) => outcome,
        Err(problem) => return llm::Decoded::Invalid { problem },
    };
    llm::Decoded::Served { ask: run::Ask::Finish { outcome } }
}

/// Decode a finish call's outcome, accepting a bare form from scripted peers.
#[must_use]
pub fn decode_finish_call(input: &[u8], contract: &run::outcome::OutcomeSpec, limits: &Limits) -> llm::Decoded {
    let admitted = match crate::decode::admit(input, limits) {
        Ok(document) => document,
        Err(problem) => return llm::Decoded::Invalid { problem },
    };
    let document = admitted.document();
    let value = match document.member(0, b"outcome") {
        Some(start) => {
            if kind(document, start) != Some(JsonKind::ObjectStart) {
                return llm::Decoded::Invalid { problem: llm::Problem::NotAnObject };
            }
            let end = document.value_end(start).expect("admitted outcome object");
            Value { start, end }
        }
        None => {
            if document.member(0, b"form").is_none() {
                return llm::Decoded::Invalid {
                    problem: llm::Problem::Missing { field: b"outcome".as_slice().into() },
                };
            }
            Value { start: 0, end: document.len() }
        }
    };
    match declared(document, value, contract) {
        Ok(outcome) => llm::Decoded::Served { ask: run::Ask::Finish { outcome } },
        Err(problem) => llm::Decoded::Invalid { problem },
    }
}

/// Decode the separately granted delivery's host fields.
#[must_use]
pub fn decode_deliver(input: &[u8], _change: &run::outcome::ChangeSpec, limits: &Limits) -> llm::Decoded {
    let document = match crate::decode::admit(input, limits) {
        Ok(document) => document,
        Err(problem) => return llm::Decoded::Invalid { problem },
    };
    let fields = match required_fields(document.document(), Value { start: 0, end: document.document().len() }) {
        Ok(fields) => fields,
        Err(problem) => return llm::Decoded::Invalid { problem },
    };
    llm::Decoded::Served { ask: run::Ask::Deliver { change: run::outcome::Change { fields } } }
}

fn declared(
    document: &Document,
    value: Value,
    contract: &run::outcome::OutcomeSpec,
) -> Result<run::outcome::Declared, llm::Problem> {
    let form = required_string(document, value, b"form")?;
    let outcome = match form.as_ref() {
        b"change" => run::outcome::Declared::Change(run::outcome::Change { fields: required_fields(document, value)? }),
        b"report" => run::outcome::Declared::Report(run::outcome::Report {
            text: required_string(document, value, b"text")?,
            fields: text_fields(document, value, contract.report.as_ref())?,
        }),
        b"failure" => run::outcome::Declared::Failure(run::outcome::DeclaredFailure {
            reason: required_string(document, value, b"reason")?,
            fields: text_fields(document, value, contract.failure.as_ref())?,
        }),
        b"verdict" => run::outcome::Declared::Verdict(run::outcome::Verdict {
            name: required_string(document, value, b"label")?,
            text: required_string(document, value, b"text")?,
            fields: required_fields(document, value)?,
            items: items(document, value)?,
        }),
        _ => return Err(llm::Problem::BadValue { field: b"form".as_slice().into() }),
    };
    Ok(outcome)
}

/// An tool's indexed object or value range in one admitted document.
/// It borrows no text and is kept only during the current decoding call.
#[derive(Clone, Copy)]
struct Value {
    start: u32,
    end: u32,
}

fn text_fields(
    document: &Document,
    object: Value,
    rule: Option<&run::outcome::TextSpec>,
) -> Result<Box<[run::outcome::Field]>, llm::Problem> {
    if let Some(rule) = rule
        && document.member(object.start, b"fields").is_none()
    {
        for field in &rule.fields {
            if !field.optional {
                return required_fields(document, object);
            }
        }
        return Ok(Box::new([]));
    }
    required_fields(document, object)
}

fn required_fields(document: &Document, object: Value) -> Result<Box<[run::outcome::Field]>, llm::Problem> {
    let value = required_value(document, object, b"fields")?;
    if kind(document, value.start) != Some(JsonKind::ObjectStart) {
        return Err(wrong_type(b"fields"));
    }
    let mut fields = List::with_capacity(value.end.checked_sub(value.start).ok_or(llm::Problem::NotAnObject)?);
    let mut cursor = value.start.checked_add(1).ok_or(llm::Problem::TooLarge)?;
    for _ in value.start..value.end {
        match kind(document, cursor) {
            Some(JsonKind::Key) => {
                let name = text(document, cursor)?;
                let next = cursor.checked_add(1).ok_or(llm::Problem::TooLarge)?;
                if kind(document, next) != Some(JsonKind::String) {
                    return Err(wrong_type(name));
                }
                fields
                    .push(run::outcome::Field { name: name.into(), value: text(document, next)?.into() })
                    .or(Err(llm::Problem::TooLarge))?;
                cursor = next.checked_add(1).ok_or(llm::Problem::TooLarge)?;
            }
            Some(JsonKind::ObjectEnd) => return Ok(fields.into_boxed()),
            Some(_) | None => return Err(llm::Problem::NotAnObject),
        }
    }
    Err(llm::Problem::NotAnObject)
}

fn items(document: &Document, object: Value) -> Result<Box<[run::outcome::Item]>, llm::Problem> {
    let value = required_value(document, object, b"items")?;
    if kind(document, value.start) != Some(JsonKind::ArrayStart) {
        return Err(wrong_type(b"items"));
    }
    let mut items = List::with_capacity(value.end.checked_sub(value.start).ok_or(llm::Problem::NotAnObject)?);
    let mut cursor = value.start.checked_add(1).ok_or(llm::Problem::TooLarge)?;
    for _ in value.start..value.end {
        match kind(document, cursor) {
            Some(JsonKind::ArrayEnd) => return Ok(items.into_boxed()),
            Some(JsonKind::ObjectStart) => {
                let end = value_end(document, cursor, value.end).ok_or(llm::Problem::NotAnObject)?;
                let one = Value { start: cursor, end };
                items
                    .push(run::outcome::Item {
                        kind: required_string(document, one, b"kind")?,
                        fields: required_fields(document, one)?,
                    })
                    .or(Err(llm::Problem::TooLarge))?;
                cursor = end;
            }
            Some(_) => return Err(wrong_type(b"items")),
            None => return Err(llm::Problem::NotAnObject),
        }
    }
    Err(llm::Problem::NotAnObject)
}

fn required_string(document: &Document, object: Value, name: &[u8]) -> Result<Box<[u8]>, llm::Problem> {
    let value = required_value(document, object, name)?;
    if kind(document, value.start) != Some(JsonKind::String) || value.end.checked_sub(value.start) != Some(1) {
        return Err(wrong_type(name));
    }
    Ok(text(document, value.start)?.into())
}

fn required_value(document: &Document, object: Value, name: &[u8]) -> Result<Value, llm::Problem> {
    let start = document.member(object.start, name).ok_or(llm::Problem::Missing { field: name.into() })?;
    let end = value_end(document, start, object.end).ok_or(llm::Problem::NotAnObject)?;
    Ok(Value { start, end })
}

fn value_end(document: &Document, start: u32, bound: u32) -> Option<u32> {
    if kind(document, start) == Some(JsonKind::Long) {
        return None;
    }
    let end = document.value_end(start)?;
    if end <= bound { Some(end) } else { None }
}

fn kind(document: &Document, index: u32) -> Option<JsonKind> {
    Some(document.token(index)?.kind)
}

fn text(document: &Document, index: u32) -> Result<&[u8], llm::Problem> {
    document.text(document.token(index).ok_or(llm::Problem::NotAnObject)?).ok_or(llm::Problem::NotAnObject)
}

fn wrong_type(name: &[u8]) -> llm::Problem {
    llm::Problem::WrongType { field: name.into() }
}
