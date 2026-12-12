//! Shared TOML navigation, bounds and diagnostics (temper/docs/design/protocol/way-file.md, 2, and temper/docs/design/protocol/way-reader.md, 1).
use crate::fault::Report;
use crate::way_names::Place;
use crate::{FAULTS, FILE_BYTES, Fault, Name};
use alloc::boxed::Box;
use jig_domain_contract::recipes::is_name;
use skein_lib::{Decimal, List, Set, bytes};
use skein_toml::{Array, Document, Entry, Limit, Limits, Table, Value, ValueKind, Why};

pub(crate) const LIMITS: Limits = Limits { input_bytes: FILE_BYTES, depth: FILE_BYTES, entries: FILE_BYTES };

/// Open a format-1 repository TOML file with the shared format and syntax checks.
/// # Errors
/// Its syntax, size or format is refused at `path`.
pub fn open_toml(path: &[u8], body: &[u8]) -> Result<Document, Box<[Fault]>> {
    match File::open(body, true) {
        Ok(file) => Ok(file.doc),
        Err(faults) => Err(faults.boxed(path)),
    }
}

/// A bounded TOML file and its diagnostics in judgement order.
#[derive(Debug)]
pub struct File {
    pub(crate) doc: Document,
    pub(crate) faults: Faults,
    warnings: Faults,
}

impl File {
    /// Read the document without losing parse faults.
    /// # Errors
    /// The TOML or its format number does not read.
    pub fn open(body: &[u8], check_format: bool) -> Result<Self, Faults> {
        Self::open_bounded(body, check_format, &LIMITS)
    }

    pub(crate) fn open_bounded(body: &[u8], check_format: bool, limits: &Limits) -> Result<Self, Faults> {
        let mut faults = Faults::new();
        let doc = match skein_toml::parse(body, limits) {
            Ok(doc) => doc,
            Err(refusal) => {
                let why = match refusal.why {
                    Why::Limit(Limit::InputBytes) if limits.input_bytes != FILE_BYTES => bytes::concat(&[
                        b"past what temper reads for this work text, ",
                        Decimal::of(u64::from(limits.input_bytes)).as_bytes(),
                        b" bytes",
                    ]),
                    Why::InvalidUtf8
                    | Why::Grammar
                    | Why::KeyRedefined
                    | Why::TableRedefined
                    | Why::Range
                    | Why::Limit(_) => bytes::copy_of(toml_words(refusal.why)),
                };
                faults.add(line(refusal.line), why);
                return Err(faults);
            }
        };
        if check_format && let Some(entry) = doc.get(doc.root(), b"format") {
            match entry.value.kind {
                ValueKind::Integer(n) if n > 0 && doc.integer_radix(doc.root(), b"format") == Some(10) => {
                    if n != 1 {
                        let number = u64::try_from(n).expect("format is positive");
                        faults.add(line(entry.line), newer(Decimal::of(number).as_bytes()));
                        return Err(faults);
                    }
                }
                ValueKind::Integer(_)
                | ValueKind::String(_)
                | ValueKind::Float(_)
                | ValueKind::Boolean(_)
                | ValueKind::DateTime { .. }
                | ValueKind::Array(_)
                | ValueKind::Table(_)
                | ValueKind::ArrayOfTables(_) => {
                    faults.add(line(entry.line), bytes::copy_of(BAD_FORMAT));
                    return Err(faults);
                }
            }
        }
        Ok(Self { doc, faults, warnings: Faults::new() })
    }

    #[must_use]
    pub fn root(&self) -> Table {
        self.doc.root()
    }

    /// The faults retained so far in this file, including link faults.
    pub fn faults_mut(&mut self) -> &mut Faults {
        &mut self.faults
    }

    /// Append this file's diagnostics to the whole repository's report.
    pub fn report(self, path: &[u8], report: &mut Report) {
        self.faults.report(path, report);
        for warning in self.warnings.first.into_boxed() {
            report.warn(path, warning.line, warning.why);
        }
    }

    pub(crate) fn entry(&self, table: Table, index: u32) -> Entry {
        self.doc.entry(table, index).expect("the index is within this table")
    }

    pub(crate) fn key(&self, entry: Entry) -> &[u8] {
        self.doc.text(entry.key).expect("the key belongs to this document")
    }

    pub(crate) fn entries(&self, table: Table) -> core::ops::Range<u32> {
        0..self.doc.table_len(table).expect("the table belongs to this document")
    }

    #[must_use]
    pub fn elements(&self, array: Array) -> core::ops::Range<u32> {
        0..self.doc.array_len(array).expect("the array belongs to this document")
    }

    #[must_use]
    pub fn element(&self, array: Array, index: u32) -> Value {
        self.doc.element(array, index).expect("the index is within this array")
    }

    #[must_use]
    pub fn value(&self, table: Table, key: &[u8]) -> Option<Value> {
        Some(self.doc.get(table, key)?.value)
    }

    #[must_use]
    pub fn at(&self, table: Table, key: &[u8]) -> u32 {
        if let Some(entry) = self.doc.get(table, key) { line(entry.line) } else { 0 }
    }

    pub(crate) fn required(&mut self, table: Table, key: &[u8], at: u32) -> Option<Value> {
        if let Some(entry) = self.doc.get(table, key) {
            Some(entry.value)
        } else {
            self.faults.add(at, bytes::concat(&[b"missing key `", key, b"`"]));
            None
        }
    }

    pub(crate) fn keys(&mut self, table: Table, place: Place) {
        self.keys_except(table, place, &[]);
    }

    pub(crate) fn keys_except(&mut self, table: Table, place: Place, extra: &[&[u8]]) {
        self.check_keys(table, Some(place), extra);
    }

    pub(crate) fn later_keys(&mut self, table: Table) {
        // A second `later` receives its own fault after the unknown-key walk.
        self.check_keys(table, Some(Place::Later), &[b"later"]);
    }

    pub(crate) fn record_keys(&mut self, table: Table, allowed: &[&[u8]]) {
        self.check_keys(table, None, allowed);
    }

    fn check_keys(&mut self, table: Table, place: Option<Place>, extra: &[&[u8]]) {
        for i in self.entries(table) {
            let entry = self.entry(table, i);
            let key = self.key(entry);
            if let Some(place) = place
                && place.recognizes(key)
            {
                continue;
            }
            if !extra.contains(&key) {
                let why = unknown(key);
                self.faults.add(line(entry.line), why);
            }
        }
    }

    pub(crate) fn table(&mut self, value: Value, key: &[u8], why: &[u8]) -> Option<Table> {
        let found = as_table(value);
        if found.is_none() {
            self.bad(value, key, why);
        }
        found
    }

    #[must_use]
    pub fn table_at(&self, table: Table, key: &[u8]) -> Option<Table> {
        as_table(self.value(table, key)?)
    }

    pub(crate) fn array(&mut self, value: Value, key: &[u8], why: &[u8], tables: bool) -> Option<Array> {
        let found = as_array(value, tables);
        if found.is_none() {
            self.bad(value, key, why);
        }
        found
    }

    #[must_use]
    pub fn array_at(&self, table: Table, key: &[u8], tables: bool) -> Option<Array> {
        as_array(self.value(table, key)?, tables)
    }

    pub(crate) fn name_line(&self, table: Table, key: &[u8], name: &[u8]) -> u32 {
        if let Some(array) = self.array_at(table, key, false) {
            for i in self.elements(array) {
                let raw = self.element(array, i);
                if self.string(raw) == Some(name) {
                    return line(raw.line);
                }
            }
        }
        self.at(table, key)
    }

    pub(crate) fn bounded(
        &mut self,
        value: Value,
        key: &[u8],
        why: &[u8],
        min: u32,
        max: u32,
        tables: bool,
    ) -> Option<Array> {
        let array = self.array(value, key, why, tables)?;
        if !(min..=max).contains(&self.elements(array).end) {
            self.bad(value, key, why);
            return None;
        }
        Some(array)
    }

    #[must_use]
    pub fn string(&self, value: Value) -> Option<&[u8]> {
        match value.kind {
            ValueKind::String(text) => self.doc.text(text),
            ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::Boolean(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Table(_)
            | ValueKind::Array(_)
            | ValueKind::ArrayOfTables(_) => None,
        }
    }

    pub(crate) fn boolean(&mut self, table: Table, key: &[u8]) -> Option<bool> {
        let value = self.value(table, key)?;
        match value.kind {
            ValueKind::Boolean(found) => Some(found),
            ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::String(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Table(_)
            | ValueKind::Array(_)
            | ValueKind::ArrayOfTables(_) => {
                self.bad(value, key, b"a boolean");
                None
            }
        }
    }

    pub(crate) fn whole(&mut self, value: Value, key: &[u8], min: u32, max: u32, why: &[u8]) -> Option<u32> {
        if let ValueKind::Integer(number) = value.kind
            && let Ok(number) = u32::try_from(number)
            && (min..=max).contains(&number)
        {
            return Some(number);
        }
        self.bad(value, key, why);
        None
    }

    pub(crate) fn name(&mut self, value: Value, key: &[u8], why: &[u8]) -> Option<Name> {
        let Some(name) = self.string(value) else {
            self.bad(value, key, why);
            return None;
        };
        if is_name(name) {
            Some(bytes::copy_of(name))
        } else {
            let why = name_words(name);
            self.faults.add(line(value.line), why);
            None
        }
    }

    pub(crate) fn names(&mut self, value: Value, key: &[u8], why: &[u8], min: u32, max: u32) -> Option<Box<[Name]>> {
        let array = self.bounded(value, key, why, min, max, false)?;
        let count = self.elements(array).end;
        let mut names = List::with_capacity(count);
        let mut seen = Set::with_capacity(count);
        for index in self.elements(array) {
            let element = self.element(array, index);
            let Some(name) = self.name(element, key, why) else { continue };
            if seen.insert(name.clone()).expect("a slot per name") {
                names.push(name).expect("a slot per name");
            } else {
                repeated(&mut self.faults, line(element.line), key, &name);
            }
        }
        Some(names.into_boxed())
    }

    pub(crate) fn text(&mut self, value: Value, key: &[u8], max: usize, why: &[u8]) -> Option<Box<[u8]>> {
        if let Some(raw) = self.string(value)
            && (1..=max).contains(&raw.len())
            && control_free(raw)
        {
            return Some(bytes::copy_of(raw));
        }
        self.bad(value, key, why);
        None
    }

    pub(crate) fn retired_questions(&mut self, value: Value, at: u32) {
        if self.string(value) == Some(b"up") {
            self.warnings.add(at, member(b"questions", b"questions always go up; read and ignored"));
        } else {
            self.faults.add(at, member(b"questions", b"questions always go up"));
        }
    }

    pub(crate) fn bad(&mut self, value: Value, key: &[u8], why: &[u8]) {
        self.faults.add(line(value.line), member(key, why));
    }
}

#[must_use]
pub fn as_table(value: Value) -> Option<Table> {
    match value.kind {
        ValueKind::Table(table) => Some(table),
        ValueKind::ArrayOfTables(_)
        | ValueKind::Array(_)
        | ValueKind::Boolean(_)
        | ValueKind::String(_)
        | ValueKind::DateTime { .. }
        | ValueKind::Float(_)
        | ValueKind::Integer(_) => None,
    }
}

fn as_array(value: Value, tables: bool) -> Option<Array> {
    match value.kind {
        ValueKind::Array(array) => Some(array),
        ValueKind::ArrayOfTables(array) if tables => Some(array),
        ValueKind::ArrayOfTables(_)
        | ValueKind::Table(_)
        | ValueKind::Boolean(_)
        | ValueKind::String(_)
        | ValueKind::DateTime { .. }
        | ValueKind::Float(_)
        | ValueKind::Integer(_) => None,
    }
}

#[expect(clippy::disallowed_methods, reason = "the TOML schema forbids all Unicode control characters")]
pub(crate) fn control_free(text: &[u8]) -> bool {
    let text = core::str::from_utf8(text).expect("the reader has checked UTF-8");
    for character in text.chars() {
        if character.is_control() {
            return false;
        }
    }
    true
}

#[must_use]
pub fn line(line: u64) -> u32 {
    u32::try_from(line).expect("a bounded TOML file's line fits a u32")
}

pub(crate) fn member(key: &[u8], why: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b"`", key, b"`: ", why])
}

pub(crate) fn unknown(key: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b"unknown key `", key, b"`"])
}

pub(crate) fn repeated(faults: &mut Faults, line: u32, key: &[u8], name: &[u8]) {
    faults.add(line, bytes::concat(&[b"`", key, b"` names `", name, b"` twice"]));
}

fn toml_words(why: Why) -> &'static [u8] {
    match why {
        Why::InvalidUtf8 => b"not UTF-8",
        Why::Grammar => b"does not parse as TOML",
        Why::KeyRedefined => b"a TOML key is defined twice",
        Why::TableRedefined => b"a TOML table is defined twice",
        Why::Range => b"a TOML value is outside its range",
        Why::Limit(Limit::InputBytes) => b"past what temper reads, 65,536 bytes",
        Why::Limit(Limit::Depth) => b"past what temper reads: TOML nesting depth",
        Why::Limit(Limit::Entries) => b"past what temper reads: TOML entries",
    }
}

#[derive(Debug)]
struct LineFault {
    line: u32,
    why: Box<[u8]>,
}

// Keep the earliest lines of each phase, but never reorder across phases.
#[derive(Debug)]
pub struct Faults {
    first: List<LineFault>,
    more: u32,
    phase: u32,
}

impl Faults {
    fn new() -> Self {
        Self { first: List::with_capacity(FAULTS), more: 0, phase: 0 }
    }

    pub(crate) fn count(&self) -> u32 {
        self.first.len().saturating_add(self.more)
    }

    pub fn next_phase(&mut self) {
        self.phase = self.first.len();
    }

    pub fn add(&mut self, line: u32, why: Box<[u8]>) {
        let mut fault = LineFault { line, why };
        for index in self.phase..self.first.len() {
            let current = self.first.get_mut(index).expect("the index is in the list");
            if fault.line < current.line {
                core::mem::swap(current, &mut fault);
            }
        }
        if self.first.push(fault).is_err() {
            self.more = self.more.saturating_add(1);
        }
    }

    pub(crate) fn boxed(self, path: &[u8]) -> Box<[Fault]> {
        let mut faults = List::with_capacity(self.first.len());
        for fault in self.first.into_boxed() {
            faults
                .push(Fault { path: bytes::copy_of(path), line: fault.line, why: fault.why })
                .expect("faults counted");
        }
        faults.into_boxed()
    }

    pub fn report(self, path: &[u8], report: &mut Report) {
        for fault in self.first.into_boxed() {
            report.add(path, fault.line, fault.why);
        }
        report.more = report.more.saturating_add(self.more);
    }
}

/// Why a file or member name was refused.
#[must_use]
pub fn name_words(name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b"`", name, b"` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"])
}

const BAD_FORMAT: &[u8] = b"format: a whole number from 1";

fn newer(written: &[u8]) -> Box<[u8]> {
    bytes::concat(&[
        b"format ",
        written,
        b"; this ",
        b"temper-engine",
        b" reads format 1: upgrade it, or write the file at format 1",
    ])
}
