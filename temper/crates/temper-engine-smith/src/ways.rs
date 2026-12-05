//! Decode and page `read_ways` (temper/docs/design/domain/agent/tools-ways.md, 5 and 6).
use crate::{Problem, json::Value};
use skein_lib::{Decimal, bytes};
use smith_domain_run::HostAnswer;
use temper_engine_domain::{Tool, WaysAnswer, WaysRead};

#[cfg(test)]
#[path = "tests/ways.rs"]
mod tests;

pub(crate) fn decode(value: &Value) -> Result<Tool, Problem> {
    let what = value.required(b"what")?.text(b"what")?;
    let read = match what.as_ref() {
        b"ways" | b"copy" => {
            if value.field(b"name")?.is_some() {
                return Err(Problem::ActMember { tool: b"read_ways", member: b"name".as_slice().into() });
            }
            if what.as_ref() == b"ways" { WaysRead::Ways } else { WaysRead::Copy }
        }
        b"take" => WaysRead::Take { name: value.required(b"name")?.text(b"name")? },
        _ => return Err(Problem::Range(b"what")),
    };
    let from = match value.field(b"from")? {
        Some(value) => value.small(b"from")?,
        None => 0,
    };
    Ok(Tool::ReadWays { read, from })
}

/// Print the typed answer and cut one page from its text.
#[must_use]
pub fn ways_answer(answer: &WaysAnswer, from: u32, room: u32) -> HostAnswer {
    let room = skein_lib::usize_of(room).min(HostAnswer::CAPACITY);
    let text = match answer {
        WaysAnswer::Ways(document) => crate::see::ways_text(document),
        WaysAnswer::Refused(words) => return refused(words, room),
    };
    page(&text, from, room)
}

fn page(text: &[u8], from: u32, room: usize) -> HostAnswer {
    const END: &[u8] = b"end\n";
    // Like a documentation read, an offset inside a character starts after it.
    let mut start = skein_lib::usize_of(from);
    for _ in 0..3_u8 {
        if continuation(text.get(start)) {
            start = start.checked_add(1).expect("UTF-8 character ends within the text");
        } else {
            break;
        }
    }
    let rest = text.get(start..).unwrap_or_default();
    if rest.is_empty() {
        let from = Decimal::of(u64::from(from));
        return refused(&bytes::concat(&[b"read_ways: nothing from byte ", from.as_bytes(), b"; read from 0"]), room);
    }
    if rest.len().saturating_add(separator(rest).len()).saturating_add(END.len()) <= room {
        return success(&[rest, separator(rest), END]);
    }
    if let Some((part, next)) = prefix(rest, start, room) {
        return success(&[part, separator(part), b"next: ", next.as_bytes(), b"\n"]);
    }
    refused(b"read_ways: host answer limit cannot hold a page", room)
}

fn prefix(rest: &[u8], start: usize, room: usize) -> Option<(&[u8], Decimal)> {
    let available = room.saturating_sub(b"next: 0\n".len());
    let window = bytes::utf8_prefix(rest, available);
    let mut cut = None;
    // Walk backward from the bound. Keep the longest character cut as a
    // fallback, but take the last complete line if it and its footer fit.
    for (offset, byte) in window.iter().enumerate().rev() {
        let line = *byte == b'\n';
        if !line && cut.is_some() {
            continue;
        }
        let length = offset.checked_add(1).expect("byte in the page");
        if continuation(rest.get(length)) {
            continue;
        }
        let next = u32::try_from(start.checked_add(length)?).ok()?;
        let next = Decimal::of(u64::from(next));
        let part = rest.get(..length).expect("cut within the text");
        let footer = b"next: \n".len().saturating_add(next.as_bytes().len()).saturating_add(separator(part).len());
        if length.saturating_add(footer) <= room {
            cut = Some((part, next));
            if line {
                break;
            }
        }
    }
    cut
}

fn continuation(byte: Option<&u8>) -> bool {
    match byte {
        Some(byte) => byte & 0xc0 == 0x80,
        None => false,
    }
}

fn separator(part: &[u8]) -> &'static [u8] {
    if part.ends_with(b"\n") { b"" } else { b"\n" }
}

fn success(parts: &[&[u8]]) -> HostAnswer {
    HostAnswer::new(bytes::concat(parts), false).expect("page within the host answer room")
}

fn refused(words: &[u8], room: usize) -> HostAnswer {
    HostAnswer::new(bytes::utf8_prefix(words, room).into(), true).expect("refusal within the host answer room")
}
