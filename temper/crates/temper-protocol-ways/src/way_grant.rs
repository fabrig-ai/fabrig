//! Standing roles' grant lines (temper/docs/design/protocol/way-file.md, 7.2).

use crate::way_names::{GrantLine, Name as SchemaName, Place};
use crate::{Fault, Name, way_toml::name_words};
use alloc::boxed::Box;
use jig_domain_contract::recipes::is_name;
use skein_lib::{List, Overflow, Writer, bytes};

const WAYS: &[u8] = GrantLine::Ways.name();
const SET: &[u8] = GrantLine::Set.name();
const TIGHTEN: &[u8] = GrantLine::Tighten.name();
const MAX_WAYS: u32 = 16;
const MAX_VALUES: u32 = 8;

/// A role's ways in written order, and its values in `May set:` order then `May tighten:` order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub ways: Box<[Name]>,
    pub values: Box<[GrantedValue]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrantedValue {
    pub value: GrantValue,
    pub tighten: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantValue {
    Ci,
    UpToDate,
    Approvals,
    Llm,
    Producer,
    Priority,
    Deadline,
}

impl Grant {
    /// Whether the granted value may only be tightened, or `None` if not granted.
    #[must_use]
    pub fn gives(&self, value: GrantValue) -> Option<bool> {
        gives(&self.values, value)
    }
}

impl GrantValue {
    fn read(name: &[u8]) -> Option<Self> {
        match Place::GrantValue.named(name) {
            Some(SchemaName::GrantValue(value)) => Some(value),
            Some(SchemaName::Key(_) | SchemaName::Kind(_) | SchemaName::GrantLine(_)) => {
                unreachable!("grant value rows name grant values");
            }
            None => None,
        }
    }

    pub(crate) const fn name(self) -> &'static [u8] {
        match self {
            Self::Ci => b"ci",
            Self::UpToDate => b"up_to_date",
            Self::Approvals => b"approvals",
            Self::Llm => b"llm",
            Self::Producer => b"producer",
            Self::Priority => b"priority",
            Self::Deadline => b"deadline",
        }
    }

    pub(crate) const fn can_tighten(self) -> bool {
        match self {
            Self::Ci | Self::UpToDate | Self::Approvals => true,
            Self::Llm | Self::Producer | Self::Priority | Self::Deadline => false,
        }
    }
}

fn gives(values: &[GrantedValue], value: GrantValue) -> Option<bool> {
    for granted in values {
        if granted.value == value {
            return Some(granted.tighten);
        }
    }
    None
}

struct Reading {
    has_ways: bool,
    ways: Option<Box<[Name]>>,
    saw_set: bool,
    saw_tighten: bool,
    values: List<GrantedValue>,
    faults: List<Fault>,
    warnings: List<Fault>,
}

/// Read grant lines from a standing role's words, wherever they stand.
///
/// # Errors
/// Malformed grants return faults in line order, with no file path.
pub fn read_grant(words: &[u8]) -> Result<Option<Grant>, Box<[Fault]>> {
    Ok(read_grant_with_warnings(words)?.grant)
}

/// A valid read, with warnings for obsolete values that gave no grant.
#[derive(Debug, PartialEq, Eq)]
pub struct ReadGrant {
    pub grant: Option<Grant>,
    pub warnings: Box<[Fault]>,
}

/// Read grant lines and retain their warnings, in the same form as faults.
///
/// # Errors
/// Malformed grants return faults in line order, with no file path.
pub fn read_grant_with_warnings(words: &[u8]) -> Result<ReadGrant, Box<[Fault]>> {
    let mut reading = Reading {
        has_ways: GrantLine::has_ways(words),
        ways: None,
        saw_set: false,
        saw_tighten: false,
        values: List::with_capacity(MAX_VALUES),
        warnings: List::with_capacity(1),
        // Every reported fault takes at least one byte of the words (even an
        // empty entry takes a comma or a prefix).
        faults: List::with_capacity(u32::try_from(words.len()).unwrap_or(u32::MAX)),
    };
    let mut rest = words;
    for at in 1..=words.len() {
        if rest.is_empty() {
            break;
        }
        let (line, next) = split(rest, b'\n');
        rest = next;
        reading.line(u32::try_from(at).unwrap_or(u32::MAX), line);
    }
    if !reading.faults.is_empty() {
        return Err(reading.faults.into_boxed());
    }
    let Some(ways) = reading.ways else {
        return Ok(ReadGrant { grant: None, warnings: Box::default() });
    };
    let mut values = List::with_capacity(reading.values.len());
    for tighten in [false, true] {
        for granted in &reading.values {
            if granted.tighten == tighten {
                values.push(*granted).expect("each read value is ordered once");
            }
        }
    }
    Ok(ReadGrant { grant: Some(Grant { ways, values: values.into_boxed() }), warnings: reading.warnings.into_boxed() })
}

impl Reading {
    fn line(&mut self, at: u32, text: &[u8]) {
        match GrantLine::prefix(text) {
            Some((GrantLine::Ways, raw)) => {
                if self.ways.is_some() {
                    self.fault(at, bytes::copy_of(b"`Ways:` is written twice"));
                } else {
                    let ways = self.read_ways(at, raw);
                    self.ways = Some(ways);
                }
            }
            Some((GrantLine::Set, raw)) => {
                let repeated = self.saw_set;
                self.saw_set = true;
                self.may(at, raw, repeated, false);
            }
            Some((GrantLine::Tighten, raw)) => {
                let repeated = self.saw_tighten;
                self.saw_tighten = true;
                self.may(at, raw, repeated, true);
            }
            None => {}
        }
    }

    fn read_ways(&mut self, at: u32, mut raw: &[u8]) -> Box<[Name]> {
        let Some(count) = entries(raw, MAX_WAYS) else {
            self.fault(at, bytes::copy_of(b"`Ways:`: 1 to 16 ways"));
            return Box::default();
        };
        let mut ways: List<Name> = List::with_capacity(count);
        for _ in 0..count {
            let (entry, next) = split(raw, b',');
            raw = next;
            let name = entry.trim_ascii();
            if !is_name(name) {
                self.fault(at, name_words(name));
            } else if contains_name(ways.as_slice(), name) {
                self.fault(at, names_twice(WAYS, name));
            } else {
                ways.push(bytes::copy_of(name)).expect("room for every way entry");
            }
        }
        ways.into_boxed()
    }

    fn may(&mut self, at: u32, mut raw: &[u8], repeated: bool, tighten: bool) {
        let label = may_label(tighten);
        if repeated {
            self.fault(at, bytes::concat(&[b"`", label, b"` is written twice"]));
        }
        if !self.has_ways {
            self.fault(at, bytes::concat(&[b"`", label, b"` needs a `Ways:` line"]));
        }
        if repeated || !self.has_ways {
            return;
        }
        let Some(count) = entries(raw, MAX_VALUES) else {
            self.fault(at, bytes::concat(&[b"`", label, b"`: 1 to 8 values"]));
            return;
        };
        for _ in 0..count {
            let (entry, next) = split(raw, b',');
            raw = next;
            self.value(at, entry.trim_ascii(), tighten);
        }
    }

    fn value(&mut self, at: u32, name: &[u8], tighten: bool) {
        let label = may_label(tighten);
        if name == b"questions" {
            self.questions(at, tighten);
            return;
        }
        let Some(value) = GrantValue::read(name) else {
            self.fault(at, bytes::concat(&[b"`", label, b"` names unknown value `", name, b"`"]));
            return;
        };
        if tighten && !value.can_tighten() {
            self.fault(at, bytes::concat(&[b"`May tighten:` names `", name, b"`, which only `May set:` gives"]));
        }
        if let Some(prior) = gives(self.values.as_slice(), value) {
            let why = if prior == tighten {
                names_twice(label, name)
            } else {
                bytes::concat(&[b"`", label, b"` names `", name, b"`, which `", may_label(prior), b"` already names"])
            };
            self.fault(at, why);
        } else {
            self.values.push(GrantedValue { value, tighten }).expect("room for every distinct grant value");
        }
    }

    fn questions(&mut self, line: u32, tighten: bool) {
        if tighten {
            self.fault(line, bytes::copy_of(b"`May tighten:` names `questions`, which only `May set:` gives"));
        } else if self.warnings.is_empty() {
            self.warnings
                .push(Fault {
                    path: Box::default(),
                    line,
                    why: b"`questions`: questions always go up; read and ignored".as_slice().into(),
                })
                .expect("one obsolete question grant warning");
        } else {
            self.fault(line, names_twice(SET, b"questions"));
        }
    }

    fn fault(&mut self, line: u32, why: Box<[u8]>) {
        self.faults.push(Fault { path: Box::default(), line, why }).expect("fault count is bounded by words bytes");
    }
}

fn entries(raw: &[u8], max: u32) -> Option<u32> {
    let commas = bytes::count(raw, b",", max);
    if commas == max || raw.trim_ascii().is_empty() {
        return None;
    }
    commas.checked_add(1)
}

fn split(raw: &[u8], separator: u8) -> (&[u8], &[u8]) {
    let Some(at) = bytes::find(raw, &[separator]) else { return (raw, b"") };
    let (entry, rest) = raw.split_at_checked(at).expect("the separator was found in these bytes");
    let (_, rest) = rest.split_first().expect("the separator starts the remainder");
    (entry, rest)
}

fn contains_name(ways: &[Name], name: &[u8]) -> bool {
    for way in ways {
        if way.as_ref() == name {
            return true;
        }
    }
    false
}

fn names_twice(label: &[u8], name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b"`", label, b"` names `", name, b"` twice"])
}

const fn may_label(tighten: bool) -> &'static [u8] {
    if tighten { TIGHTEN } else { SET }
}

/// Write the lines of a valid grant alone. The caller supplies the preceding blank line.
#[must_use]
pub fn write_grant(grant: &Grant) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    emit(&mut measure, grant).expect("the grant lines fit in memory");
    let mut out = Writer::new(measure.written());
    emit(&mut out, grant).expect("the grant lines were measured");
    out.finish()
}

fn emit(out: &mut Writer, grant: &Grant) -> Result<(), Overflow> {
    let mut first = true;
    for way in &grant.ways {
        emit_entry(out, WAYS, way, &mut first)?;
    }
    out.put(b"\n")?;
    for tighten in [false, true] {
        let mut first = true;
        for granted in &grant.values {
            if granted.tighten == tighten {
                emit_entry(out, may_label(tighten), granted.value.name(), &mut first)?;
            }
        }
        if !first {
            out.put(b"\n")?;
        }
    }
    Ok(())
}

fn emit_entry(out: &mut Writer, label: &[u8], entry: &[u8], first: &mut bool) -> Result<(), Overflow> {
    if *first {
        out.put(label)?;
        out.put(b" ")?;
        *first = false;
    } else {
        out.put(b", ")?;
    }
    out.put(entry)
}
