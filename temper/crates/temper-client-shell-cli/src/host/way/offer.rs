//! Add offers without reserializing the repository's TOML.
use crate::directory::copy::{Copy, Target};
use skein_io::{digest, file, kernel::Error};
use skein_toml::{Limits, ValueKind};
use temper_protocol_ways::{
    Name,
    judgement::{File, offer_names},
    read_ways_toml,
};

pub(super) const FILE_BYTES: u32 = temper_protocol_ways::judgement::FILE_BYTES;
pub(super) const LAND: &[u8] = b"land";
const LIMITS: Limits = Limits { input_bytes: FILE_BYTES, depth: FILE_BYTES, entries: FILE_BYTES };

pub(super) struct Current {
    target: Target,
    bytes: Option<Box<[u8]>>,
}

impl Current {
    pub(super) fn read(target: Target, event: file::Event, name: &[u8]) -> Result<Self, Vec<u8>> {
        let bytes = if let file::Event::Loaded { bytes, .. } = event {
            Some(bytes)
        } else if matches!(event, file::Event::Failed { error: Error::NotFound, .. }) {
            None
        } else if matches!(event, file::Event::TooLarge { .. }) {
            return Err(refusal(b"", name, false));
        } else {
            return Err(target.failed(&event));
        };
        Ok(Self { target, bytes })
    }

    pub(super) fn offered(&self) -> Box<[Name]> {
        if let Some(bytes) = &self.bytes
            && let Ok(mut file) = File::open(bytes, true)
        {
            offer_names(&mut file)
        } else {
            Box::default()
        }
    }

    pub(super) fn copy(self, name: &[u8], with_land: bool) -> Result<Option<Copy>, Vec<u8>> {
        let Self { target, bytes } = self;
        if let Some(bytes) = bytes {
            match edit(&bytes, name, with_land) {
                Some(Edit::AlreadyOffered) => Ok(None),
                Some(Edit::Added(after)) => Ok(Some(Copy {
                    target,
                    bytes: after.into_boxed_slice(),
                    expected: file::Expect::Digest(digest::digest(&bytes)),
                })),
                None => Err(refusal(&bytes, name, with_land)),
            }
        } else {
            Ok(Some(Copy {
                target,
                bytes: line(&[], name, with_land).into_boxed_slice(),
                expected: file::Expect::Absent,
            }))
        }
    }
}

enum Edit {
    AlreadyOffered,
    Added(Vec<u8>),
}

struct Added<'a> {
    names: Vec<&'a [u8]>,
    first: bool,
}

impl<'a> Added<'a> {
    fn new(offered: &[Name], name: &'a [u8], with_land: bool) -> Self {
        let has_name = offered.iter().any(|offered| offered.as_ref() == name);
        let mut names = Vec::new();
        if with_land && !offered.iter().any(|offered| offered.as_ref() == LAND) {
            names.push(LAND);
        }
        if !has_name {
            names.push(name);
        }
        // If NAME is already offered, put a missing Land first and leave all existing names in order.
        Self { first: has_name && !names.is_empty(), names }
    }
}

fn edit(bytes: &[u8], name: &[u8], with_land: bool) -> Option<Edit> {
    let doc = skein_toml::parse(bytes, &LIMITS).ok()?;
    let entry = doc.get(doc.root(), b"offer")?;
    let ValueKind::Array(array) = entry.value.kind else { return None };
    let rows = usize::try_from(doc.array_len(array)?).ok()?;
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
    let offers = read_ways_toml(row).ok();
    let offered = offers.as_ref().map_or(&[][..], |config| &config.offer);
    if rows != offered.len() {
        return None;
    }
    let added = Added::new(offered, name, with_land);
    if added.names.is_empty() {
        return Some(Edit::AlreadyOffered);
    }
    let quoted = quoted(added.names.iter().copied());
    let (insert, written) = if added.first {
        let open = row.iter().position(|byte| *byte == b'[')?;
        (open + 1, [quoted.as_slice(), b", "].concat())
    } else {
        let insert = insertion(row, rows == 0)?;
        let separator = if rows == 0 { b"".as_slice() } else { b", " };
        (insert, [separator, &quoted].concat())
    };
    // The edited line alone must still read as the full offer with the added names.
    let edited_row = [&row[..insert], &written, &row[insert..]].concat();
    let parsed = read_ways_toml(&edited_row).ok()?;
    let expected = ordered(offered, &added);
    if !parsed.offer.iter().map(AsRef::as_ref).eq(expected)
        || bytes.len().checked_add(written.len())? > FILE_BYTES as usize
    {
        return None;
    }
    let at = start + insert;
    Some(Edit::Added([&bytes[..at], &written, &bytes[at..]].concat()))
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

fn ordered<'a>(offered: &'a [Name], added: &'a Added<'_>) -> impl Iterator<Item = &'a [u8]> {
    let (first, last) = if added.first { (added.names.as_slice(), &[][..]) } else { (&[][..], added.names.as_slice()) };
    first.iter().copied().chain(offered.iter().map(AsRef::as_ref)).chain(last.iter().copied())
}

fn quoted<'a>(names: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut text = Vec::new();
    for name in names {
        if !text.is_empty() {
            text.extend_from_slice(b", ");
        }
        text.push(b'"');
        text.extend_from_slice(name);
        text.push(b'"');
    }
    text
}

fn line(offered: &[Name], name: &[u8], with_land: bool) -> Vec<u8> {
    let added = Added::new(offered, name, with_land);
    [b"offer = [".as_slice(), &quoted(ordered(offered, &added)), b"]\n"].concat()
}

fn refusal(bytes: &[u8], name: &[u8], with_land: bool) -> Vec<u8> {
    if let Ok(config) = read_ways_toml(bytes) {
        let line = line(&config.offer, name, with_land);
        [b".temper/ways.toml: cannot append to offer in place; write this line instead:\n", line.trim_ascii_end()]
            .concat()
    } else {
        let line = line(&[], name, with_land);
        [b".temper/ways.toml: cannot append to offer in place; write an offer on one line, keeping any other names:\n", line.trim_ascii_end()].concat()
    }
}
