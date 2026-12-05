//! Responses replay display and read copies (skein/docs/design/llm/vocabulary.md, 1).

use super::{DecodeError, Json, json, measured};
use crate::{Cap, DocumentLimits, wire::reasoning::replay_item};
use alloc::boxed::Box;
use skein_json::{Document, Kind, writer::Encoder};
use skein_lib::{Writer, bytes};

pub(crate) fn summary(value: &Json, limit: usize) -> Box<[u8]> {
    let mut measure = Writer::measure(limit);
    if write_summary(&mut measure, value).is_err() || measure.written() == 0 {
        return Box::new([]);
    }
    let mut out = Writer::new(measure.written());
    write_summary(&mut out, value).expect("measured summary of the same replay");
    out.finish()
}

fn write_summary(out: &mut Writer, value: &Json) -> Result<(), DecodeError> {
    let mut next = 0;
    let mut clipped = false;
    for _token in 0..json::len(value.view()) {
        let Some(item) = replay_item(value, &mut next)? else {
            break;
        };
        // Check the whole run even if a prefix fills the display budget.
        if let Some(list) = summary_list(item)?
            && !clipped
            && out.room() != 0
            && json::kind(list, 0) == Some(Kind::ArrayStart)
        {
            clipped = append_entries(out, list)?;
        }
    }
    Ok(())
}

fn append_entries(out: &mut Writer, list: (&Document, json::Span)) -> Result<bool, DecodeError> {
    let mut at = 1;
    for _token in 0..json::len(list) {
        if json::kind(list, at) == Some(Kind::ArrayEnd) {
            return Ok(false);
        }
        let entry = json::value_at(list, at)?;
        at = at.checked_add(json::len(entry)).ok_or(DecodeError::Malformed)?;
        if let Some(text) = entry_text(entry) {
            if out.written() != 0 && out.put(b"\n").is_err() {
                return Ok(true);
            }
            let prefix = bytes::utf8_prefix(text, out.room());
            out.put(prefix).expect("prefix fits remaining bytes");
            if prefix.len() < text.len() || out.room() == 0 {
                return Ok(true);
            }
        }
    }
    Err(DecodeError::Malformed)
}

fn entry_text(view: (&Document, json::Span)) -> Option<&[u8]> {
    let kind = json::text_ref(json::reported_field(view, b"type")?).ok()?;
    if kind != b"summary_text" {
        return None;
    }
    let text = json::text_ref(json::reported_field(view, b"text")?).ok()?;
    if text.is_empty() { None } else { Some(text) }
}

fn summary_list(view: (&Document, json::Span)) -> Result<Option<(&Document, json::Span)>, DecodeError> {
    let Some(kind) = json::optional_at(view, json::field(view, b"type")?)? else {
        return Ok(None);
    };
    if json::text_ref(kind)? != b"reasoning" {
        return Ok(None);
    }
    json::optional_at(view, json::field(view, b"summary")?)
}

pub(crate) fn without_summary(value: Json, limits: &DocumentLimits) -> Result<Json, DecodeError> {
    match cleared_payload(&value, limits)? {
        Some(bytes) => {
            drop(value);
            Json::from_bytes(&bytes, limits)
        }
        None => Ok(value),
    }
}

pub(crate) fn cleared_payload(value: &Json, limits: &DocumentLimits) -> Result<Option<Box<[u8]>>, DecodeError> {
    let bounded = limits.writer_limits();
    let mut measure = Encoder::measure(&bounded);
    if !write_without_summary(&mut measure, value)? {
        return Ok(None);
    }
    let length = measured(measure, bounded, Cap::Retained)?;
    let mut out = Encoder::write(length, &bounded);
    let _changed = write_without_summary(&mut out, value)?;
    Ok(Some(out.finish()))
}

fn write_without_summary(out: &mut Encoder, value: &Json) -> Result<bool, DecodeError> {
    let array = json::kind(value.view(), 0) == Some(Kind::ArrayStart);
    if array {
        out.array_start();
    }
    let mut changed = false;
    let mut next = 0;
    for _token in 0..json::len(value.view()) {
        let Some(item) = replay_item(value, &mut next)? else {
            break;
        };
        // Clear the entire field without interpreting any of its entries. A
        // missing field is already withheld; don't add one to stored replay.
        let clear = match summary_list(item)? {
            Some(list) => json::kind(list, 0) != Some(Kind::ArrayStart) || json::len(list) != 2,
            None => false,
        };
        write_replay_item(out, item, clear);
        changed |= clear;
    }
    if array {
        out.array_end();
    }
    Ok(changed)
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
