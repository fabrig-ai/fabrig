//! Decided for you (temper/docs/design/client/ctl/tools-reads.md, 1; tools-acts.md, 1).
mod print;

use crate::{family, finish, jig};
use alloc::boxed::Box;
use jig::{
    Limits,
    call::number,
    render::{self, Text},
    runner::{Called, Out},
    table::{Keyed, Kind, Occurs::Required, Tool, flag, positional},
};
use jig_client::{
    Answered, Ask, Client, Event, Handle, Key, Latest, Outcome, Readable, Readout, State, Told, Why, contract as c,
};
use skein_lib::{Decimal, Map, Queue, Reader, RequestKey, Rng, bytes::concat, sha256::Sha256};
use temper_client_domain_forge::{Limits as DomainLimits, forge, forge::decided, owner::Owner};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

const PROJECT: jig::table::Argument =
    flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project's Decided for you");
pub const LIST: Tool = Tool {
    name: b"decided list",
    line: b"Read what was decided for you and what asked you",
    prints: b"Decided rows, then asked rows, with any chat answers or suggestions; says when more rows exist",
    result: b"decisions",
    forms: &[&[PROJECT]],
    keyed: Keyed::Never,
    area: 1,
    notes: b"Reads only your rows. Use a decided row's number with decided overturn.\n",
};

pub const OVERTURN: Tool = Tool {
    name: b"decided overturn",
    line: b"Overturn a decision and tell the work it concerned",
    prints: b"`overturned: row N, told task T`; refusals exit 2",
    result: b"overturned",
    forms: &[&[
        PROJECT,
        positional(b"number", b"NUMBER", Kind::NumberRange { min: 1, max: 4_294_967_295 }, Required, b"The decided row's number"),
    ]],
    keyed: Keyed::Optional,
    area: 1,
    notes: b"A chat's answer is overturned to the work that asked, even if the chat ended. If the message is refused, the row stays overturned.\n",
};

#[derive(Debug)]
pub struct Decisions {
    waiting: Queue<Called>,
    watching: Map<Handle, Watching>,
    reading: Map<Handle, Overturn>,
    sending: Map<Key, Sending>,
    names: Rng,
}

#[derive(Debug)]
struct Watching {
    called: Called,
    project: u32,
    number: Option<u32>,
}

#[derive(Debug)]
struct Overturn {
    called: Called,
    project: u32,
    number: u32,
    target: u64,
    words: c::Text,
}

#[derive(Debug)]
enum Sending {
    Overturn { act: Overturn, name: RequestKey },
    Message { called: Called, number: u32, target: u64 },
}

impl Decisions {
    #[must_use]
    pub fn new(rows: u32, seed: u64) -> Self {
        Self {
            waiting: Queue::with_capacity(rows),
            watching: Map::with_capacity(rows),
            reading: Map::with_capacity(rows),
            sending: Map::with_capacity(rows),
            names: Rng::new(seed ^ u64::from_be_bytes(*b"decided!")),
        }
    }

    #[must_use]
    pub fn calls(&self) -> usize {
        skein_lib::usize_of(self.waiting.len())
            .saturating_add(skein_lib::usize_of(self.watching.len()))
            .saturating_add(skein_lib::usize_of(self.reading.len()))
            .saturating_add(skein_lib::usize_of(self.sending.len()))
    }
}

#[must_use]
pub fn owns(name: &[u8]) -> bool {
    name == LIST.name || name == OVERTURN.name
}

pub fn call(
    state: &mut Decisions,
    me: Option<&c::Me>,
    forge_limits: forge::Limits,
    limits: &Limits,
    table: &[&Tool],
    called: Called,
    out: &mut Queue<Out>,
) {
    if jig::argv::check(table, &called.call, limits).is_err() {
        fail(called, b"invalid decided call", 1, out);
        return;
    }
    state.waiting.push(called);
    ready(state, me, forge_limits, table, out);
}

pub fn ready(
    state: &mut Decisions,
    me: Option<&c::Me>,
    forge_limits: forge::Limits,
    table: &[&Tool],
    out: &mut Queue<Out>,
) {
    let Some(me) = me else { return };
    for _ in 0..state.waiting.len() {
        let called = state.waiting.pop().expect("counted waiting calls");
        let Some(project) = jig::runner::reads::project(&called.call, me) else {
            fail(called, b"unknown project", 1, out);
            continue;
        };
        let Some(subject) = decided::watch(project, &forge_limits) else {
            fail(called, b"could not open Decided for you", 1, out);
            continue;
        };
        let number = if table.get(usize::from(called.call.tool)).expect("parsed tool").name == OVERTURN.name {
            Some(u32::try_from(number(&called.call, 1).expect("checked row number")).expect("bounded row number"))
        } else {
            None
        };
        let handle = handle(&called, 0);
        state.watching.insert(handle, Watching { called, project, number }).expect("admitted call has a watch slot");
        out.push(Out::Client { event: Event::Watch { handle, subject } });
    }
}

fn handle(called: &Called, slot: u32) -> Handle {
    Handle { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32_u32) | u64::from(slot) }
}

pub fn told(
    state: &mut Decisions,
    client: &Client,
    domain: &DomainLimits,
    limits: &Limits,
    diagnostic_prefix: &[u8],
    told: &Told,
    out: &mut Queue<Out>,
) {
    match told {
        Told::Changed { handle } => latest(state, client, domain, limits, *handle, out),
        Told::Ended { handle, why } => {
            if let Some(watching) = state.watching.remove(handle) {
                out.push(Out::Client { event: Event::Unwatch { handle: *handle } });
                let (words, status): (&[u8], u8) = match why {
                    Why::Unknown | Why::SubjectEnded => (b"unknown", 2),
                    Why::NotAllowed => (b"not_allowed", 2),
                    Why::SignedOut => (b"signed out", 1),
                    Why::NotServed => (b"version not served", 1),
                    Why::Limit => (b"watch table limit", 1),
                };
                fail(watching.called, words, status, out);
            }
        }
        Told::Page { handle, page } => {
            if let Some(act) = state.reading.remove(handle) {
                target_read(state, domain.forge, act, page, out);
            }
        }
        Told::Answered { key, outcome } => {
            if let Some(sending) = state.sending.remove(key) {
                answer(state, domain.forge, limits, diagnostic_prefix, sending, outcome, out);
            }
        }
        Told::Link { .. } | Told::Pending { .. } | Told::Kept { .. } | Told::Dropped { .. } | Told::Text { .. } => {}
    }
}

fn latest(
    state: &mut Decisions,
    client: &Client,
    domain: &DomainLimits,
    limits: &Limits,
    handle: Handle,
    out: &mut Queue<Out>,
) {
    if !state.watching.contains_key(&handle) {
        return;
    }
    let Some(doc) = client.document(handle) else { return };
    if doc.state != State::Live {
        return;
    }
    let watching = state.watching.remove(&handle).expect("checked decisions watch");
    out.push(Out::Client { event: Event::Unwatch { handle } });
    if let Some(Latest::Family(record)) = doc.latest
        && let Some(document) = decided::document(record, domain.forge)
        && document.project == watching.project
    {
        if let Some(number) = watching.number {
            prepare(state, domain.client.domain.text, watching.called, &document, number, out);
        } else {
            let printed = print::list(&document, watching.called.json, limits);
            finish(watching.called, printed, out);
        }
    } else {
        fail(watching.called, b"invalid Decided for you document", 1, out);
    }
}

fn prepare(
    state: &mut Decisions,
    message_bytes: u32,
    called: Called,
    document: &w::Decisions,
    number: u32,
    out: &mut Queue<Out>,
) {
    let Some(row) = row(document, number) else {
        for asked in &document.asked {
            if asked.number == number {
                refuse_row(called, number, b" was asked, not decided", out);
                return;
            }
        }
        refuse_row(called, number, b" is not in your Decided for you", out);
        return;
    };
    if row.overturned {
        refuse_row(called, number, b" is overturned already", out);
        return;
    }
    let target = decided::overturn_target(row);
    let Ok(words) = c::Text::new(decided::overturn_words(&row.question, &row.took, row.goal), message_bytes) else {
        fail(called, b"overturn message does not fit", 2, out);
        return;
    };
    let handle = handle(&called, 1);
    state
        .reading
        .insert(handle, Overturn { called, project: document.project, number, target, words })
        .expect("admitted call has a read slot");
    out.push(Out::Client { event: Event::Read { handle, read: Readable::Jig(c::Read::Task { task: target }) } });
}

#[expect(clippy::manual_find, reason = "step code scans the document without a closure")]
fn row(document: &w::Decisions, number: u32) -> Option<&w::Decision> {
    for row in &document.rows {
        if row.number == number {
            return Some(row);
        }
    }
    None
}

fn target_read(
    state: &mut Decisions,
    forge_limits: forge::Limits,
    act: Overturn,
    page: &Readout,
    out: &mut Queue<Out>,
) {
    let task = if let Readout::Jig(c::ReadResult::Value(value)) = page
        && let Some((task, _)) = render::read_task(value)
        && task.chip.task == act.target
        && task.project == act.project
    {
        Some(task)
    } else {
        None
    };
    let target = Decimal::of(act.target);
    let ended = match task {
        Some(task) => jig::conditions::ended(task.chip.phase),
        None => *page == Readout::Jig(c::ReadResult::None(c::ReadNone::Gone)),
    };
    if ended {
        fail(act.called, &concat(&[b"task ", target.as_bytes(), b" has ended; a new goal can undo it"]), 2, out);
        return;
    }
    if task.is_none() {
        fail(act.called, &concat(&[b"could not read task ", target.as_bytes()]), 2, out);
        return;
    }
    let Some(request) = decided::overturn(act.project, act.number, &forge_limits) else {
        fail(act.called, b"could not encode overturn", 1, out);
        return;
    };
    let name = match &act.called.call.key {
        Some(key) => jig::key::named(temper_client_domain_forge::key::TOOLS, key),
        None => {
            let low = u128::from(state.names.next_u64());
            let high = u128::from(state.names.next_u64()) << 64_u32;
            (high | low).to_le_bytes()
        }
    };
    let key = jig::key::local(Owner::Forge.asker(), act.called.call_number);
    state.sending.insert(key, Sending::Overturn { act, name }).expect("admitted call has a request slot");
    out.push(Out::Client { event: Event::Send { key, name: Some(name), request } });
}

fn answer(
    state: &mut Decisions,
    forge_limits: forge::Limits,
    limits: &Limits,
    diagnostic_prefix: &[u8],
    sending: Sending,
    outcome: &Outcome,
    out: &mut Queue<Out>,
) {
    match sending {
        Sending::Overturn { act, name } => {
            let answer = forge_answer(outcome, forge_limits);
            if answer == Some(w::Outcome::Overturned) {
                tell_task(state, act, name, out);
            } else if let Some(w::Outcome::OverturnRefused(refused)) = answer {
                let words = match refused.reason {
                    w::OverturnRefusal::Already => b"overturned".as_slice(),
                    w::OverturnRefusal::Unknown => b"unknown".as_slice(),
                };
                fail(act.called, words, 2, out);
            } else {
                overturn_failed(act.called, outcome, limits, diagnostic_prefix, out);
            }
        }
        Sending::Message { called, number, target } => {
            let message = match outcome {
                Outcome::Answered(Answered::Jig(c::Answer::Done(_))) => None,
                Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal, .. })) => {
                    Some(refusal_words(refusal, limits))
                }
                Outcome::NotKept
                | Outcome::Answered(Answered::Family(_))
                | Outcome::Unknown
                | Outcome::Limit
                | Outcome::Unconfirmed
                | Outcome::Held
                | Outcome::Unsent
                | Outcome::Full { .. }
                | Outcome::Lost => {
                    let printed = other_outcome(outcome, &jig::rows::MESSAGE, false, limits, diagnostic_prefix);
                    Some(Box::from(printed.stderr.strip_suffix(b"\n").unwrap_or(&printed.stderr)))
                }
            };
            let printed = print::overturned(number, target, message.as_deref(), called.json, limits);
            finish(called, printed, out);
        }
    }
}

fn overturn_failed(called: Called, outcome: &Outcome, limits: &Limits, diagnostic_prefix: &[u8], out: &mut Queue<Out>) {
    match outcome {
        Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal, .. })) => {
            fail(called, &refusal_words(refusal, limits), 2, out);
        }
        Outcome::Answered(_) => fail(called, b"invalid overturn answer", 1, out),
        Outcome::NotKept
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost => {
            let printed = other_outcome(outcome, &OVERTURN, called.json, limits, diagnostic_prefix);
            finish(called, printed, out);
        }
    }
}

fn forge_answer(outcome: &Outcome, forge_limits: forge::Limits) -> Option<w::Outcome> {
    let Outcome::Answered(Answered::Family(record)) = outcome else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let bounds = forge::wire_limits(&forge_limits)?;
    let mut reader = Reader::new(&record.bytes);
    let answer = w::Answer::decode(&bounds, &mut reader).ok()?;
    reader.is_empty().then_some(answer.outcome)
}

fn tell_task(state: &mut Decisions, act: Overturn, name: RequestKey, out: &mut Queue<Out>) {
    // The logical operation's second request has its own stable, disjoint name.
    let mut hash = Sha256::new();
    hash.update(b"temper-tools\0decided-message\0");
    hash.update(&name);
    let mut name = [0; 16];
    for (slot, byte) in name.iter_mut().zip(hash.finish()) {
        *slot = byte;
    }
    let local = handle(&act.called, 2);
    let key = Key { asker: local.asker, number: local.number };
    let request = Ask::Jig(Box::new(c::Ask::Message { project: act.project, task: act.target, words: act.words }));
    state
        .sending
        .insert(key, Sending::Message { called: act.called, number: act.number, target: act.target })
        .expect("admitted call has a request slot");
    out.push(Out::Client { event: Event::Send { key, name: Some(name), request } });
}

fn refusal_words(refusal: &c::Refusal, limits: &Limits) -> Box<[u8]> {
    let book = render::document::phrasebook(limits.text);
    let mut measure = Text::measure();
    render::acts::refusal(refusal, &book, &mut measure);
    let mut out = Text::writing_exact(measure);
    render::acts::refusal(refusal, &book, &mut out);
    out.finish()
}

fn other_outcome(
    outcome: &Outcome,
    tool: &'static Tool,
    json: bool,
    limits: &Limits,
    diagnostic_prefix: &[u8],
) -> jig::Printed {
    let request = Ask::Family { scope: c::Scope::Own, record: family(Box::default()) };
    let operation = render::outcome::Operation::for_call(&request, tool);
    render::outcome::print(&operation, outcome, json, None, limits, diagnostic_prefix)
}

fn refuse_row(called: Called, number: u32, why: &[u8], out: &mut Queue<Out>) {
    let number = Decimal::of(u64::from(number));
    fail(called, &concat(&[b"row ", number.as_bytes(), why]), 2, out);
}

fn fail(called: Called, words: &[u8], status: u8, out: &mut Queue<Out>) {
    let printed = render::failure(words, called.json, status);
    finish(called, printed, out);
}
