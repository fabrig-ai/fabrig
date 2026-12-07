//! Top-level view and chat blocks in committed text (temper/docs/design/client/pages/chat/conversation.md, 3).
use crate::Limits;
use skein_lib::List;

/// One part of a text: Markdown, a view address, or words for a new chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Text(&'a str),
    View(&'a [u8]),
    Chat(&'a [u8]),
}

struct Fence {
    byte: u8,
    length: usize,
    start: usize,
    body: usize,
    kind: Kind,
    top: bool,
}

#[derive(Clone, Copy)]
enum Kind {
    Code,
    View,
    Chat,
}

/// Split out top-level view addresses and chat hand-offs.
#[must_use]
pub fn parts(text: &str) -> List<Part<'_>> {
    let mut parts = List::with_capacity(Limits::view_parts());
    let mut fence: Option<Fence> = None;
    let mut offset: usize = 0;
    let mut retained: usize = 0;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        offset = offset.checked_add(raw.len()).expect("line ends in text");
        let line = raw.trim_end_matches(['\r', '\n']);
        if let Some(open) = &fence {
            if let Some((byte, length, tail)) = delimiter(if open.top { line } else { container_line(line) })
                && byte == open.byte
                && length >= open.length
                && tail.trim().is_empty()
            {
                let body = text.get(open.body..start).expect("fence body in text");
                let body = body.strip_suffix('\n').unwrap_or(body);
                let body = body.strip_suffix('\r').unwrap_or(body);
                if let Some(part) = special(open.kind, body) {
                    let needed: u32 = if retained < open.start { 2 } else { 1 };
                    let tail = u32::from(offset < text.len());
                    if parts.room() < needed.saturating_add(tail) {
                        break;
                    }
                    if retained < open.start {
                        parts
                            .push(Part::Text(text.get(retained..open.start).expect("text before fence")))
                            .expect("room for text");
                    }
                    parts.push(part).expect("room for block");
                    retained = offset;
                }
                fence = None;
            }
            continue;
        }
        let nested = container_line(line);
        if let Some((byte, length, info)) = delimiter(nested) {
            let top = nested.len() == line.len();
            let kind = if top {
                match info.trim() {
                    "view" => Kind::View,
                    "chat" => Kind::Chat,
                    _ => Kind::Code,
                }
            } else {
                Kind::Code
            };
            fence = Some(Fence { byte, length, start, body: offset, kind, top });
        }
    }
    if retained < text.len() {
        parts.push(Part::Text(text.get(retained..).expect("text remainder"))).expect("room for remainder");
    }
    parts
}

fn special(kind: Kind, body: &str) -> Option<Part<'_>> {
    match kind {
        Kind::View => {
            let address = body.trim();
            if !body.contains(['\n', '\r']) && !address.is_empty() && address.len() <= 512 {
                Some(Part::View(address.as_bytes()))
            } else {
                None
            }
        }
        Kind::Chat if body.len() <= 4096 && !body.trim().is_empty() => Some(Part::Chat(body.as_bytes())),
        Kind::Code | Kind::Chat => None,
    }
}

fn delimiter(line: &str) -> Option<(u8, usize, &str)> {
    let (byte, length) = fence_marks(line.as_bytes())?;
    Some((byte, length, line.get(length..).expect("ASCII delimiter")))
}

/// The byte and length of a fence's marks at the start of a line.
#[must_use]
pub fn fence_marks(line: &[u8]) -> Option<(u8, usize)> {
    let byte = *line.first()?;
    if byte != b'`' && byte != b'~' {
        return None;
    }
    let mut length: usize = 0;
    for current in line {
        if *current != byte {
            break;
        }
        length = length.checked_add(1).expect("delimiter in line");
    }
    if length < 3 {
        return None;
    }
    Some((byte, length))
}

// Fences in indented code, quotes and list items protect their bodies too.
fn container_line(line: &str) -> &str {
    let mut line = line.trim_start();
    for _ in 0..line.len() {
        if let Some(rest) = line.strip_prefix('>') {
            line = rest.trim_start();
        } else if let Some(rest) = list_line(line) {
            line = rest.trim_start();
        } else {
            break;
        }
    }
    line
}
fn list_line(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest);
        }
    }
    let mut digits: usize = 0;
    for byte in line.bytes() {
        if !byte.is_ascii_digit() {
            break;
        }
        digits = digits.checked_add(1).expect("digits in line");
    }
    if digits == 0 {
        return None;
    }
    line.get(digits..)?.strip_prefix(". ")
}
