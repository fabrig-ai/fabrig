//! Decode, print and page `read_ways` (temper/docs/design/domain/agent/tools-ways.md, 3, 5 and 6).
use crate::{Problem, json::Value, see};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use smith_domain_run::HostAnswer;
use temper_engine_domain::{Tool, WaysAnswer, WaysRead};
use temper_engine_domain_ways::CopyWays;
use temper_protocol_ways::judgement::way_path;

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
        WaysAnswer::Ways(document) => see::ways_text(document),
        WaysAnswer::Copy { task, judged } => copy_text(*task, judged),
        WaysAnswer::Refused(words) => return refused(words, room),
    };
    page(&text, from, room)
}

fn copy_text(task: u64, copy: &CopyWays) -> Box<[u8]> {
    let mut parts = List::uncapped();
    let commit = temper_engine_domain::commit_text(&copy.commit);
    let commit = commit.get(..40).expect("copy judgement names 40 commit digits");
    parts
        .push(bytes::concat(&[
            b"Judged at ",
            commit,
            b", chat ",
            Decimal::of(task).as_bytes(),
            b"'s copy.\n\nWays offered\n",
        ]))
        .expect("copy heading");
    if !copy.read {
        parts.push(b"- none: .temper/ways.toml doesn't read\n".as_slice().into()).expect("unread catalogue");
    } else if copy.ways.is_empty() {
        parts.push(b"- none\n".as_slice().into()).expect("empty offer");
    } else {
        for row in &copy.ways {
            let lines = if copy.omitted.contains(&row.name) {
                bytes::concat(&[
                    b"`",
                    &row.name,
                    b"`\n- ",
                    &way_path(&row.name),
                    b": faults past the 16 the judgement names\n",
                ])
            } else {
                see::way_lines(row)
            };
            parts.push(lines).expect("copy way");
        }
    }

    parts.push(b"\nOther faults\n".as_slice().into()).expect("fault heading");
    for fault in &copy.faults {
        parts.push(bytes::concat(&[b"- ", fault, b"\n"])).expect("copy fault");
    }
    if copy.past != 0 {
        let count = Decimal::of(u64::from(copy.past));
        parts.push(bytes::concat(&[b"- and ", count.as_bytes(), b" more\n"])).expect("omitted fault count");
    } else if copy.faults.is_empty() {
        parts.push(b"- none\n".as_slice().into()).expect("no other faults");
    }

    parts.push(b"\nExits of a chat\n".as_slice().into()).expect("exits heading");
    for exit in &copy.exits {
        parts.push(see::exit_line(&exit.name, exit.kind)).expect("copy exit");
    }
    if copy.exits.is_empty() {
        parts.push(b"- none\n".as_slice().into()).expect("no exits");
    }
    if !copy.composed.is_empty() {
        parts.push(b"\nComposed from the stock\n".as_slice().into()).expect("composition heading");
        for path in &copy.composed {
            parts.push(bytes::concat(&[b"- ", path, b"\n"])).expect("composed path");
        }
        parts
            .push(b"The copy must hold these before it lands; take gives each.\n".as_slice().into())
            .expect("composition advice");
    }
    see::join_parts(&parts)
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
