//! The fresh documents reads (temper/docs/design/domain/documents/README.md, 8).
mod render;

use crate::{
    jig::{
        self,
        call::{Value, number, value},
        runner::{Called, Out},
        table::{
            Argument, Keyed, Kind,
            Occurs::{Optional, Required},
            Tool, flag, positional,
        },
    },
    root::Limits,
};
use alloc::{boxed::Box, collections::BTreeMap};
use jig_client::{Client, Event, Family, Handle, Readable, Readout, Told, contract as c};
use skein_lib::{Env, Queue};
use temper_client_domain_forge::owner::Owner;
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

const TASK: Argument =
    positional(b"task", b"TASK", Kind::NumberRange { min: 1, max: u64::MAX }, Required, b"The work's task");
const VERSION: &[u8] = b"A full commit hash or at least 12 hexadecimal digits of one";

pub const SHOW: Tool = Tool {
    name: b"documents show",
    line: b"Read a task's documents at one commit",
    prints: b"The commit and whether the copy is kept, then each file's name, bytes and forge link",
    result: b"documents",
    forms: &[&[TASK, flag(b"at", b"COMMIT", Kind::Literal, Optional, VERSION)]],
    keyed: Keyed::Never,
    area: 2,
    notes: b"Reads the settled head when --at is absent. Each file is read at the selected commit.\n",
};

pub const VERSIONS: Tool = Tool {
    name: b"documents versions",
    line: b"Read a task's document versions, newest first",
    prints: b"Up to 50 commits with their time and subject, then whether more follow",
    result: b"documents-versions",
    forms: &[&[
        TASK,
        flag(b"page", b"N", Kind::NumberRange { min: 1, max: 4_294_967_295 }, Optional, b"The page, starting at 1"),
    ]],
    keyed: Keyed::Never,
    area: 2,
    notes: b"History starts at the task's settled documents head.\n",
};

pub const CHANGE: Tool = Tool {
    name: b"documents change",
    line: b"Compare two versions of a task's documents",
    prints: b"The two commits, then each added, removed or changed file and its unified diff, or no change",
    result: b"documents-change",
    forms: &[&[
        TASK,
        positional(b"from", b"FROM", Kind::Literal, Required, VERSION),
        positional(b"to", b"TO", Kind::Literal, Optional, b"The other version; defaults to the settled head"),
    ]],
    keyed: Keyed::Never,
    area: 2,
    notes: b"FROM and TO name versions as in documents show --at. The diff is made locally.\n",
};

#[derive(Debug)]
pub(crate) struct Documents {
    calls: BTreeMap<u32, Pending>,
}

#[derive(Debug)]
struct Pending {
    called: Called,
    task: u64,
    stage: Stage,
}

#[derive(Debug)]
enum Stage {
    Show,
    Versions { page: u32 },
    From { to: Option<Box<[u8]>> },
    To { from: Box<w::DocumentsVersion> },
}

impl Documents {
    pub(crate) fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }
    pub(crate) fn calls(&self) -> usize {
        self.calls.len()
    }
}

fn name(call: &jig::call::Call) -> &'static [u8] {
    crate::table::TOOLS.get(usize::from(call.tool)).expect("parsed tool").name
}

pub(crate) fn owns(call: &jig::call::Call) -> bool {
    let name = name(call);
    name == SHOW.name || name == VERSIONS.name || name == CHANGE.name
}

pub(crate) fn check(call: &jig::call::Call) -> Result<(), jig::argv::Usage> {
    let end = if name(call) == SHOW.name {
        2
    } else if name(call) == CHANGE.name {
        3
    } else {
        return Ok(());
    };
    for argument in 1..end {
        if let Some(text) = at(call, argument)
            && !wire::documents_selector(text)
        {
            return Err(jig::argv::Usage::Kind {
                tool: call.tool,
                form: call.form,
                argument: u8::try_from(argument).expect("commit argument"),
            });
        }
    }
    Ok(())
}

fn at(call: &jig::call::Call, argument: usize) -> Option<&[u8]> {
    if let Some(Value::Text(words)) = value(call, argument) { Some(words) } else { None }
}

fn owned_at(call: &jig::call::Call, argument: usize) -> Option<Box<[u8]>> {
    match at(call, argument) {
        Some(at) => Some(Box::from(at)),
        None => None,
    }
}

pub(crate) fn call(documents: &mut Documents, env: &Env<Limits>, called: Called, out: &mut Queue<Out>) {
    if called.value.is_some()
        || jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools).is_err()
        || check(&called.call).is_err()
    {
        let printed = jig::render::failure(b"invalid documents call", called.json, 1);
        out.push(Out::Printed { number: called.number, printed });
        return;
    }
    let task = number(&called.call, 0).expect("checked task");
    let tool = name(&called.call);
    let (read, stage) = if tool == VERSIONS.name {
        let page = u32::try_from(number(&called.call, 1).unwrap_or(1)).expect("checked page");
        (w::Read::DocumentsVersions(w::DocumentsVersionsRead { task, page }), Stage::Versions { page })
    } else {
        let stage = if tool == CHANGE.name { Stage::From { to: owned_at(&called.call, 2) } } else { Stage::Show };
        (show(task, owned_at(&called.call, 1)), stage)
    };
    let id = called.call_number;
    documents.calls.insert(id, Pending { called, task, stage });
    send(id, 1, read, out);
}

fn show(task: u64, at: Option<Box<[u8]>>) -> w::Read {
    w::Read::DocumentsShow(w::DocumentsShowRead { task, at })
}

fn handle(id: u32, part: u32) -> Handle {
    Handle { asker: Owner::Forge.asker(), number: (u64::from(id) << 32_u32) | u64::from(part) }
}

fn send(id: u32, part: u32, read: w::Read, out: &mut Queue<Out>) {
    let read = Readable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 1, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::reading(&w::Reading { read }),
        },
    };
    out.push(Out::Client { event: Event::Read { handle: handle(id, part), read } });
}

pub(crate) fn told(documents: &mut Documents, client: &Client, env: &Env<Limits>, told: &Told, out: &mut Queue<Out>) {
    let Told::Page { handle: received, page } = told else { return };
    let id = u32::try_from(received.number >> 32_u32).expect("call number");
    let Some(pending) = documents.calls.get(&id) else { return };
    let part = if let Stage::To { .. } = pending.stage { 2 } else { 1 };
    if *received != handle(id, part) {
        return;
    }
    let mut pending = documents.calls.remove(&id).expect("the call receiving its read");
    let printed = match page {
        Readout::Family { family: wire::FORGE, record: Some(record) } => match pending.stage {
            Stage::Versions { page } => render::versions(record, pending.task, page, pending.called.json, &env.limits),
            stage @ (Stage::From { .. } | Stage::To { .. } | Stage::Show) => match decode_show(record) {
                Some(w::DocumentsShown::Version(version)) => match stage {
                    Stage::Show => render::show(&version, pending.called.json, &env.limits),
                    Stage::From { to } => {
                        send(id, 2, show(pending.task, to), out);
                        pending.stage = Stage::To { from: Box::new(version) };
                        documents.calls.insert(id, pending);
                        return;
                    }
                    Stage::To { from } => render::change(&from, &version, pending.called.json, &env.limits),
                    Stage::Versions { .. } => unreachable!("received a version, not history"),
                },
                Some(w::DocumentsShown::Refused(why)) => jig::render::failure(&why.words, pending.called.json, 2),
                None => jig::render::failure(b"malformed documents version", pending.called.json, 1),
            },
        },
        Readout::Family { family: wire::FORGE, record: None } => {
            jig::render::failure(b"documents read unavailable", pending.called.json, 1)
        }
        other @ (Readout::Limit | Readout::Jig(_) | Readout::Family { .. } | Readout::NotServed { .. }) => {
            jig::render::read(other, client, *received, pending.called.json, &env.limits.tools, &crate::root::Parts)
        }
    };
    out.push(Out::Printed { number: pending.called.number, printed });
}

fn decode_show(bytes: &[u8]) -> Option<w::DocumentsShown> {
    let mut reader = skein_lib::Reader::new(bytes);
    let result = w::DocumentsShowAnswer::decode(&w::CEILINGS, &mut reader).ok()?.result;
    reader.is_empty().then_some(result)
}

/// Format hashes at their forge width, as used in file links.
pub(super) fn commit(digest: &[u8; 32]) -> Box<[u8]> {
    let digits = crate::landing::hex(digest);
    for &byte in digest.get(20..).expect("the SHA-256 tail") {
        if byte != 0 {
            return Box::from(digits.as_slice());
        }
    }
    Box::from(digits.get(..40).expect("SHA-1 digits"))
}
