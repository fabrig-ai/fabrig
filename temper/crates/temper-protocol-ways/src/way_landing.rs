//! Landing values shared by recipes, defaults and work texts (temper/docs/design/protocol/way-file.md, 4, and temper/docs/design/protocol/ways-toml.md, 1, and temper/docs/design/protocol/way-reader.md, 1).
use crate::way_names::Place;
use crate::way_toml::{File, line, member};
use crate::{Approval, CatchUp, Combine, Freshness, Into, Landing, Questions};
use alloc::boxed::Box;
use skein_lib::{List, Set, bytes};
use skein_toml::{Table, Value};
use temper_protocol_reaches::well_formed;

pub(crate) fn catch_up(file: &mut File, raw: Value) -> Option<CatchUp> {
    match file.string(raw) {
        Some(b"when-needed") => Some(CatchUp::WhenNeeded),
        Some(b"after-each-landing") => Some(CatchUp::AfterEachLanding),
        Some(_) | None => {
            file.bad(raw, b"catch_up", b"`when-needed` or `after-each-landing`");
            None
        }
    }
}

pub(crate) fn landing(file: &mut File, value: Value, key: &[u8]) -> Option<Landing> {
    let table = file.table(value, key, b"a table of landing requirements")?;
    file.keys(table, Place::Landing);
    Some(landing_fields(file, table))
}

pub(crate) fn landing_fields(file: &mut File, table: Table) -> Landing {
    Landing {
        ci: file.boolean(table, b"ci"),
        up_to_date: file.boolean(table, b"up_to_date"),
        approvals: approvals(file, table),
    }
}

fn approvals(file: &mut File, table: Table) -> Option<Box<[Approval]>> {
    let value = file.value(table, b"approvals")?;
    let why = b"an array of at most 4 approval tables";
    let array = file.bounded(value, b"approvals", why, 0, 4, true)?;
    let mut all = List::with_capacity(4);
    let mut roles = Set::with_capacity(4);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        if let Some(value) = approval(file, raw, &mut roles) {
            all.push(value).expect("at most four approvals");
        }
    }
    Some(all.into_boxed())
}

fn approval(file: &mut File, value: Value, roles: &mut Set<u32>) -> Option<Approval> {
    let table = file.table(value, b"approvals", b"an approval table with role, people and freshness")?;
    file.keys(table, Place::Approval);
    let at = line(value.line);
    let mut role = None;
    if let Some(raw) = file.required(table, b"role", at) {
        role = if file.string(raw) == Some(b"owner") {
            Some(0)
        } else {
            file.whole(raw, b"role", 0, u32::MAX, b"`owner` or a whole role number")
        };
        if let Some(role) = role
            && !roles.insert(role).expect("a slot per approval")
        {
            file.bad(raw, b"role", b"a role may be named only once");
        }
    }
    let mut people = None;
    if let Some(raw) = file.required(table, b"people", at) {
        people = file.whole(raw, b"people", 1, 16, b"a whole number from 1 to 16");
    }
    let freshness = match file.value(table, b"freshness") {
        Some(raw) => freshness(file, raw)?,
        None => Freshness::Clean,
    };
    Some(Approval { role: role?, people: people?, freshness })
}

pub(crate) fn freshness(file: &mut File, raw: Value) -> Option<Freshness> {
    match file.string(raw) {
        Some(b"exact") => Some(Freshness::Exact),
        Some(b"clean") => Some(Freshness::Clean),
        Some(_) | None => {
            file.bad(raw, b"freshness", b"`exact` or `clean`");
            None
        }
    }
}

pub(crate) fn lens(file: &mut File, raw: Value) -> Option<Box<[u8]>> {
    file.text(raw, b"lens", 120, b"1 to 120 bytes of text with no control character")
}

pub(crate) fn into(file: &mut File, value: Value) -> Option<Into> {
    match file.string(value) {
        Some(b"parent") => Some(Into::Parent),
        Some(b"base") => Some(Into::Base),
        Some(_) | None => {
            file.bad(value, b"into", b"`parent` or `base`");
            None
        }
    }
}

pub(crate) fn combine_method(file: &mut File, value: Value, key: &[u8]) -> Option<Combine> {
    match file.string(value) {
        Some(b"merge") => Some(Combine::Merge),
        Some(b"squash") => Some(Combine::Squash),
        Some(_) | None => {
            file.bad(value, key, b"`merge` or `squash`");
            None
        }
    }
}

pub(crate) fn questions(file: &mut File, value: Value) -> Option<Questions> {
    match file.string(value) {
        Some(b"up") => Some(Questions::Up),
        Some(b"none") => Some(Questions::None),
        Some(_) | None => {
            file.bad(value, b"questions", b"`up` or `none`");
            None
        }
    }
}

pub(crate) fn patterns(file: &mut File, value: Value, max: u32, why: &[u8]) -> Option<Box<[Box<[u8]>]>> {
    let array = file.bounded(value, b"patterns", why, 1, max, false)?;
    let mut found = List::with_capacity(file.elements(array).end);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        if let Some(pattern) = file.string(raw)
            && (1..=80).contains(&pattern.len())
            && well_formed(pattern)
        {
            found.push(bytes::copy_of(pattern)).expect("a slot per pattern");
        } else {
            file.bad(raw, b"patterns", b"path patterns of 1 to 80 bytes");
        }
    }
    Some(found.into_boxed())
}

pub(crate) fn require_landing_fields(file: &mut File, table: Table, at: u32) {
    for key in [b"ci".as_slice(), b"up_to_date", b"approvals"] {
        if file.value(table, key).is_none() {
            file.faults.add(at, member(key, b"required in the work's landing record"));
        }
    }
}
