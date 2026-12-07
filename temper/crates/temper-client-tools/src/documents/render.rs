//! Text and JSON from whole immutable versions; the diff never goes back to the engine.
use super::{Record, commit, w};
use crate::jig::render::{Parts, ShellCall};
use crate::root::call_style::{DIRECTORY_PREFIX, Suggestion};
use crate::{
    jig::{self, render::Text},
    root::Limits,
};
use alloc::boxed::Box;
use core::cmp::Ordering;
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::{Buffer, List, Reader, Wall, Writer, base64, bytes, diff};

// Two 65,536-byte files, each line at most doubling with its sign, plus headers.
const PATCH_BYTES: u32 = 4 * 65_536 + 2048;

#[derive(Debug)]
struct Diff {
    name: Box<[u8]>,
    edit: &'static [u8],
    patch: Box<[u8]>,
}

enum Result<'a> {
    Show(&'a w::DocumentsVersion),
    Versions { task: u64, page: u32, answer: &'a w::DocumentsVersionsPage },
    Change { from: &'a [u8; 32], to: &'a [u8; 32], files: List<Diff> },
}

pub(super) fn show(version: &w::DocumentsVersion, json: bool, limits: &Limits, parts: &dyn Parts) -> jig::Printed {
    print(&Result::Show(version), json, limits, parts)
}

pub(super) fn versions(
    record: &[u8],
    task: u64,
    page: u32,
    json: bool,
    limits: &Limits,
    parts: &dyn Parts,
) -> jig::Printed {
    let mut reader = Reader::new(record);
    let Ok(answer) = w::DocumentsVersionsAnswer::decode(&w::CEILINGS, &mut reader) else {
        return jig::render::failure(b"malformed documents history", json, 1);
    };
    if !reader.is_empty() {
        return jig::render::failure(b"malformed documents history", json, 1);
    }
    match answer.result {
        w::DocumentsListed::Page(answer) => {
            print(&Result::Versions { task, page, answer: &answer }, json, limits, parts)
        }
        w::DocumentsListed::Refused(why) => jig::render::failure(&why.words, json, 2),
    }
}

pub(super) fn change(
    from: &w::DocumentsVersion,
    to: &w::DocumentsVersion,
    json: bool,
    limits: &Limits,
    parts: &dyn Parts,
) -> jig::Printed {
    let files = difference(from, to);
    print(&Result::Change { from: &from.commit, to: &to.commit, files }, json, limits, parts)
}

fn difference(from: &w::DocumentsVersion, to: &w::DocumentsVersion) -> List<Diff> {
    let mut old = from.files.as_slice().iter().peekable();
    let mut new = to.files.as_slice().iter().peekable();
    let mut files = List::with_capacity(from.files.len().saturating_add(to.files.len()));
    let mut patch = None;
    loop {
        let order = match (old.peek(), new.peek()) {
            (Some(a), Some(b)) => a.name.cmp(&b.name),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => return files,
        };
        let (before, after, name, edit): (_, _, _, &[u8]) = match order {
            Ordering::Less => {
                let file = old.next().expect("one old file");
                (Some(file.bytes.as_ref()), None, &file.name, b"removed")
            }
            Ordering::Greater => {
                let file = new.next().expect("one new file");
                (None, Some(file.bytes.as_ref()), &file.name, b"added")
            }
            Ordering::Equal => {
                let (a, b) = (old.next().expect("old file"), new.next().expect("new file"));
                if a.bytes == b.bytes {
                    continue;
                }
                (Some(a.bytes.as_ref()), Some(b.bytes.as_ref()), &a.name, b"changed")
            }
        };
        if patch.is_none() {
            patch = Some(Buffer::with_capacity(PATCH_BYTES));
        }
        let buffer = patch.as_mut().expect("allocated patch buffer");
        assert_eq!(diff::unified(name, before, after, buffer), 0, "whole patch at the file bounds");
        files.push(Diff { name: name.clone(), edit, patch: buffer.to_boxed() }).expect("at most both file counts");
        buffer.clear();
    }
}

fn print(value: &Result<'_>, structured: bool, limits: &Limits, parts: &dyn Parts) -> jig::Printed {
    let bound = u32::try_from(limits.tools.result_bytes).expect("result bound");
    let stdout = if structured {
        let bounds = JsonLimits { depth: 8, length: bound };
        let mut measure = Encoder::measure(&bounds);
        json(value, &mut measure);
        let Ok(size) = measure.measured() else { return jig::render::failure(b"documents result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        json(value, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text(value, &mut measure, parts);
        if measure.structural() > skein_lib::usize_of(bound) {
            return jig::render::failure(b"documents result limit", false, 1);
        }
        let mut out = Text::writing_exact(measure);
        text(value, &mut out, parts);
        out.finish()
    };
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout, stderr: Box::default() }
}

fn text(value: &Result<'_>, out: &mut Text, parts: &dyn Parts) {
    match value {
        Result::Show(version) => {
            out.put(b"documents at ");
            out.put(&commit(&version.commit));
            if version.kept {
                out.put(b" (kept copy)");
            }
            out.put(b"\n");
            for file in &version.files {
                line(&file.name, out);
                out.put(b" (");
                out.number(skein_lib::len_u64(file.bytes.len()));
                out.put(b" bytes): ");
                out.put(&file.link);
                out.put(b"\n");
                out.put(&file.bytes);
                if !file.bytes.ends_with(b"\n") {
                    out.put(b"\n");
                }
            }
        }
        Result::Versions { task, page, answer } => {
            for row in &answer.commits {
                out.put(&commit(&row.commit));
                out.put(b" ");
                out.put(&Wall::from_nanos(row.time.saturating_mul(1_000_000_000)).utc_second());
                out.put(b" ");
                line(&row.subject, out);
                out.put(b"\n");
            }
            if answer.more {
                out.put(b"More versions follow.");
                if let Some(next) = page.checked_add(1) {
                    let mut call = Suggestion::new(crate::table::TOOLS, super::VERSIONS.name);
                    call.number(b"task", *task);
                    call.number(b"page", u64::from(next));
                    out.put(b" Run ");
                    out.put(&call.print(parts, DIRECTORY_PREFIX, ShellCall::Text));
                }
                out.put(b"\n");
            } else {
                out.put(b"No more versions follow.\n");
            }
        }
        Result::Change { from, to, files } => {
            out.put(b"documents from ");
            out.put(&commit(from));
            out.put(b" to ");
            out.put(&commit(to));
            out.put(b"\n");
            if files.is_empty() {
                out.put(b"no change\n");
            }
            for file in files {
                line(&file.name, out);
                out.put(b" ");
                out.put(file.edit);
                out.put(b"\n");
                out.put(&file.patch);
            }
        }
    }
}

fn line(bytes: &[u8], out: &mut Text) {
    let mut from = 0;
    for (at, byte) in bytes.iter().enumerate() {
        if byte.is_ascii_control() {
            out.put(bytes.get(from..at).expect("line segment"));
            out.put(b" ");
            from = at.checked_add(1).expect("one control byte");
        }
    }
    out.put(bytes.get(from..).expect("end of line"));
}

fn json(value: &Result<'_>, out: &mut Encoder) {
    out.object_start();
    match value {
        Result::Show(version) => {
            out.key(b"commit");
            out.string(&commit(&version.commit));
            out.key(b"kept");
            out.boolean(version.kept);
            out.key(b"files");
            out.array_start();
            for file in &version.files {
                out.object_start();
                out.key(b"name");
                out.string(&bytes::utf8_replaced(&file.name));
                out.key(b"link");
                out.string(&file.link);
                payload_json(b"bytes", &file.bytes, out);
                out.object_end();
            }
            out.array_end();
        }
        Result::Versions { answer, .. } => {
            out.key(b"commits");
            out.array_start();
            for row in &answer.commits {
                out.object_start();
                out.key(b"commit");
                out.string(&commit(&row.commit));
                out.key(b"time");
                out.unsigned(row.time);
                out.key(b"subject");
                out.string(&bytes::utf8_replaced(&row.subject));
                out.object_end();
            }
            out.array_end();
            out.key(b"more");
            out.boolean(answer.more);
        }
        Result::Change { from, to, files } => {
            out.key(b"from");
            out.string(&commit(from));
            out.key(b"to");
            out.string(&commit(to));
            out.key(b"files");
            out.array_start();
            for file in files {
                out.object_start();
                out.key(b"name");
                out.string(&bytes::utf8_replaced(&file.name));
                out.key(b"edit");
                out.string(file.edit);
                payload_json(b"diff", &file.patch, out);
                out.object_end();
            }
            out.array_end();
        }
    }
    out.object_end();
}

fn payload_json(key: &[u8], data: &[u8], out: &mut Encoder) {
    out.key(key);
    let encoding = if bytes::is_utf8(data) {
        out.string(data);
        b"utf-8".as_slice()
    } else {
        let size = base64::encoded_len(base64::Alphabet::Standard, u32::try_from(data.len()).expect("payload bound"))
            .expect("bounded base64");
        let mut encoded = Writer::new(skein_lib::usize_of(size));
        base64::encode(base64::Alphabet::Standard, data, &mut encoded).expect("measured base64");
        out.string(&encoded.finish());
        b"base64"
    };
    out.key(b"encoding");
    out.string(encoding);
}
