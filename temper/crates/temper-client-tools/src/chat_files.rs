//! Chat file transfers (temper/docs/design/domain/copies/files.md, 5.1 to 5.3).
mod download;
mod upload;

use crate::{
    jig::{
        self,
        call::{Call, Value, repeated, value},
        runner::{Called, Out},
        table::{
            Keyed, Kind,
            Occurs::{Optional, Required},
            Reach, Tool, flag, positional,
        },
    },
    root::Limits,
};
use alloc::boxed::Box;
use jig_client::{Client, Family, Told};
use skein_lib::{Env, Map, Queue, Time};
use temper_client_protocol_wire as wire;

/// The CLI's whole-input bound, independent of the engine's file limit.
pub const UPLOAD_BYTES: u32 = 1_048_576;
pub const FILE: Tool = Tool {
    name: b"task file",
    line: b"Download a file handed by a chat",
    prints: b"The file's bytes, or `wrote PATH: NAME, SIZE bytes` with --out",
    result: b"handed-file",
    forms: &[&[
        positional(b"task", b"TASK", Kind::NumberRange { min: 1, max: u64::MAX }, Required, b"The chat's task number"),
        positional(b"number", b"NUMBER", Kind::NumberRange { min: 1, max: u64::MAX }, Required, b"The handed file's number from task show"),
        flag(b"out", b"PATH", Kind::Literal, Optional, b"Write to this path instead of stdout; it must not exist"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: 1,
    notes: b"Checks the whole file's SHA-256 before writing any bytes. Without --out,\nstdout is the file itself, even with --json.\n",
};

#[must_use]
pub fn paths(call: &Call) -> Option<&[Value]> {
    if call.tool == jig::rows::MESSAGE_AT { repeated(call, 2) } else { None }
}

#[must_use]
pub fn destination(call: &Call) -> Option<&[u8]> {
    if call.tool == crate::table::TASK_FILE_AT
        && let Some(Value::Text(path)) = value(call, 2)
    {
        return Some(path);
    }
    None
}

#[must_use]
fn leaf(path: &[u8]) -> &[u8] {
    let mut name = path;
    for (index, byte) in path.iter().enumerate() {
        if *byte == b'/' {
            name = path.get(index.saturating_add(1)..).expect("suffix after a separator");
        }
    }
    name
}

#[derive(Debug)]
pub(crate) struct Files {
    uploads: Map<u32, upload::Upload>,
    downloads: download::Downloads,
    receipts: Map<u32, upload::Receipts>,
}

impl Files {
    pub(crate) fn new(rows: u32) -> Self {
        Self {
            uploads: Map::with_capacity(rows),
            downloads: download::Downloads::new(rows),
            receipts: Map::with_capacity(rows),
        }
    }
    pub(crate) fn calls(&self) -> usize {
        skein_lib::usize_of(self.uploads.len().saturating_add(self.downloads.calls()))
    }
    pub(crate) fn next_deadline(&self) -> Option<Time> {
        self.downloads.next_deadline()
    }
    pub(crate) fn fire(&mut self, now: Time, out: &mut Queue<Out>) {
        self.downloads.fire(now, out);
    }
    pub(crate) fn finish(&mut self, number: u32, printed: &mut jig::Printed) {
        if let Some(sent) = self.receipts.remove(&number) {
            sent.prepend(printed);
        }
    }
}

pub(crate) fn call(
    files: &mut Files,
    env: &Env<Limits>,
    called: Called,
    data: Option<Box<[Box<[u8]>]>>,
    out: &mut Queue<Out>,
) {
    if called.value.is_some() || jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools).is_err() {
        end(called, b"invalid chat file call", 1, out);
    } else if called.call.tool == crate::table::TASK_FILE_AT && data.is_none() {
        files.downloads.start(env, called, out);
    } else if let Some(data) = data {
        upload::start(&mut files.uploads, called, data, &env.limits.tools, out);
    } else {
        end(called, b"file input not loaded", 1, out);
    }
}

pub(crate) fn told(
    files: &mut Files,
    client: &Client,
    env: &Env<Limits>,
    told: &Told,
    out: &mut Queue<Out>,
) -> Option<Called> {
    match told {
        Told::Page { handle, page } => files.downloads.page(client, env, *handle, page, out),
        Told::Answered { key, outcome } => return upload::answered(files, &env.limits.tools, *key, outcome, out),
        Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Pending { .. }
        | Told::Kept { .. }
        | Told::Text { .. }
        | Told::Link { .. }
        | Told::Dropped { .. } => {}
    }
    None
}

fn prefix(number: u64) -> u32 {
    u32::try_from(number >> 32_u32).expect("call prefix")
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn end(called: Called, reason: &[u8], status: u8, out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed: jig::render::failure(reason, called.json, status) });
}
