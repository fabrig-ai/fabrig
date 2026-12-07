//! Format 1 of a project's `.temper/landing.toml`
//! (temper/docs/design/protocol/landing-file.md, 2–7).
use crate::{FILE_BYTES, Fault};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Map, bytes};
use skein_toml::{Array, Document, Entry, Table, TableKind, Value, ValueKind};
use temper_engine_domain_forge_vocabulary::settings::{LandingRule, ProjectLanding};
use temper_protocol_ways::judgement::{as_table, line, open_toml};

mod checks;
mod project;
mod rules;
pub use checks::landing_file_checks;

pub const LANDING_TOML: &[u8] = b".temper/landing.toml";
const TOML_INTEGER_MAX: u64 = 9_223_372_036_854_775_807;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandingFile {
    /// No entries means the file omitted `rules`; its caller lays the stock rule.
    pub rules: Box<[FileRule]>,
    pub landing: ProjectLanding,
    pub lines: LandingLines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRule {
    /// Line of the rule's table, from 1.
    pub line: u32,
    pub rule: LandingRule,
}

/// Source lines for the landing keys checked against other facts. Zero means absent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandingLines {
    pub batch: u32,
    pub flakes: u32,
    pub repairs: u32,
}

impl LandingLines {
    const ABSENT: Self = Self { batch: 0, flakes: 0, repairs: 0 };
}

/// Read the project's explicit rules and its landing, with absent members at their defaults.
/// # Errors
/// Form and format faults at `LANDING_TOML`, in line order.
pub fn read_landing_file(bytes: &[u8]) -> Result<LandingFile, Box<[Fault]>> {
    let doc = open_toml(LANDING_TOML, bytes)?;
    let root = doc.root();
    let mut reader = Reader { doc, faults: Faults::new() };
    reader.keys(root, &[b"format", b"rules", b"landing"], &[]);
    let rules = reader.rules(root);
    let (landing, lines) = reader.project(root);
    if reader.faults.0.is_empty() { Ok(LandingFile { rules, landing, lines }) } else { Err(reader.faults.finish()) }
}

type Forbidden = (&'static [u8], &'static [u8]);

struct Reader {
    doc: Document,
    faults: Faults,
}

impl Reader {
    fn keys(&mut self, table: Table, allowed: &[&[u8]], forbidden: &[Forbidden]) {
        for index in 0..self.doc.table_len(table).expect("the table came from this document") {
            let entry = self.doc.entry(table, index).expect("the entry is in the table");
            let key = self.doc.text(entry.key).expect("the key came from this document");
            if allowed.contains(&key) {
                continue;
            }
            let mut why = None;
            for &(name, refusal) in forbidden {
                if key == name {
                    why = Some(refusal);
                    break;
                }
            }
            let words = match why {
                Some(words) => bytes::copy_of(words),
                None => bytes::concat(&[b"unknown key `", key, b"`"]),
            };
            self.faults.add(line(entry.line), words);
        }
    }

    fn required(&mut self, table: Table, key: &[u8], header: &[u8], at: u32) -> Option<Entry> {
        let found = self.doc.get(table, key);
        if found.is_none() {
            self.faults.add(at, bytes::concat(&[b"`", header, b"` has no `", key, b"`"]));
        }
        found
    }

    fn key_line(&self, table: Table, key: &[u8]) -> u32 {
        match self.doc.get(table, key) {
            Some(entry) => line(entry.line),
            None => 0,
        }
    }

    fn len(&self, array: Array) -> u32 {
        self.doc.array_len(array).expect("the array came from this document")
    }

    fn element(&self, array: Array, index: u32) -> Value {
        self.doc.element(array, index).expect("the element is in the array")
    }

    fn inline(&mut self, value: Value, at: u32, key: &[u8], why: &[u8]) -> Option<Table> {
        if let Some(table) = as_table(value)
            && self.doc.table_kind(table) == Some(TableKind::Inline)
        {
            return Some(table);
        }
        self.faults.field(at, key, why);
        None
    }

    fn array(&mut self, entry: Entry, key: &[u8], why: &[u8]) -> Option<Array> {
        match entry.value.kind {
            ValueKind::Array(array) => Some(array),
            ValueKind::ArrayOfTables(_)
            | ValueKind::Table(_)
            | ValueKind::String(_)
            | ValueKind::Boolean(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => {
                self.faults.field(line(entry.line), key, why);
                None
            }
        }
    }

    fn boolean(&mut self, entry: Option<Entry>, key: &[u8]) -> Option<bool> {
        let entry = entry?;
        match entry.value.kind {
            ValueKind::Boolean(value) => Some(value),
            ValueKind::ArrayOfTables(_)
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::String(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => {
                self.faults.field(line(entry.line), key, b"true or false");
                None
            }
        }
    }

    fn text(&self, value: Value) -> Option<&[u8]> {
        match value.kind {
            ValueKind::String(text) => self.doc.text(text),
            ValueKind::ArrayOfTables(_)
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::Boolean(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => None,
        }
    }

    fn whole(&mut self, entry: Option<Entry>, key: &[u8], least: u64, most: u64) -> Option<u64> {
        let entry = entry?;
        match entry.value.kind {
            ValueKind::Integer(value) => {
                if let Ok(value) = u64::try_from(value)
                    && (least..=most).contains(&value)
                {
                    return Some(value);
                }
            }
            ValueKind::ArrayOfTables(_)
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::String(_)
            | ValueKind::Boolean(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => {}
        }
        let low = Decimal::of(least);
        let high = Decimal::of(most);
        let words = if most == TOML_INTEGER_MAX {
            bytes::concat(&[b"a whole number from ", low.as_bytes()])
        } else {
            bytes::concat(&[b"a whole number from ", low.as_bytes(), b" to ", high.as_bytes()])
        };
        self.faults.field(line(entry.line), key, &words);
        None
    }
}

struct Faults(Map<(u32, u32), Box<[u8]>>);

impl Faults {
    fn new() -> Self {
        // Every table has at most four required keys; all tables and values
        // that can contribute faults are bounded by the bytes in the file.
        Self(Map::with_capacity(FILE_BYTES.saturating_mul(4)))
    }

    fn add(&mut self, at: u32, why: Box<[u8]>) {
        let _previous = self.0.insert((at, self.0.len()), why).expect("the file bounds its faults");
    }

    fn field(&mut self, at: u32, key: &[u8], why: &[u8]) {
        self.add(at, bytes::concat(&[b"`", key, b"`: ", why]));
    }

    fn finish(self) -> Box<[Fault]> {
        let mut faults = List::with_capacity(self.0.len());
        for ((line, _), why) in &self.0 {
            faults.push(Fault { path: LANDING_TOML.into(), line: *line, why: why.clone() }).expect("faults counted");
        }
        faults.into_boxed()
    }
}
