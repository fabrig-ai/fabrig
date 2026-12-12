//! Standing roles' grant lines (temper/docs/design/protocol/way-reader.md, 1.2).

use crate::way_names::{GrantLine, Name as SchemaName, Place};
use crate::{Fault, Name, way_toml::name_words};
use alloc::boxed::Box;
use jig_domain_contract::recipes::is_name;
use skein_lib::{List, Overflow, Writer, bytes};

const WAYS: &[u8] = GrantLine::Ways.name();
const SET: &[u8] = GrantLine::Set.name();
const TIGHTEN: &[u8] = GrantLine::Tighten.name();
pub const GRANT_WAYS_LIMIT: u32 = 16;
pub const GRANT_VALUES_LIMIT: u32 = 8;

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

#[derive(Clone, Copy)]
enum Source {
    Words,
    Role,
}

impl Source {
    const fn label(self, line: GrantLine) -> &'static [u8] {
        match self {
            Self::Words => line.name(),
            Self::Role => match line {
                GrantLine::Ways => b"ways",
                GrantLine::Set => b"may_set",
                GrantLine::Tighten => b"may_tighten",
            },
        }
    }
}

struct Reading {
    source: Source,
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
    // Every reported fault takes at least one byte of the words, even an empty entry.
    let mut reading =
        Reading::new(Source::Words, GrantLine::has_ways(words), u32::try_from(words.len()).unwrap_or(u32::MAX));
    let mut rest = words;
    for at in 1..=words.len() {
        if rest.is_empty() {
            break;
        }
        let (line, next) = split(rest, b'\n');
        rest = next;
        reading.line(u32::try_from(at).unwrap_or(u32::MAX), line);
    }
    reading.finish()
}

/// The same grant rules, for a role file's arrays. Each present array carries its key's line.
/// # Errors
/// Refuses an array's size, names or combination of values, at their key lines and with no file path.
pub fn read_role_grant(
    ways: Option<(&[Name], u32)>,
    may_set: Option<(&[Name], u32)>,
    may_tighten: Option<(&[Name], u32)>,
) -> Result<ReadGrant, Box<[Fault]>> {
    // At most one fault for a way and two for a value (prohibited and duplicate).
    let mut reading = Reading::new(
        Source::Role,
        ways.is_some(),
        GRANT_WAYS_LIMIT.saturating_add(GRANT_VALUES_LIMIT.saturating_mul(4)),
    );
    if let Some((names, line)) = ways {
        if names.is_empty() || u32::try_from(names.len()).unwrap_or(u32::MAX) > GRANT_WAYS_LIMIT {
            reading.ways_count(line);
        } else {
            let mut ways = List::with_capacity(GRANT_WAYS_LIMIT);
            for name in names {
                reading.way_name(line, name, &mut ways);
            }
            reading.ways = Some(ways.into_boxed());
        }
    }
    for (field, tighten) in [(may_set, false), (may_tighten, true)] {
        if let Some((names, line)) = field
            && reading.has_ways_at(line, tighten)
        {
            if names.is_empty() || u32::try_from(names.len()).unwrap_or(u32::MAX) > GRANT_VALUES_LIMIT {
                reading.may_count(line, tighten);
                continue;
            }
            for name in names {
                reading.value(line, name, tighten);
            }
        }
    }
    reading.finish()
}

impl Reading {
    fn new(source: Source, has_ways: bool, faults: u32) -> Self {
        Self {
            source,
            has_ways,
            ways: None,
            saw_set: false,
            saw_tighten: false,
            values: List::with_capacity(GRANT_VALUES_LIMIT),
            warnings: List::with_capacity(1),
            faults: List::with_capacity(faults),
        }
    }

    fn finish(self) -> Result<ReadGrant, Box<[Fault]>> {
        if !self.faults.is_empty() {
            return Err(self.faults.into_boxed());
        }
        let Some(ways) = self.ways else {
            return Ok(ReadGrant { grant: None, warnings: Box::default() });
        };
        let mut values = List::with_capacity(self.values.len());
        for tighten in [false, true] {
            for granted in &self.values {
                if granted.tighten == tighten {
                    values.push(*granted).expect("each read value is ordered once");
                }
            }
        }
        Ok(ReadGrant { grant: Some(Grant { ways, values: values.into_boxed() }), warnings: self.warnings.into_boxed() })
    }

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
        let Some(count) = entries(raw, GRANT_WAYS_LIMIT) else {
            self.ways_count(at);
            return Box::default();
        };
        let mut ways: List<Name> = List::with_capacity(count);
        for _ in 0..count {
            let (entry, next) = split(raw, b',');
            raw = next;
            self.way_name(at, entry.trim_ascii(), &mut ways);
        }
        ways.into_boxed()
    }

    fn ways_count(&mut self, at: u32) {
        let label = self.source.label(GrantLine::Ways);
        self.fault(at, bytes::concat(&[b"`", label, b"`: 1 to 16 ways"]));
    }

    fn way_name(&mut self, at: u32, name: &[u8], ways: &mut List<Name>) {
        let label = self.source.label(GrantLine::Ways);
        if !is_name(name) {
            let why = name_words(name);
            match self.source {
                Source::Words => self.fault(at, why),
                Source::Role => self.fault(at, bytes::concat(&[b"`", label, b"`: ", &why])),
            }
        } else if contains_name(ways.as_slice(), name) {
            self.fault(at, names_twice(label, name));
        } else {
            ways.push(bytes::copy_of(name)).expect("room for every way entry");
        }
    }

    fn has_ways_at(&mut self, at: u32, tighten: bool) -> bool {
        if self.has_ways {
            return true;
        }
        let label = self.label(tighten);
        let why: &[u8] = match self.source {
            Source::Words => b"` needs a `Ways:` line",
            Source::Role => b"` without `ways`: a role sets values only in the ways it may start",
        };
        self.fault(at, bytes::concat(&[b"`", label, why]));
        false
    }

    fn may_count(&mut self, at: u32, tighten: bool) {
        self.fault(at, bytes::concat(&[b"`", self.label(tighten), b"`: 1 to 8 values"]));
    }

    const fn label(&self, tighten: bool) -> &'static [u8] {
        self.source.label(if tighten { GrantLine::Tighten } else { GrantLine::Set })
    }

    fn only_set(&mut self, at: u32, name: &[u8]) {
        self.fault(
            at,
            bytes::concat(&[
                b"`",
                self.label(true),
                b"` names `",
                name,
                b"`, which only `",
                self.label(false),
                b"` gives",
            ]),
        );
    }

    fn may(&mut self, at: u32, mut raw: &[u8], repeated: bool, tighten: bool) {
        let label = self.label(tighten);
        if repeated {
            self.fault(at, bytes::concat(&[b"`", label, b"` is written twice"]));
        }
        if !self.has_ways_at(at, tighten) || repeated {
            return;
        }
        let Some(count) = entries(raw, GRANT_VALUES_LIMIT) else {
            self.may_count(at, tighten);
            return;
        };
        for _ in 0..count {
            let (entry, next) = split(raw, b',');
            raw = next;
            self.value(at, entry.trim_ascii(), tighten);
        }
    }

    fn value(&mut self, at: u32, name: &[u8], tighten: bool) {
        let label = self.label(tighten);
        if name == b"questions" {
            self.questions(at, tighten);
            return;
        }
        let Some(value) = GrantValue::read(name) else {
            self.fault(at, bytes::concat(&[b"`", label, b"` names unknown value `", name, b"`"]));
            return;
        };
        if tighten && !value.can_tighten() {
            self.only_set(at, name);
        }
        if let Some(prior) = gives(self.values.as_slice(), value) {
            let why = if prior == tighten {
                names_twice(label, name)
            } else {
                bytes::concat(&[b"`", label, b"` names `", name, b"`, which `", self.label(prior), b"` already names"])
            };
            self.fault(at, why);
        } else {
            self.values.push(GrantedValue { value, tighten }).expect("room for every distinct grant value");
        }
    }

    fn questions(&mut self, line: u32, tighten: bool) {
        if tighten {
            self.only_set(line, b"questions");
        } else if self.warnings.is_empty() {
            self.warnings
                .push(Fault {
                    path: Box::default(),
                    line,
                    why: b"`questions`: questions always go up; read and ignored".as_slice().into(),
                })
                .expect("one obsolete question grant warning");
        } else {
            self.fault(line, names_twice(self.label(false), b"questions"));
        }
    }

    fn fault(&mut self, line: u32, why: Box<[u8]>) {
        self.faults.push(Fault { path: Box::default(), line, why }).expect("fault count was bounded for the source");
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
