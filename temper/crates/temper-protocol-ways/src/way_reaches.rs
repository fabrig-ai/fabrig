//! Ways' classes and the canonical work text (temper/docs/design/protocol/way-file.md, 5, and temper/docs/design/protocol/way-reader.md, 1.1).
use crate::way_names::{CLASS_FORM, Name, Place};
use crate::way_toml::{File, line};
use crate::{Fault, way_record};
use alloc::boxed::Box;
use skein_lib::List;
use skein_toml::{Table, Value};
use temper_protocol_reaches::{Class, Classes, Item, Kind, Subject, WORDS_BYTES};

const WAY_NARROWS: u32 = 13;
const RECORD_NARROWS: u32 = 20;
const PATH: &[u8] = b"reaches";

pub(crate) fn reaches(file: &mut File, value: Value) -> Option<Classes> {
    classes(file, value, WAY_NARROWS, b"an array of at most 13 narrow items")
}

fn classes(file: &mut File, value: Value, narrows: u32, bound: &[u8]) -> Option<Classes> {
    let table = file.table(value, b"reaches", b"a classes table")?;
    file.keys(table, Place::Reaches);
    let mut items = List::with_capacity(7_u32.saturating_add(narrows));
    for kind in Kind::ALL {
        if kind.fixed() {
            continue;
        }
        let class = match file.value(table, kind.name()) {
            Some(raw) => class(file, raw, kind.name()).unwrap_or(Class::MustAsk),
            None => Class::MustAsk,
        };
        items
            .push(Item { subject: Subject::Kind(kind), words: Box::default(), class, act: None })
            .expect("seven movable kinds");
    }
    if let Some(raw) = file.value(table, b"narrow")
        && let Some(array) = file.bounded(raw, b"narrow", bound, 0, narrows, true)
    {
        for i in file.elements(array) {
            let value = file.element(array, i);
            if let Some(item) = narrow(file, value) {
                items.push(item).expect("one slot per bounded narrow item");
            }
        }
    }
    Some(Classes { items: items.into_boxed(), sets: Box::default() })
}

fn narrow(file: &mut File, value: Value) -> Option<Item> {
    let table = file.table(value, b"narrow", b"a table with kind, words and class")?;
    file.keys(table, Place::Narrow);
    let at = line(value.line);
    let kind = read_kind(file, table, at);
    let mut words = None;
    if let Some(raw) = file.required(table, b"words", at) {
        words = file.text(raw, b"words", WORDS_BYTES, b"1 to 120 bytes of text with no control character");
    }
    let mut found = None;
    if let Some(raw) = file.required(table, b"class", at) {
        found = class(file, raw, b"class");
    }
    Some(Item { subject: Subject::Kind(kind?), words: words?, class: found?, act: None })
}

fn read_kind(file: &mut File, table: Table, at: u32) -> Option<Kind> {
    let value = file.required(table, b"kind", at)?;
    if let Some(name) = file.string(value) {
        match Place::Reaches.named(name) {
            Some(Name::Kind(kind)) => return Some(kind),
            Some(Name::Key(_) | Name::GrantLine(_) | Name::GrantValue(_)) | None => {}
        }
    }
    file.bad(value, b"kind", b"one of wording, retry, implementation, tests, dependency, departure or findings");
    None
}

pub(crate) fn class(file: &mut File, value: Value, key: &[u8]) -> Option<Class> {
    match file.string(value) {
        Some(b"decide") => Some(Class::Decide),
        Some(b"ask") => Some(Class::Ask),
        Some(b"must-ask" | b"ask-away") => Some(Class::MustAsk),
        Some(_) | None => {
            file.bad(value, key, CLASS_FORM);
            None
        }
    }
}

/// The work text gives every movable kind, then the narrow items in their order.
/// The input is a path-set-free way's classes, possibly sparse or out of kind order.
#[must_use]
pub fn write_classes(classes: &Classes) -> Box<[u8]> {
    // A canonical work record can carry 20 narrow items and seven kind rows.
    let mut text = way_record::Text::new(16_384);
    text.put(b"[reaches]\n");
    for kind in Kind::ALL {
        if !kind.fixed() {
            text.quoted(kind.name(), class_name(classes.class_of(Subject::Kind(kind))));
        }
    }
    for item in &classes.items {
        if item.words.is_empty() {
            continue;
        }
        let kind = match item.subject {
            Subject::Kind(kind) => kind,
            Subject::Set(_) => unreachable!("the work's way classes have no path sets"),
        };
        text.put(b"\n[[reaches.narrow]]\n");
        text.quoted(b"kind", kind.name());
        text.quoted(b"words", &item.words);
        text.quoted(b"class", class_name(item.class));
    }
    text.finish()
}

fn class_name(class: Class) -> &'static [u8] {
    match class {
        Class::Decide => b"decide",
        Class::Ask => b"ask",
        Class::MustAsk => b"must-ask",
        Class::Wait => unreachable!("only movable classes belong in way text"),
    }
}

/// Read the work's classes, giving the same canonical value as a way's table.
/// # Errors
/// The text is not a valid classes record.
pub fn read_classes(text: &[u8]) -> Result<Classes, Box<[Fault]>> {
    let mut file = match File::open(text, false) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(PATH)),
    };
    let root = file.doc.root();
    file.record_keys(root, &[b"reaches"]);
    let mut read = None;
    if let Some(raw) = file.required(root, b"reaches", 0) {
        read = classes(&mut file, raw, RECORD_NARROWS, b"an array of at most 20 narrow items");
    }
    if file.faults.count() == 0 {
        return Ok(read.expect("the required classes table was read"));
    }
    Err(file.faults.boxed(PATH))
}
