use super::{Files, UPLOAD_BYTES, end, family, leaf, paths, prefix};
use crate::jig::{
    self, Limits, Printed,
    call::{Value, number, value},
    render::{Text, outcome},
    rows,
    runner::{Called, Out},
};
use alloc::boxed::Box;
use jig_client::{Answered, Ask, Event, Key, Outcome, contract as c};
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::{List, Map, Queue, bytes, sha256};
use temper_client_domain_forge::{
    forge::files::{self, Reply, Step},
    owner::Owner,
    readout::{file_json, file_text, hex},
};
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Debug)]
struct Source {
    name: Box<[u8]>,
    bytes: Box<[u8]>,
}

impl Source {
    fn size(&self) -> u32 {
        u32::try_from(self.bytes.len()).expect("local file bound")
    }
}

#[derive(Debug)]
pub(super) struct Upload {
    called: Called,
    task: u64,
    sources: List<Source>,
    receipts: Receipts,
    part: u32,
    step: Step,
    sha256: [u8; 32],
}

#[derive(Debug)]
struct Receipt {
    number: u64,
    name: Box<[u8]>,
    size: u32,
}

#[derive(Debug)]
pub(super) struct Receipts {
    json: bool,
    rows: List<Receipt>,
}

pub(super) fn start(
    active: &mut Map<u32, Upload>,
    called: Called,
    mut data: Box<[Box<[u8]>]>,
    limits: &Limits,
    out: &mut Queue<Out>,
) {
    let Some(paths) = paths(&called.call) else {
        end(called, b"no --file paths", 1, out);
        return;
    };
    if paths.len() != data.len() || data.is_empty() {
        end(called, b"file input not loaded", 1, out);
        return;
    }
    if value(&called.call, 1).is_some() && jig::runner::acts::words(&called.call, 1, limits).is_err() {
        end(called, b"invalid message words", 1, out);
        return;
    }
    let count = u32::try_from(paths.len()).expect("bounded file arguments");
    let mut sources = List::with_capacity(count);
    for (path, bytes) in paths.iter().zip(&mut data) {
        let Value::Text(path) = path else {
            end(called, b"invalid --file path", 1, out);
            return;
        };
        let name = leaf(path);
        if !files::named(name) {
            end(called, files::NAME_RULE, 1, out);
            return;
        }
        if skein_lib::len_u64(bytes.len()) > u64::from(UPLOAD_BYTES) {
            let reason = bytes::concat(&[&bytes::utf8_replaced(name), b": local file bound is 1048576 bytes"]);
            end(called, &reason, 1, out);
            return;
        }
        let bytes = core::mem::replace(bytes, Box::new([]));
        sources.push(Source { name: name.into(), bytes }).expect("bounded file inputs");
    }
    let task = number(&called.call, 0).expect("checked task number");
    let receipts = Receipts { json: called.json, rows: List::with_capacity(count) };
    let id = called.call_number;
    let mut upload = Upload { called, task, sources, receipts, part: 1, step: Step::Start, sha256: [0; 32] };
    upload.send(Step::Start, out);
    let _prior = active.insert(id, upload).expect("reserved upload");
}

impl Upload {
    fn current(&self) -> &Source {
        self.sources.get(self.receipts.rows.len()).expect("an unfinished file")
    }
    fn key(&self) -> Key {
        Key {
            asker: Owner::Forge.asker(),
            number: (u64::from(self.called.call_number) << 32_u32) | u64::from(self.part),
        }
    }
    fn send(&mut self, step: Step, out: &mut Queue<Out>) {
        if step == Step::Start {
            self.sha256 = sha256::digest(&self.current().bytes);
        }
        let file = self.current();
        let request = step.request(self.task, &file.name, &file.bytes, self.sha256);
        // 0 is the start; each piece ends at a distinct positive byte count.
        let reached = step.reaches(file.size());
        self.step = step;
        self.part = self.part.checked_add(1).expect("bounded file parts");
        let name = self.called.call.key.as_ref().expect("task message is keyed");
        let mut hash = sha256::Sha256::new();
        hash.update(&self.receipts.rows.len().to_be_bytes());
        hash.update(&reached.to_be_bytes());
        hash.update(name.bytes());
        let name = jig::key::Name::new(&hex(&hash.finish())).expect("64 hex digits");
        let name = jig::key::named(b"temper ctl chat file", &name);
        let request =
            Ask::Family { scope: c::Scope::Deployment, record: family(wire::requesting(&w::Requesting { request })) };
        out.push(Out::Client { event: Event::Send { key: self.key(), name: Some(name), request } });
    }
    fn admit(&mut self, number: u64) {
        let file = self.current();
        let receipt = Receipt { number, name: file.name.clone(), size: file.size() };
        self.receipts.rows.push(receipt).expect("one receipt per input");
    }
}

pub(super) fn answered(
    files: &mut Files,
    limits: &Limits,
    key: Key,
    answer: &Outcome,
    out: &mut Queue<Out>,
) -> Option<Called> {
    let id = prefix(key.number);
    if files.uploads.get(&id)?.key() != key {
        return None;
    }
    let mut upload = files.uploads.remove(&id).expect("active upload");
    let reply = upload.step.reply(upload.task, upload.current().size(), answer, &w::CEILINGS);
    let printed = match reply {
        Reply::Next(step) => {
            upload.send(step, out);
            let _prior = files.uploads.insert(id, upload).expect("reserved upload");
            return None;
        }
        Reply::Admitted { number } => {
            upload.admit(number);
            if upload.receipts.rows.len() < upload.sources.len() {
                upload.send(Step::Start, out);
                let _prior = files.uploads.insert(id, upload).expect("reserved upload");
                return None;
            }
            if value(&upload.called.call, 1).is_some() {
                let _prior = files.receipts.insert(upload.called.number, upload.receipts).expect("reserved receipts");
                return Some(upload.called);
            }
            Printed { file: jig::FileEnd::Keep, status: 0, stdout: Box::default(), stderr: Box::default() }
        }
        Reply::Refused { words } => refusal(&upload, &words, 2),
        Reply::Unknown => outcome_print(&upload, &Outcome::Unknown, limits),
        Reply::Unexpected => refusal(&upload, b"unexpected file acknowledgement", 1),
        Reply::Other => match answer {
            Outcome::Answered(Answered::Family(_) | Answered::Jig(c::Answer::Done(_))) => {
                refusal(&upload, b"unexpected file acknowledgement", 1)
            }
            Outcome::Answered(Answered::Jig(c::Answer::Refused { .. }))
            | Outcome::NotKept
            | Outcome::Unknown
            | Outcome::Limit
            | Outcome::Unconfirmed
            | Outcome::Held
            | Outcome::Unsent
            | Outcome::Full { .. }
            | Outcome::Lost => outcome_print(&upload, answer, limits),
        },
    };
    out.push(Out::Printed { number: upload.called.number, printed });
    // Receipts also belong to a refused call: earlier files stay admitted.
    let _prior = files.receipts.insert(upload.called.number, upload.receipts).expect("reserved receipts");
    None
}

fn refusal(upload: &Upload, why: &[u8], status: u8) -> Printed {
    let name = bytes::utf8_replaced(&upload.current().name);
    let why = bytes::concat(&[&name, b": ", why]);
    jig::render::failure(&why, upload.called.json, status)
}

fn outcome_print(upload: &Upload, answer: &Outcome, limits: &Limits) -> Printed {
    let request = Ask::Family { scope: c::Scope::Deployment, record: family(Box::default()) };
    let mut operation = outcome::Operation::for_call(&request, &rows::MESSAGE);
    operation.word = rows::MESSAGE.name;
    operation.task = Some(upload.task);
    outcome::print(&operation, answer, upload.called.json, None, limits, crate::root::DIAGNOSTIC_PREFIX)
}

impl Receipts {
    pub(super) fn prepend(&self, printed: &mut Printed) {
        if self.rows.is_empty() {
            return;
        }
        printed.stdout = if self.json {
            let limits = JsonLimits { depth: 3, length: 16_384 };
            let mut measure = Encoder::measure(&limits);
            self.json(&mut measure);
            let mut out = Encoder::write(measure.measured().expect("bounded send receipts"), &limits);
            self.json(&mut out);
            let receipts = out.finish();
            if let Some(message) = printed.stdout.strip_prefix(b"{") {
                let head = receipts.strip_suffix(b"}").expect("receipt object");
                bytes::concat(&[head, b",", message])
            } else {
                outcome::newline(&receipts)
            }
        } else {
            let mut measured = Text::measure();
            self.text(&mut measured);
            let mut out = Text::writing_exact(measured);
            self.text(&mut out);
            bytes::concat(&[&out.finish(), &printed.stdout])
        };
    }
    fn text(&self, out: &mut Text) {
        for file in &self.rows {
            file_text(b"sent file ", file.number, &file.name, file.size, out);
            out.put(b"\n");
        }
    }
    fn json(&self, out: &mut Encoder) {
        out.object_start();
        out.key(b"sent_files");
        out.array_start();
        for file in &self.rows {
            out.object_start();
            file_json(file.number, &file.name, file.size, out);
            out.object_end();
        }
        out.array_end();
        out.object_end();
    }
}
