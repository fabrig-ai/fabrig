//! Append an offer without reserializing the repository's TOML.
use crate::directory::copy::{Copy, Target};
use skein_io::{digest, file, kernel::Error};
use skein_toml::{Limits, ValueKind};
use temper_protocol_temper_dir::read_ways_toml;

pub(super) const FILE_BYTES: u32 = 65_536; // temper/docs/design/protocol/temper-dir.md, 3.
const LIMITS: Limits = Limits { input_bytes: FILE_BYTES, depth: FILE_BYTES, entries: FILE_BYTES };

pub(super) fn copy(name: &[u8], target: Target, event: file::Event) -> Result<Option<Copy>, Vec<u8>> {
    if let file::Event::Loaded { bytes, .. } = event {
        match append(&bytes, name) {
            Some(Edit::AlreadyOffered) => Ok(None),
            Some(Edit::Appended(after)) => Ok(Some(Copy {
                target,
                bytes: after.into_boxed_slice(),
                expected: file::Expect::Digest(digest::digest(&bytes)),
            })),
            None => Err(refusal(&bytes, name)),
        }
    } else if matches!(event, file::Event::Failed { error: Error::NotFound, .. }) {
        Ok(Some(Copy { target, bytes: line(&[], name).into_boxed_slice(), expected: file::Expect::Absent }))
    } else if matches!(event, file::Event::TooLarge { .. }) {
        Err(refusal(b"", name))
    } else {
        Err(target.failed(&event))
    }
}

enum Edit {
    AlreadyOffered,
    Appended(Vec<u8>),
}

fn append(bytes: &[u8], name: &[u8]) -> Option<Edit> {
    let doc = skein_toml::parse(bytes, &LIMITS).ok()?;
    let entry = doc.get(doc.root(), b"offer")?;
    let ValueKind::Array(array) = entry.value.kind else { return None };
    let rows = doc.array_len(array)?;
    let mut start = 0;
    let mut row = None;
    for (index, candidate) in bytes.split_inclusive(|byte| *byte == b'\n').enumerate() {
        if u64::try_from(index).ok()?.checked_add(1)? == entry.line {
            row = Some(candidate);
            break;
        }
        start += candidate.len();
    }
    let row = row?;
    if let Ok(offers) = read_ways_toml(row)
        && offers.offer.iter().any(|offered| offered.as_ref() == name)
    {
        return Some(Edit::AlreadyOffered);
    }
    let insert = insertion(row, rows == 0)?;
    let separator = if rows == 0 { b"".as_slice() } else { b", " };
    let added = [separator, b"\"", name, b"\""].concat();
    // This also rules out a bracket in a multiline value or comment: the
    // edited line alone must read back as the full offer with one more name.
    let edited_row = [&row[..insert], &added, &row[insert..]].concat();
    let parsed = read_ways_toml(&edited_row).ok()?;
    if parsed.offer.len() != usize::try_from(rows).ok()?.checked_add(1)?
        || parsed.offer.last()?.as_ref() != name
        || bytes.len().checked_add(added.len())? > FILE_BYTES as usize
    {
        return None;
    }
    let at = start + insert;
    Some(Edit::Appended([&bytes[..at], &added, &bytes[at..]].concat()))
}

fn insertion(row: &[u8], empty: bool) -> Option<usize> {
    let before_comment = row.split(|byte| *byte == b'#').next()?;
    let close = before_comment.iter().rposition(|byte| *byte == b']')?;
    let before = before_comment.get(..close)?.trim_ascii_end();
    if empty {
        before.ends_with(b"[").then_some(before.len())
    } else {
        Some(before.strip_suffix(b",").unwrap_or(before).trim_ascii_end().len())
    }
}

fn line(offered: &[Box<[u8]>], name: &[u8]) -> Vec<u8> {
    let mut line = b"offer = [".to_vec();
    let mut has_name = false;
    for existing in offered {
        line.extend_from_slice(&[b"\"", existing.as_ref(), b"\", "].concat());
        has_name |= existing.as_ref() == name;
    }
    if has_name {
        line.truncate(line.len() - 2);
    } else {
        line.extend_from_slice(&[b"\"", name, b"\""].concat());
    }
    line.extend_from_slice(b"]\n");
    line
}

fn refusal(bytes: &[u8], name: &[u8]) -> Vec<u8> {
    if let Ok(config) = read_ways_toml(bytes) {
        let line = line(&config.offer, name);
        [b".temper/ways.toml: cannot append to offer in place; write this line instead:\n", line.trim_ascii_end()]
            .concat()
    } else {
        let line = line(&[], name);
        [b".temper/ways.toml: cannot append to offer in place; write an offer on one line, keeping any other names:\n", line.trim_ascii_end()].concat()
    }
}
