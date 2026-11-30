//! Chat leases and standing offers (temper/docs/design/client/ctl/tools-acts.md, 1; tools-reads.md, 1).
use crate::{
    jig::{
        self,
        call::{Call, Project, Value, number, value},
        render::{self, Text},
        runner::{Called, Out},
        table::{
            Keyed, Kind,
            Occurs::{Optional, Required},
            Tool, flag, positional, switch,
        },
    },
    root::Limits,
};
use alloc::boxed::Box;
use jig_client::{
    Ask, Client, Event, Family, Handle, Key, Latest, Outcome, Readable, Readout, State, Told, Watchable, contract as c,
};
use skein_json::writer::{self, Encoder};
use skein_lib::{Env, Map, Queue, Reader};
use temper_client_domain_forge::{forge, owner::Owner};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

pub(crate) const ATTEND: Tool = Tool {
    name: b"chat attend",
    line: b"Attend your chat for 90 seconds, or leave it",
    prints: b"`attended: chat N` or `left: chat N`; unknown chat exits 2",
    result: b"chat-attendance",
    forms: &[&[
        positional(b"chat", b"CHAT", Kind::Number, Required, b"Your chat holding a copy"),
        switch(b"leave", b"Forget the lease instead of renewing it"),
    ]],
    keyed: Keyed::Never,
    area: 1,
    notes: b"Sends one request; it does not keep renewing the lease.\n",
};

pub(crate) const OFFERS: Tool = Tool {
    name: b"offer list",
    line: b"List the standing offers of your chats",
    prints: b"Each offer's chat, number, way, title, prompt and whether its chat is attended, newest last",
    result: b"offers",
    forms: &[&[flag(b"project", b"PROJECT", Kind::Project { empty: false }, Optional, b"Only chats in this project")]],
    keyed: Keyed::Never,
    area: 1,
    notes:
        b"Reads your newest 64 standing offers. With --project, shows only that project's rows from this document.\n",
};

#[derive(Debug)]
pub(crate) struct Attention {
    waiting: Queue<Called>,
    sent: Map<Key, (Called, w::Attend)>,
    watching: Map<Handle, Listing>,
    reading: Map<Handle, Filtering>,
}

#[derive(Debug)]
struct Listing {
    called: Called,
    project: Option<u32>,
}

#[derive(Debug)]
struct Filtering {
    called: Called,
    project: u32,
    offers: w::Offers,
    included: Map<u64, bool>,
    chat: u64,
}

impl Attention {
    pub(crate) fn new(rows: u32) -> Self {
        Self {
            waiting: Queue::with_capacity(rows),
            sent: Map::with_capacity(rows),
            watching: Map::with_capacity(rows),
            reading: Map::with_capacity(rows),
        }
    }

    pub(crate) fn calls(&self) -> usize {
        skein_lib::usize_of(self.waiting.len())
            .saturating_add(skein_lib::usize_of(self.sent.len()))
            .saturating_add(skein_lib::usize_of(self.watching.len()))
            .saturating_add(skein_lib::usize_of(self.reading.len()))
    }
}

fn name(call: &Call) -> &[u8] {
    crate::table::TOOLS.get(usize::from(call.tool)).expect("parsed tool").name
}

pub(crate) fn owns(call: &Call) -> bool {
    name(call) == ATTEND.name || name(call) == OFFERS.name
}

pub(crate) fn call(state: &mut Attention, client: &Client, env: &Env<Limits>, called: Called, out: &mut Queue<Out>) {
    if jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools).is_err() {
        let printed = render::failure(b"invalid chat attendance or offer list call", called.json, 1);
        finish(called, printed, out);
        return;
    }
    state.waiting.push(called);
    ready(state, client, env, out);
}

pub(crate) fn ready(state: &mut Attention, client: &Client, env: &Env<Limits>, out: &mut Queue<Out>) {
    let Some(me) = crate::forge::me(client) else { return };
    for _ in 0..state.waiting.len() {
        let called = state.waiting.pop().expect("counted waiting calls");
        let serial = u64::from(called.call_number) << 32_u32;
        let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
        if name(&called.call) == ATTEND.name {
            let call = w::Attend {
                chat: number(&called.call, 0).expect("checked chat number"),
                leave: value(&called.call, 1).is_some(),
            };
            let bytes = w::Requesting { request: w::Request::Attend(call.clone()) }
                .encode(&bounds)
                .expect("attendance request");
            let key = Key { asker: Owner::Forge.asker(), number: serial };
            state.sent.insert(key, (called, call)).expect("admitted call has a request slot");
            out.push(Out::Client {
                event: Event::Send {
                    key,
                    name: None,
                    request: Ask::Family { scope: c::Scope::Own, record: family(bytes) },
                },
            });
        } else {
            let Ok(project) = project(&called.call, me) else {
                let printed = render::failure(b"unknown project", called.json, 2);
                finish(called, printed, out);
                continue;
            };
            let bytes = w::Watching { watch: w::Watch::Offers }.encode(&bounds).expect("offers watch");
            let handle = Handle { asker: Owner::Forge.asker(), number: serial };
            state.watching.insert(handle, Listing { called, project }).expect("admitted call has a watch slot");
            out.push(Out::Client {
                event: Event::Watch {
                    handle,
                    subject: Watchable::Family {
                        scope: c::Scope::Own,
                        window: c::Window { rows: 0, after: None },
                        record: family(bytes),
                    },
                },
            });
        }
    }
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn project(call: &Call, me: &c::Me) -> Result<Option<u32>, ()> {
    match value(call, 0) {
        Some(Value::Project(Project::Number(project))) => Ok(Some(*project)),
        Some(Value::Project(Project::Name(name))) => {
            for project in &me.projects {
                if project.name.bytes() == name.as_ref() {
                    return Ok(Some(project.project));
                }
            }
            Err(())
        }
        None => Ok(None),
        Some(_) => unreachable!("checked project argument"),
    }
}

pub(crate) fn told(state: &mut Attention, client: &Client, env: &Env<Limits>, told: &Told, out: &mut Queue<Out>) {
    match told {
        Told::Answered { key, outcome } => {
            if let Some((called, call)) = state.sent.remove(key) {
                let printed = answer(&call, outcome, called.json, &env.limits);
                finish(called, printed, out);
            }
        }
        Told::Changed { handle } => latest(state, client, &env.limits, *handle, out),
        Told::Ended { handle, .. } => {
            if let Some(listing) = state.watching.remove(handle) {
                let printed = render::failure(b"offers watch ended", listing.called.json, 2);
                finish(listing.called, printed, out);
            }
        }
        Told::Page { handle, page } => {
            if let Some(mut filtering) = state.reading.remove(handle) {
                match included(page, filtering.chat, filtering.project) {
                    Ok(include) => {
                        filtering.included.insert(filtering.chat, include).expect("one entry per offered chat");
                        filter(state, filtering, &env.limits, out);
                    }
                    Err(()) => {
                        let printed = render::failure(b"could not read the offer's chat", filtering.called.json, 2);
                        finish(filtering.called, printed, out);
                    }
                }
            }
        }
        Told::Link { .. } | Told::Pending { .. } | Told::Kept { .. } | Told::Dropped { .. } | Told::Text { .. } => {}
    }
}

fn answer(call: &w::Attend, outcome: &Outcome, json: bool, limits: &Limits) -> jig::Printed {
    match outcome {
        Outcome::Answered(jig_client::Answered::Family(record))
            if record.family == wire::FORGE && record.version == wire::CLIENT_VERSION =>
        {
            let bounds = forge::wire_limits(&limits.domain.forge).expect("checked limits");
            let mut reader = Reader::new(&record.bytes);
            if let Ok(answer) = w::Answer::decode(&bounds, &mut reader)
                && reader.is_empty()
            {
                if answer.outcome == w::Outcome::Attended {
                    return attendance(call, json, limits);
                }
                if answer.outcome == w::Outcome::Unknown {
                    return render::failure(b"unknown chat", json, 2);
                }
            }
            render::failure(b"invalid attendance answer", json, 1)
        }
        Outcome::Answered(_)
        | Outcome::Full { .. }
        | Outcome::Unknown
        | Outcome::Held
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::NotKept
        | Outcome::Unsent
        | Outcome::Lost => {
            let operation = render::outcome::Operation::for_call(
                &Ask::Family { scope: c::Scope::Own, record: family(Box::new([])) },
                &ATTEND,
            );
            render::outcome::print(&operation, outcome, json, None, &limits.tools, crate::root::DIAGNOSTIC_PREFIX)
        }
    }
}

fn latest(state: &mut Attention, client: &Client, limits: &Limits, handle: Handle, out: &mut Queue<Out>) {
    if !state.watching.contains_key(&handle) {
        return;
    }
    let Some(document) = client.document(handle) else { return };
    if (document.state == State::Opening || document.state == State::Behind) && document.latest.is_none() {
        return;
    }
    let listing = state.watching.remove(&handle).expect("checked offers watch");
    out.push(Out::Client { event: Event::Unwatch { handle } });
    let Some(offers) = decode_offers(document.latest, limits) else {
        let printed = render::failure(b"invalid offers document", listing.called.json, 1);
        finish(listing.called, printed, out);
        return;
    };
    match listing.project {
        None => {
            let printed = print_offers(&offers, None, listing.called.json, limits);
            finish(listing.called, printed, out);
        }
        Some(project) => filter(
            state,
            Filtering {
                called: listing.called,
                project,
                included: Map::with_capacity(offers.rows.len()),
                offers,
                chat: 0,
            },
            limits,
            out,
        ),
    }
}

fn decode_offers(latest: Option<&Latest>, limits: &Limits) -> Option<w::Offers> {
    let Some(Latest::Family(record)) = latest else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let bounds = forge::wire_limits(&limits.domain.forge)?;
    let mut reader = Reader::new(&record.bytes);
    let offers = w::Offers::decode(&bounds, &mut reader).ok()?;
    reader.is_empty().then_some(offers)
}

fn filter(state: &mut Attention, mut filtering: Filtering, limits: &Limits, out: &mut Queue<Out>) {
    for row in &filtering.offers.rows {
        if !filtering.included.contains_key(&row.chat) {
            let task = row.chat;
            let serial = (u64::from(filtering.called.call_number) << 32_u32)
                | u64::from(filtering.included.len().saturating_add(1));
            let handle = Handle { asker: Owner::Forge.asker(), number: serial };
            filtering.chat = task;
            state.reading.insert(handle, filtering).expect("admitted call has a read slot");
            out.push(Out::Client { event: Event::Read { handle, read: Readable::Jig(c::Read::Task { task }) } });
            return;
        }
    }
    let printed = print_offers(&filtering.offers, Some(&filtering.included), filtering.called.json, limits);
    finish(filtering.called, printed, out);
}

fn included(page: &Readout, chat: u64, project: u32) -> Result<bool, ()> {
    match page {
        Readout::Jig(c::ReadResult::Value(value)) => match render::read_task(value) {
            Some((task, _)) if task.chip.task == chat => Ok(task.project == project),
            Some(_) | None => Err(()),
        },
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown | c::ReadNone::Gone)) => Ok(false),
        Readout::Jig(_) | Readout::Family { .. } | Readout::Limit | Readout::NotServed { .. } => Err(()),
    }
}

fn attendance(call: &w::Attend, json: bool, limits: &Limits) -> jig::Printed {
    let bytes = if json {
        let bounds = writer::Limits { depth: 1, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        attendance_json(call, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"attendance result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        attendance_json(call, &mut out);
        out.finish()
    } else {
        let action = if call.leave { b"left: chat ".as_slice() } else { b"attended: chat ".as_slice() };
        let chat = skein_lib::Decimal::of(call.chat);
        skein_lib::bytes::concat(&[action, chat.as_bytes(), b"\n"])
    };
    success(bytes)
}

fn attendance_json(call: &w::Attend, out: &mut Encoder) {
    out.object_start();
    out.key(b"chat");
    out.unsigned(call.chat);
    out.key(b"attended");
    out.boolean(!call.leave);
    out.object_end();
}

fn print_offers(offers: &w::Offers, only: Option<&Map<u64, bool>>, json: bool, limits: &Limits) -> jig::Printed {
    let bytes = if json {
        let bounds = writer::Limits { depth: 4, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        offers_json(offers, only, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"offers result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        offers_json(offers, only, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        offers_text(offers, only, &mut measure);
        let mut out = Text::writing_exact(measure);
        offers_text(offers, only, &mut out);
        out.finish()
    };
    success(bytes)
}

fn shown(only: Option<&Map<u64, bool>>, chat: u64) -> bool {
    match only {
        Some(chats) => chats.get(&chat) == Some(&true),
        None => true,
    }
}

fn offers_text(offers: &w::Offers, only: Option<&Map<u64, bool>>, out: &mut Text) {
    let mut any = false;
    for row in &offers.rows {
        if !shown(only, row.chat) {
            continue;
        }
        any = true;
        out.put(b"chat ");
        out.number(row.chat);
        out.put(b", offer ");
        out.number(u64::from(row.number));
        out.put(b", way: ");
        out.put(row.way.as_deref().unwrap_or(b"none"));
        out.put(b", attended: ");
        out.put(yes_no(row.attended));
        out.put(b": ");
        out.put(&row.title);
        out.put(b"\n");
        if let Some(prompt) = &row.prompt {
            out.put(prompt);
            out.put(b"\n");
        }
    }
    if !any {
        out.put(b"no standing offers\n");
    }
    if offers.cut {
        out.put(b"older offers omitted\n");
    }
}

pub(crate) fn yes_no(value: bool) -> &'static [u8] {
    if value { b"yes" } else { b"no" }
}

fn offers_json(offers: &w::Offers, only: Option<&Map<u64, bool>>, out: &mut Encoder) {
    out.object_start();
    out.key(b"rows");
    out.array_start();
    for row in &offers.rows {
        if !shown(only, row.chat) {
            continue;
        }
        out.object_start();
        out.key(b"chat");
        out.unsigned(row.chat);
        out.key(b"number");
        out.unsigned(u64::from(row.number));
        out.key(b"way");
        optional_text(row.way.as_deref(), out);
        out.key(b"title");
        out.string(&row.title);
        out.key(b"prompt");
        optional_text(row.prompt.as_deref(), out);
        out.key(b"attended");
        out.boolean(row.attended);
        out.object_end();
    }
    out.array_end();
    out.key(b"cut");
    out.boolean(offers.cut);
    out.object_end();
}

fn optional_text(value: Option<&[u8]>, out: &mut Encoder) {
    match value {
        Some(value) => out.string(value),
        None => out.null(),
    }
}

fn success(bytes: Box<[u8]>) -> jig::Printed {
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}

fn finish(called: Called, printed: jig::Printed, out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed });
}
