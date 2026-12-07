//! A standing role's named topics (temper/docs/design/domain/forge/topics.md, 1.4).

use alloc::boxed::Box;
use skein_lib::{List, Overflow, Writer, bytes};

pub const HEARS_LIMIT: u32 = 4;
const LABEL: &[u8] = b"Hears:";
const PREFIX: &[u8] = b"Hears: ";
const FORM: &[u8] = b"`Hears:` needs landings REPOSITORY BRANCH [PATH]..., ci REPOSITORY HEAD, pull REPOSITORY NUMBER, or participation REPOSITORY NUMBER";
const EXCESS: &[u8] = b"at most four `Hears:` lines";

/// The same topic and paths as an agent subscription, with the adoption still named.
/// Keep its valid spelling for the writer (e.g. a 64-digit head with a zero tail).
#[derive(Debug)]
pub struct HeardTopic {
    repository: Box<[u8]>,
    topic: HeardKind,
    paths: Box<[Box<[u8]>]>,
    spelling: Box<[u8]>,
}

/// A named topic before the engine resolves its repository.
#[derive(Debug, PartialEq, Eq)]
pub enum HeardKind {
    Landings { branch: Box<[u8]> },
    Ci { head: [u8; 32] },
    Pull { number: u64 },
    Participation { number: u64 },
}

impl HeardTopic {
    #[must_use]
    pub fn repository(&self) -> &[u8] {
        &self.repository
    }

    /// Compare the topic without comparing the spelling of its operand.
    #[must_use]
    pub fn same_topic(&self, other: &Self) -> bool {
        self.repository == other.repository && self.topic == other.topic && self.paths == other.paths
    }

    #[must_use]
    pub fn into_topic(self) -> (HeardKind, Box<[Box<[u8]>]>) {
        (self.topic, self.paths)
    }
}

/// Valid lines are independent. The client refuses the first fault; the core
/// can still install the other valid lines when reconciling amended words.
#[derive(Debug)]
pub struct Hears {
    pub topics: Box<[HeardTopic]>,
    pub fault: Option<HearsFault>,
}

#[derive(Debug)]
pub struct HearsFault {
    pub line: u32,
    pub why: &'static [u8],
}

#[must_use]
pub fn read_hears(words: &[u8]) -> Hears {
    let mut topics = List::with_capacity(HEARS_LIMIT);
    let mut fault = None;
    let mut count = 0_u32;
    let mut rest = words;
    for index in 1..=words.len() {
        if rest.is_empty() {
            break;
        }
        let (line, next) = split(rest, b'\n');
        rest = next;
        if !line.starts_with(LABEL) {
            continue;
        }
        count = count.saturating_add(1);
        let why = if count > HEARS_LIMIT {
            EXCESS
        } else if let Some(raw) = line.strip_prefix(PREFIX)
            && let Ok(topic) = read_heard_topic(raw)
        {
            topics.push(topic).expect("bounded Hears lines");
            continue;
        } else {
            FORM
        };
        if fault.is_none() {
            fault = Some(HearsFault { line: u32::try_from(index).unwrap_or(u32::MAX), why });
        }
    }
    Hears { topics: topics.into_boxed(), fault }
}

/// Read the operand of `--hears`, or the part of a line following `Hears: `.
/// # Errors
/// Refuses any operand outside the named topic forms.
pub fn read_heard_topic(raw: &[u8]) -> Result<HeardTopic, &'static [u8]> {
    for &byte in raw {
        if byte.is_ascii_control() {
            return Err(FORM);
        }
    }
    if raw.starts_with(b" ") || raw.ends_with(b" ") || bytes::find(raw, b"  ").is_some() {
        return Err(FORM);
    }
    let (kind, rest) = split(raw, b' ');
    let (repository, rest) = split(rest, b' ');
    let (owner, name) = split(repository, b'/');
    if owner.is_empty() || name.is_empty() || name.contains(&b'/') || !bytes::is_utf8(raw) {
        return Err(FORM);
    }
    let (argument, mut rest) = split(rest, b' ');
    if argument.is_empty() || (kind != b"landings" && !rest.is_empty()) {
        return Err(FORM);
    }
    let mut paths = List::uncapped();
    let topic = match kind {
        b"landings" => {
            if argument.starts_with(b"/") || argument.ends_with(b"/") || bytes::find(argument, b"//").is_some() {
                return Err(FORM);
            }
            for _ in 0..rest.len() {
                if rest.is_empty() {
                    break;
                }
                let (path, next) = split(rest, b' ');
                if paths.push(Box::from(path)).is_err() {
                    return Err(FORM);
                }
                rest = next;
            }
            HeardKind::Landings { branch: Box::from(argument) }
        }
        b"ci" => HeardKind::Ci { head: read_head(argument).ok_or(FORM)? },
        b"pull" => HeardKind::Pull { number: bytes::decimal(argument).ok_or(FORM)? },
        b"participation" => HeardKind::Participation { number: bytes::decimal(argument).ok_or(FORM)? },
        _ => return Err(FORM),
    };
    Ok(HeardTopic { repository: Box::from(repository), topic, paths: paths.into_boxed(), spelling: Box::from(raw) })
}

fn read_head(raw: &[u8]) -> Option<[u8; 32]> {
    if raw.len() != 40 && raw.len() != 64 {
        return None;
    }
    let mut head = [0; 32];
    for (&[high, low], byte) in raw.as_chunks::<2>().0.iter().zip(&mut head) {
        if high.is_ascii_uppercase() || low.is_ascii_uppercase() {
            return None;
        }
        *byte = bytes::hex_value(high)?.checked_mul(16)?.checked_add(bytes::hex_value(low)?)?;
    }
    Some(head)
}

fn split(raw: &[u8], separator: u8) -> (&[u8], &[u8]) {
    let Some(at) = bytes::find(raw, &[separator]) else { return (raw, b"") };
    let (left, right) = raw.split_at_checked(at).expect("separator found in the input");
    (left, right.strip_prefix(&[separator]).expect("split at the separator"))
}

/// Write the topics in order, one whole line per topic with a final line feed.
#[must_use]
pub fn write_hears(topics: &[HeardTopic]) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    emit(&mut measure, topics).expect("bounded topic lines");
    let mut out = Writer::new(measure.written());
    emit(&mut out, topics).expect("measured topic lines");
    out.finish()
}

fn emit(out: &mut Writer, topics: &[HeardTopic]) -> Result<(), Overflow> {
    for topic in topics {
        out.put(PREFIX)?;
        out.put(&topic.spelling)?;
        out.put(b"\n")?;
    }
    Ok(())
}
