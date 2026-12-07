//! Bounded JSON reads and compact subtrees (skein/docs/design/net/mcp.md, 8, 10 and 11).

use alloc::boxed::Box;

use skein_json::{Document, Kind, ParseError, document, tokenizer, writer};
use skein_lib::{bytes, usize_of};

pub(super) fn parse(input: &[u8], depth: u32) -> Result<Document, ParseError> {
    let bound = u32::try_from(input.len()).unwrap_or(u32::MAX);
    let limits = tokenizer::Limits {
        depth: depth.min(bound),
        string: bound,
        number: bound,
        chunk: bound.clamp(1, 4096),
        length: bound.min(u32::MAX.saturating_sub(1)),
    };
    // Each retained token consumes at least one source byte; decoding never adds bytes.
    skein_json::parse(input, &limits, &document::Limits { tokens: bound, text: bound })
}

pub(super) fn kind(document: &Document, index: u32) -> Kind {
    document.token(index).expect("index names a value in the document").kind
}

pub(super) fn text(document: &Document, index: u32) -> Option<&[u8]> {
    let record = document.token(index)?;
    if record.kind == Kind::String { document.text(record) } else { None }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Duplicate;

/// The direct member, distinguishing absence from ambiguity.
pub(super) fn field(document: &Document, object: u32, name: &[u8]) -> Result<Option<u32>, Duplicate> {
    let Some(first) = document.member(object, name) else { return Ok(None) };
    let mut next = after(document, first);
    let remaining = document.len().saturating_sub(next);
    for _ in 0..remaining {
        let key = document.token(next).expect("the object ends or has another member");
        if key.kind == Kind::ObjectEnd {
            return Ok(Some(first));
        }
        if document.text(key).expect("the key's text was retained") == name {
            return Err(Duplicate);
        }
        next = after(document, next.checked_add(1).expect("the key precedes its value"));
    }
    unreachable!("a parsed object's closing token follows its members")
}

pub(super) fn after(document: &Document, index: u32) -> u32 {
    document.value_end(index).expect("the parsed value is whole")
}

fn spell(encoder: &mut writer::Encoder, document: &Document, start: u32, end: u32) {
    for index in start..end {
        let record = document.token(index).expect("the parsed subtree is whole");
        let text = document.text(record).expect("the document retained the record's text");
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
            Kind::Long => unreachable!("parse retains every string"),
        }
    }
}

pub(super) fn raw(document: &Document, index: u32, bound: u32) -> Option<Box<[u8]>> {
    let end = after(document, index);
    let limits = writer::Limits { depth: end.checked_sub(index).expect("the subtree's token count"), length: bound };
    let mut measure = writer::Encoder::measure(&limits);
    spell(&mut measure, document, index, end);
    let len = measure.measured().ok()?;
    let mut write = writer::Encoder::write(len, &limits);
    spell(&mut write, document, index, end);
    Some(write.finish())
}

pub(super) fn request_id(document: &Document, index: u32, bound: u32) -> Option<Box<[u8]>> {
    let record = document.token(index)?;
    match record.kind {
        Kind::String => raw(document, index, bound),
        Kind::Number => {
            let digits = document.text(record)?;
            if digits.len() > usize_of(bound) {
                return None;
            }
            // JSON already checked the spelling; only digits and a leading minus are integer syntax.
            for byte in digits.strip_prefix(b"-").unwrap_or(digits) {
                if !byte.is_ascii_digit() {
                    return None;
                }
            }
            Some(bytes::copy_of(digits))
        }
        Kind::ObjectStart
        | Kind::ObjectEnd
        | Kind::ArrayStart
        | Kind::ArrayEnd
        | Kind::Key
        | Kind::True
        | Kind::False
        | Kind::Null
        | Kind::Long => None,
    }
}

pub(super) fn same_id(left: &[u8], right: &[u8]) -> bool {
    // Quoted string ids cannot match numbers. Integer zero has two source spellings.
    let left = if left == b"-0" { b"0" } else { left };
    let right = if right == b"-0" { b"0" } else { right };
    left == right
}

pub(super) fn host_value(input: &[u8], answer_bytes: u32) -> Result<Document, ParseError> {
    // Two delimiters per level. Widen for a host value too long to use the usual
    // answer budget: whitespace can disappear, and a valid oversize value is not a grammar error.
    let source_bytes = u32::try_from(input.len()).unwrap_or(u32::MAX);
    let depth = answer_bytes.max(source_bytes).checked_div(2).expect("two delimiters per level");
    parse(input, depth)
}
