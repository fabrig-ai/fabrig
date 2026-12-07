//! A status agent's report as heard by the forge (temper/docs/design/domain/forge/status-agent.md, 1).
use super::{BRIEF_POINT_BYTES, BRIEF_POINTS, Brief, PURPOSE_NAME_BYTES, PURPOSE_PIECES, PURPOSES, PointTone, Purpose};
use skein_lib::{List, Wall, bytes};

/// Read the status agent's report at the facts it covers, whether heard or laid.
#[must_use]
pub fn brief_from_report(words: &[u8], at: Wall, landed: u64, main: u64, findings: Option<[u8; 32]>) -> Option<Brief> {
    let mut points = List::with_capacity(u32::try_from(BRIEF_POINTS).expect("point bound"));
    let mut tones = List::with_capacity(points.capacity());
    let mut purposes = List::with_capacity(u32::try_from(PURPOSES).expect("purpose bound"));
    let mut progress = false;
    let mut has_bullets = false;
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
        } else if let Some(point) = line.strip_prefix(b"- ") {
            has_bullets = true;
            if points.room() != 0 {
                let point = point.trim_ascii();
                let (tone, text) = toned_point(point).unwrap_or((PointTone::None, point));
                if !text.is_empty() {
                    points.push(crate::text::fit(text, BRIEF_POINT_BYTES, b"...")).expect("point room");
                    tones.push(tone).expect("one tone per point");
                }
            }
        }
        from = at.saturating_add(1);
    }
    if points.is_empty() {
        let first = words.get(..first_end).expect("first paragraph").trim_ascii();
        if has_bullets || first.is_empty() {
            return None;
        }
        points.push(crate::text::fit(first, BRIEF_POINT_BYTES, b"...")).expect("first point room");
        tones.push(PointTone::None).expect("one tone per point");
    }
    Some(Brief {
        points: points.into_boxed(),
        tones: tones.into_boxed(),
        purposes: purposes.into_boxed(),
        at,
        landed,
        findings,
        main,
    })
}

fn toned_point(point: &[u8]) -> Option<(PointTone, &[u8])> {
    let colon = bytes::find(point, b":")?;
    let word = point.get(..colon)?;
    let tone = if word.eq_ignore_ascii_case(b"landed") {
        PointTone::Landed
    } else if word.eq_ignore_ascii_case(b"moving") {
        PointTone::Moving
    } else if word.eq_ignore_ascii_case(b"trouble") {
        PointTone::Trouble
    } else if word.eq_ignore_ascii_case(b"needs you") {
        PointTone::NeedsYou
    } else {
        return None;
    };
    Some((tone, point.get(colon.saturating_add(1)..)?.trim_ascii()))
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
