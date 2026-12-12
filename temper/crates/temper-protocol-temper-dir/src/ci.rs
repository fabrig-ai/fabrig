//! Format 1 of `.temper/ci.toml` (temper/docs/design/protocol/ci-file.md, 2–4 and 6).
use crate::{FILE_BYTES, Fault};
use alloc::boxed::Box;
use skein_lib::{List, Map, bytes};
use skein_toml::{Array, Document, Table, Value, ValueKind};
use temper_protocol_ways::judgement::{as_table, line, open_toml};

pub(crate) mod tree;
pub use tree::Workflows;

pub const CI_TOML: &[u8] = b".temper/ci.toml";

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CiFile {
    pub gates: Box<[CiGate]>,
    pub tiers: Box<[CiTier]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CiGate {
    /// The line of its `[[gates]]` header, from 1; 0 where written out.
    pub line: u32,
    pub name: Box<[u8]>,
    pub workflow: Box<[u8]>,
    pub ignored: Box<[Box<[u8]>]>,
    pub blocking: bool,
    pub base: bool,
    pub report: Option<CiReport>,
    pub gate_retries: Option<u8>,
    pub gate_timeout_ms: Option<u64>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CiReport {
    pub artifact: Box<[u8]>,
    pub format: CiFormat,
    pub fuzzy: Option<Box<[u8]>>,
    pub matched: Option<Box<[u8]>>,
    pub rest: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CiFormat {
    Junit,
    Lines,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CiTier {
    /// The line of its `[[tiers]]` header, from 1; 0 where written out.
    pub line: u32,
    pub name: Box<[u8]>,
    pub workflow: Box<[u8]>,
    pub ignored: Box<[Box<[u8]>]>,
    pub artifact: Box<[u8]>,
    pub format: CiFormat,
    pub results: Option<Box<[u8]>>,
    pub branch: CiBranch,
    /// 0 is none.
    pub span_ms: u64,
    pub description: Option<Box<[u8]>>,
    pub tier_retries: Option<u8>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CiBranch {
    Landing,
    Goals,
    Named(Box<[u8]>),
}

/// Read the form and format alone, without the forge's settings and tree checks.
/// # Errors
/// Faults at `CI_TOML`, in line order.
pub fn read_ci(bytes: &[u8]) -> Result<CiFile, Box<[Fault]>> {
    let doc = open_toml(CI_TOML, bytes)?;
    let root = doc.root();
    // Each entry or row can contribute at most four faults. There cannot be
    // more entries or rows than bytes in the input.
    let mut reader = Reader { doc, faults: Map::with_capacity(FILE_BYTES.saturating_mul(4)) };
    reader.keys(root, &[b"format", b"gates", b"tiers"]);
    let gates = reader.gates(root);
    let tiers = reader.tiers(root);
    if reader.faults.is_empty() {
        return Ok(CiFile { gates, tiers });
    }
    let mut faults = List::with_capacity(reader.faults.len());
    for ((line, _), why) in &reader.faults {
        faults.push(Fault { path: bytes::copy_of(CI_TOML), line: *line, why: why.clone() }).expect("faults counted");
    }
    Err(faults.into_boxed())
}

struct Reader {
    doc: Document,
    faults: Map<(u32, u32), Box<[u8]>>,
}

impl Reader {
    fn gates(&mut self, root: Table) -> Box<[CiGate]> {
        let Some(array) = self.rows(root, b"gates") else { return Box::default() };
        let len = self.array_len(array);
        let mut gates = List::with_capacity(len);
        for index in 0..len {
            if let Some(gate) = self.gate(self.element(array, index)) {
                gates.push(gate).expect("one slot per gate");
            }
        }
        gates.into_boxed()
    }

    fn tiers(&mut self, root: Table) -> Box<[CiTier]> {
        let Some(array) = self.rows(root, b"tiers") else { return Box::default() };
        let len = self.array_len(array);
        let mut tiers = List::with_capacity(len);
        for index in 0..len {
            if let Some(tier) = self.tier(self.element(array, index)) {
                tiers.push(tier).expect("one slot per tier");
            }
        }
        tiers.into_boxed()
    }

    fn gate(&mut self, value: Value) -> Option<CiGate> {
        let table = self.table(value, b"gates", b"an array of tables")?;
        let at = line(value.line);
        self.keys(
            table,
            &[b"name", b"workflow", b"blocking", b"ignored", b"base", b"report", b"gate_retries", b"gate_timeout_ms"],
        );
        let header = b"[[gates]]";
        let name = self.required(table, b"name", header, at);
        let name = self.text(name, b"name");
        let workflow = self.required(table, b"workflow", header, at);
        let workflow = self.text(workflow, b"workflow");
        let blocking = self.required(table, b"blocking", header, at);
        let blocking = self.boolean(blocking, b"blocking");
        let ignored = self.ignored(table);
        let base = self.boolean(self.value(table, b"base"), b"base").unwrap_or(false);
        let report = match self.value(table, b"report") {
            Some(report) => self.report(report),
            None => None,
        };
        let gate_retries = self.retries(table, b"gate_retries");
        let gate_timeout_ms = self.whole(table, b"gate_timeout_ms", u64::MAX, b"a whole number from 0");
        Some(CiGate {
            line: at,
            name: name?,
            workflow: workflow?,
            ignored,
            blocking: blocking?,
            base,
            report,
            gate_retries,
            gate_timeout_ms,
        })
    }

    fn report(&mut self, value: Value) -> Option<CiReport> {
        let table = self.table(value, b"report", b"a table")?;
        self.keys(table, &[b"artifact", b"format", b"fuzzy", b"matched", b"rest"]);
        let at = line(value.line);
        let artifact = self.required(table, b"artifact", b"report", at);
        let artifact = self.text(artifact, b"artifact");
        let format = self.format(table, b"report", at);
        let fuzzy = self.text(self.value(table, b"fuzzy"), b"fuzzy");
        let matched = self.text(self.value(table, b"matched"), b"matched");
        let rest = self.text(self.value(table, b"rest"), b"rest");
        Some(CiReport { artifact: artifact?, format: format?, fuzzy, matched, rest })
    }

    fn tier(&mut self, value: Value) -> Option<CiTier> {
        let table = self.table(value, b"tiers", b"an array of tables")?;
        let at = line(value.line);
        self.keys(
            table,
            &[
                b"name",
                b"workflow",
                b"artifact",
                b"format",
                b"results",
                b"ignored",
                b"branch",
                b"span_ms",
                b"description",
                b"tier_retries",
            ],
        );
        let header = b"[[tiers]]";
        let name = self.required(table, b"name", header, at);
        let name = self.text(name, b"name");
        let workflow = self.required(table, b"workflow", header, at);
        let workflow = self.text(workflow, b"workflow");
        let artifact = self.required(table, b"artifact", header, at);
        let artifact = self.text(artifact, b"artifact");
        let format = self.format(table, header, at);
        let results = self.text(self.value(table, b"results"), b"results");
        let ignored = self.ignored(table);
        let branch = match self.text(self.value(table, b"branch"), b"branch") {
            Some(name) if name.as_ref() == b"goal" => CiBranch::Goals,
            Some(name) => CiBranch::Named(name),
            None => CiBranch::Landing,
        };
        let span_ms = self.whole(table, b"span_ms", u64::MAX, b"a whole number from 0").unwrap_or(0);
        let description = self.text(self.value(table, b"description"), b"description");
        let tier_retries = self.retries(table, b"tier_retries");
        Some(CiTier {
            line: at,
            name: name?,
            workflow: workflow?,
            ignored,
            artifact: artifact?,
            format: format?,
            results,
            branch,
            span_ms,
            description,
            tier_retries,
        })
    }

    fn value(&self, table: Table, key: &[u8]) -> Option<Value> {
        Some(self.doc.get(table, key)?.value)
    }

    fn required(&mut self, table: Table, key: &[u8], header: &[u8], at: u32) -> Option<Value> {
        let found = self.value(table, key);
        if found.is_none() {
            self.fault(at, bytes::concat(&[b"`", header, b"` has no `", key, b"`"]));
        }
        found
    }

    fn keys(&mut self, table: Table, allowed: &[&[u8]]) {
        for index in 0..self.doc.table_len(table).expect("the table came from this document") {
            let entry = self.doc.entry(table, index).expect("the entry is in the table");
            let key = self.doc.text(entry.key).expect("the key came from this document");
            if !allowed.contains(&key) {
                self.fault(line(entry.line), bytes::concat(&[b"unknown key `", key, b"`"]));
            }
        }
    }

    fn rows(&mut self, root: Table, key: &[u8]) -> Option<Array> {
        let value = self.value(root, key)?;
        match value.kind {
            ValueKind::Array(array) | ValueKind::ArrayOfTables(array) => Some(array),
            ValueKind::String(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::Boolean(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Table(_) => {
                self.bad(value, key, b"an array of tables");
                None
            }
        }
    }

    fn array_len(&self, array: Array) -> u32 {
        self.doc.array_len(array).expect("the array came from this document")
    }

    fn element(&self, array: Array, index: u32) -> Value {
        self.doc.element(array, index).expect("the element is in the array")
    }

    fn table(&mut self, value: Value, key: &[u8], why: &[u8]) -> Option<Table> {
        let found = as_table(value);
        if found.is_none() {
            self.bad(value, key, why);
        }
        found
    }

    fn text(&mut self, value: Option<Value>, key: &[u8]) -> Option<Box<[u8]>> {
        let value = value?;
        match value.kind {
            ValueKind::String(text) => {
                Some(bytes::copy_of(self.doc.text(text).expect("the text came from this document")))
            }
            ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::Boolean(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::ArrayOfTables(_) => {
                self.bad(value, key, b"text");
                None
            }
        }
    }

    fn boolean(&mut self, value: Option<Value>, key: &[u8]) -> Option<bool> {
        let value = value?;
        match value.kind {
            ValueKind::Boolean(boolean) => Some(boolean),
            ValueKind::String(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::ArrayOfTables(_) => {
                self.bad(value, key, b"true or false");
                None
            }
        }
    }

    fn format(&mut self, table: Table, header: &[u8], at: u32) -> Option<CiFormat> {
        let value = self.required(table, b"format", header, at)?;
        match value.kind {
            ValueKind::String(text) => match self.doc.text(text).expect("the text came from this document") {
                b"junit" => return Some(CiFormat::Junit),
                b"lines" => return Some(CiFormat::Lines),
                _ => {}
            },
            ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::Boolean(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::ArrayOfTables(_) => {}
        }
        self.bad(value, b"format", b"\"junit\" or \"lines\"");
        None
    }

    fn ignored(&mut self, table: Table) -> Box<[Box<[u8]>]> {
        let key = b"ignored";
        let Some(value) = self.value(table, key) else { return Box::default() };
        let array = match value.kind {
            ValueKind::Array(array) => array,
            ValueKind::String(_)
            | ValueKind::Integer(_)
            | ValueKind::Float(_)
            | ValueKind::Boolean(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Table(_)
            | ValueKind::ArrayOfTables(_) => {
                self.bad(value, key, b"an array of texts");
                return Box::default();
            }
        };
        let len = self.array_len(array);
        let mut paths = List::with_capacity(len);
        for index in 0..len {
            if let Some(path) = self.text(Some(self.element(array, index)), key) {
                paths.push(path).expect("one slot per path");
            }
        }
        paths.into_boxed()
    }

    fn retries(&mut self, table: Table, key: &[u8]) -> Option<u8> {
        let found = self.whole(table, key, u64::from(u8::MAX), b"a whole number from 0 to 255")?;
        Some(u8::try_from(found).expect("retries fit a byte"))
    }

    fn whole(&mut self, table: Table, key: &[u8], max: u64, why: &[u8]) -> Option<u64> {
        let value = self.value(table, key)?;
        match value.kind {
            ValueKind::Integer(n)
                if let Ok(n) = u64::try_from(n)
                    && n <= max =>
            {
                return Some(n);
            }
            ValueKind::Integer(_)
            | ValueKind::String(_)
            | ValueKind::Float(_)
            | ValueKind::Boolean(_)
            | ValueKind::DateTime { .. }
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::ArrayOfTables(_) => {}
        }
        self.bad(value, key, why);
        None
    }

    fn bad(&mut self, value: Value, key: &[u8], why: &[u8]) {
        self.fault(line(value.line), bytes::concat(&[b"`", key, b"`: ", why]));
    }

    fn fault(&mut self, at: u32, why: Box<[u8]>) {
        let _previous = self.faults.insert((at, self.faults.len()), why).expect("the file bounds its faults");
    }
}
