//! Format 1 of `.temper/areas.toml` (temper/docs/design/protocol/areas-file.md, 2–6).
use crate::toml_write::field;
use crate::{FILE_BYTES, Fault};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::is_name;
use skein_lib::{List, Map, Overflow, Writer, bytes};
use skein_toml::{Array, Document, Table, Value, ValueKind};
use temper_protocol_ways::judgement::{as_table, line, name_words, open_toml};

pub const AREAS_TOML: &[u8] = b".temper/areas.toml";
const MAX_AREAS: u32 = 16;
const MAX_WORDS: usize = 480;
const ARRAY_WORDS: &[u8] = b"`areas`: an array of tables";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AreasFile {
    pub areas: Box<[FileArea]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileArea {
    pub name: Box<[u8]>,
    pub words: Box<[u8]>,
    /// The line of its `[[areas]]` header, from 1; 0 where written out.
    pub line: u32,
}

/// Read the file's areas in order, checking their form, count, names and words.
/// # Errors
/// The file's faults, in line order, at `AREAS_TOML`.
pub fn read_areas(bytes: &[u8]) -> Result<AreasFile, Box<[Fault]>> {
    let doc = open_toml(AREAS_TOML, bytes)?;
    let root = doc.root();
    // Even including missing fields, the faults cannot outnumber the input's bytes.
    let mut reader = Reader { doc, faults: Map::with_capacity(FILE_BYTES) };
    reader.keys(root, &[b"format", b"areas"]);
    let mut rows = List::with_capacity(MAX_AREAS);
    let mut excess = None;
    if let Some(array) = reader.array(root) {
        let count = reader.doc.array_len(array).expect("the array came from this document");
        for index in 0..count.min(MAX_AREAS) {
            let value = reader.doc.element(array, index).expect("the element is in the array");
            if let Some(row) = reader.row(value) {
                rows.push(row).expect("only the first MAX_AREAS areas are read");
            }
        }
        if let Some(value) = reader.doc.element(array, MAX_AREAS) {
            excess = Some(line(value.line));
        }
    }
    if reader.faults.is_empty() { reader.check(rows.into_boxed(), excess) } else { Err(reader.into_faults()) }
}

#[derive(Debug)]
struct Row {
    area: FileArea,
    name_line: u32,
    words_line: u32,
}

struct Reader {
    doc: Document,
    faults: Map<(u32, u32), Box<[u8]>>,
}

impl Reader {
    fn array(&mut self, root: Table) -> Option<Array> {
        let entry = self.doc.get(root, b"areas")?;
        match entry.value.kind {
            ValueKind::ArrayOfTables(array) | ValueKind::Array(array) => Some(array),
            ValueKind::Table(_)
            | ValueKind::String(_)
            | ValueKind::Integer(_)
            | ValueKind::Boolean(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => {
                self.fault(line(entry.line), bytes::copy_of(ARRAY_WORDS));
                None
            }
        }
    }

    fn row(&mut self, value: Value) -> Option<Row> {
        let at = line(value.line);
        let Some(table) = as_table(value) else {
            self.fault(at, bytes::copy_of(ARRAY_WORDS));
            return None;
        };
        self.keys(table, &[b"name", b"words"]);
        let name = self.text(table, b"name", at);
        let words = self.text(table, b"words", at);
        let (name, name_line) = name?;
        let (words, words_line) = words?;
        Some(Row { area: FileArea { name, words, line: at }, name_line, words_line })
    }

    fn keys(&mut self, table: Table, allowed: &[&[u8]]) {
        for index in 0..self.doc.table_len(table).expect("the table came from this document") {
            let entry = self.doc.entry(table, index).expect("the entry is in the table");
            let key = self.doc.text(entry.key).expect("the key came from this document");
            if !allowed.contains(&key) {
                let suffix: &[u8] = if key == b"owner" { b": an area's owner is a setting, kind 14's" } else { b"" };
                let why = bytes::concat(&[b"unknown key `", key, b"`", suffix]);
                self.fault(line(entry.line), why);
            }
        }
    }

    fn text(&mut self, table: Table, key: &[u8], at: u32) -> Option<(Box<[u8]>, u32)> {
        let Some(entry) = self.doc.get(table, key) else {
            self.fault(at, bytes::concat(&[b"`[[areas]]` has no `", key, b"`"]));
            return None;
        };
        let at = line(entry.line);
        match entry.value.kind {
            ValueKind::String(text) => {
                Some((bytes::copy_of(self.doc.text(text).expect("the text came from this document")), at))
            }
            ValueKind::ArrayOfTables(_)
            | ValueKind::Array(_)
            | ValueKind::Table(_)
            | ValueKind::Integer(_)
            | ValueKind::Boolean(_)
            | ValueKind::Float(_)
            | ValueKind::DateTime { .. } => {
                self.fault(at, bytes::concat(&[b"`", key, b"`: text"]));
                None
            }
        }
    }

    fn check(mut self, rows: Box<[Row]>, excess: Option<u32>) -> Result<AreasFile, Box<[Fault]>> {
        if let Some(at) = excess {
            self.fault(at, bytes::copy_of(b"`[[areas]]`: a project holds at most 16 areas"));
        }
        for (index, row) in rows.iter().enumerate() {
            let name = &row.area.name;
            if is_name(name) {
                for prior in rows.iter().take(index) {
                    if prior.area.name == *name {
                        self.fault(row.name_line, bytes::concat(&[b"`name`: `", name, b"` is given twice"]));
                        break;
                    }
                }
            } else {
                self.fault(row.name_line, bytes::concat(&[b"`name`: ", &name_words(name)]));
            }
            if !words_fit(&row.area.words) {
                self.fault(
                    row.words_line,
                    bytes::copy_of(b"`words`: 1 to 480 bytes of UTF-8, with no control character"),
                );
            }
        }
        if !self.faults.is_empty() {
            return Err(self.into_faults());
        }
        let mut areas = List::with_capacity(MAX_AREAS);
        for row in rows {
            areas.push(row.area).expect("only the first MAX_AREAS areas are read");
        }
        Ok(AreasFile { areas: areas.into_boxed() })
    }

    fn fault(&mut self, at: u32, why: Box<[u8]>) {
        let _previous = self.faults.insert((at, self.faults.len()), why).expect("the file bounds its faults");
    }

    fn into_faults(self) -> Box<[Fault]> {
        let mut faults = List::with_capacity(self.faults.len());
        for ((line, _), why) in &self.faults {
            faults
                .push(Fault { path: bytes::copy_of(AREAS_TOML), line: *line, why: why.clone() })
                .expect("faults counted");
        }
        faults.into_boxed()
    }
}

#[expect(clippy::disallowed_methods, reason = "match kind 14's Unicode control-character rule for TOML text")]
fn words_fit(words: &[u8]) -> bool {
    if words.is_empty() || words.len() > MAX_WORDS {
        return false;
    }
    let text = core::str::from_utf8(words).expect("TOML decodes only UTF-8 strings");
    for character in text.chars() {
        if character.is_control() {
            return false;
        }
    }
    true
}

/// Write a format-1 file without a format key. Valid areas read back with new source lines.
#[must_use]
pub fn write_areas(file: &AreasFile) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write(&mut measure, file).expect("the areas file's text fits in memory");
    let mut out = Writer::new(measure.written());
    write(&mut out, file).expect("measured areas file text");
    out.finish()
}

fn write(out: &mut Writer, file: &AreasFile) -> Result<(), Overflow> {
    for area in &file.areas {
        if out.written() != 0 {
            out.put(b"\n")?;
        }
        out.put(b"[[areas]]\n")?;
        field(out, b"name", &area.name)?;
        field(out, b"words", &area.words)?;
    }
    Ok(())
}
