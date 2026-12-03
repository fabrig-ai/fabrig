//! A status agent's report as heard by the forge (temper/docs/design/domain/forge/attention.md, 3).
use super::{
    BRIEF_POINT_BYTES, BRIEF_POINTS, Brief, PURPOSE_NAME_BYTES, PURPOSE_PIECES, PURPOSES, Purpose, StatusRunning,
};
use skein_lib::{List, Wall, bytes};

pub(super) fn brief(words: &[u8], now: Wall, running: &StatusRunning) -> Option<Brief> {
    let mut points = List::with_capacity(u32::try_from(BRIEF_POINTS).expect("point bound"));
    let mut purposes = List::with_capacity(u32::try_from(PURPOSES).expect("purpose bound"));
    let mut progress = false;
    let mut first_end = words.len();
    let mut from = 0;
    for (at, byte) in words.iter().chain(core::iter::once(&b'\n')).enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let line = words.get(from..at).expect("report line").trim_ascii();
        if progress {
            if let Some(purpose) = purpose(line) {
                purposes.push(purpose).expect("purpose room");
                if purposes.room() == 0 {
                    break;
                }
            }
        } else if line == b"Progress:" {
            first_end = first_end.min(from);
            progress = true;
        } else if line.is_empty() {
            first_end = first_end.min(from);
        } else if points.room() != 0
            && let Some(point) = line.strip_prefix(b"- ")
        {
            points.push(crate::text::fit(point.trim_ascii(), BRIEF_POINT_BYTES, b"...")).expect("point room");
        }
        from = at.saturating_add(1);
    }
    if points.is_empty() {
        let first = words.get(..first_end).expect("first paragraph").trim_ascii();
        if first.is_empty() {
            return None;
        }
        points.push(crate::text::fit(first, BRIEF_POINT_BYTES, b"...")).expect("first point room");
    }
    Some(Brief {
        points: points.into_boxed(),
        purposes: purposes.into_boxed(),
        at: now,
        landed: running.landed,
        findings: running.findings,
        main: running.main,
    })
}

fn purpose(line: &[u8]) -> Option<Purpose> {
    let line = line.strip_prefix(b"- ").unwrap_or(line);
    for (at, byte) in line.iter().enumerate().rev() {
        if *byte != b':' {
            continue;
        }
        let name = line.get(..at)?.trim_ascii();
        if name.is_empty() {
            return None;
        }
        let pieces = pieces(line.get(at.saturating_add(1)..)?);
        if pieces.is_empty() {
            return None;
        }
        return Some(Purpose { name: crate::text::fit(name, PURPOSE_NAME_BYTES, b""), pieces: pieces.into_boxed() });
    }
    None
}

fn pieces(words: &[u8]) -> List<u64> {
    let mut pieces = List::with_capacity(u32::try_from(PURPOSE_PIECES).expect("piece bound"));
    let mut from = 0;
    for (at, byte) in words.iter().chain(core::iter::once(&b' ')).enumerate() {
        if byte.is_ascii_digit() {
            continue;
        }
        if let Some(piece) = bytes::decimal(words.get(from..at).expect("piece digits"))
            && !pieces.as_slice().contains(&piece)
        {
            pieces.push(piece).expect("piece room");
            if pieces.room() == 0 {
                break;
            }
        }
        from = at.saturating_add(1);
    }
    pieces
}
