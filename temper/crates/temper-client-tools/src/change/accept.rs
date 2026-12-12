//! Accept an offer of a person's chat (temper/docs/design/client/ctl/areas.md, area 6).
use crate::{
    jig::{
        self,
        call::{Call, number, value},
        render::{self, Text},
        runner::{Called, Out},
        table::{
            Keyed, Kind,
            Occurs::{Optional, Required},
            Reach, Tool, flag, positional, switch,
        },
    },
    root::Limits,
};
use alloc::{boxed::Box, collections::BTreeMap};
use jig_client::{Ask, Client, Event, Handle, Key, Outcome, Readable, Readout, Told, contract as c};
use skein_lib::{Env, Queue};
use temper_client_domain_forge::{forge, owner::Owner};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

pub const ROW: Tool = Tool {
    name: b"task accept",
    line: b"Accept an offer of your chat",
    prints: b"`landing: task C`, the change opened or updated from the offer; a refusal names why it was not accepted",
    result: b"offer_landing",
    forms: &[&[
        positional(b"task", b"TASK", Kind::NumberRange { min: 1, max: u64::MAX }, Required, b"The copy holder"),
        positional(
            b"offer",
            b"OFFER",
            Kind::NumberRange { min: 1, max: 4_294_967_295 },
            Required,
            b"The offer's number",
        ),
        flag(b"budget", b"AMOUNT", Kind::Amount, Optional, b"A separate budget for the change; or --as-allowed"),
        switch(b"as-allowed", b"Take what your role allows instead of a named budget"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 6,
    notes: b"Give either --budget or --as-allowed. A replay under the same key answers the first.\n",
};

#[derive(Debug)]
pub(crate) struct Accepts {
    waiting: BTreeMap<u32, Called>,
    reading: BTreeMap<Handle, Called>,
    pending: BTreeMap<Key, Pending>,
    pub(crate) json: bool,
}
#[derive(Debug)]
struct Pending {
    request: w::AcceptOffer,
    called: Option<Called>,
}
impl Accepts {
    pub(crate) fn new() -> Self {
        Self { waiting: BTreeMap::new(), reading: BTreeMap::new(), pending: BTreeMap::new(), json: false }
    }
    pub(crate) fn calls(&self) -> usize {
        self.waiting.len().saturating_add(self.reading.len()).saturating_add(self.pending.len())
    }
}
pub(crate) fn owns(call: &Call) -> bool {
    let name = crate::table::TOOLS.get(usize::from(call.tool)).expect("parsed tool").name;
    name == ROW.name
}
fn fail(called: Called, why: &[u8], out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed: render::failure(why, called.json, 1) });
}
pub(crate) fn call(state: &mut Accepts, client: &Client, env: &Env<Limits>, called: Called, out: &mut Queue<Out>) {
    if called.value.is_some() || jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools).is_err() {
        fail(called, b"invalid task accept call", out);
        return;
    }
    if value(&called.call, 2).is_some() == value(&called.call, 3).is_some() {
        fail(called, b"task accept needs either --budget AMOUNT or --as-allowed", out);
    } else {
        state.waiting.insert(called.call_number, called);
        ready(state, client, env, out);
    }
}
fn ask(request: &w::AcceptOffer, limits: &Limits) -> Option<Ask> {
    let bounds = forge::wire_limits(&limits.domain.forge)?;
    let record = w::Requesting { request: w::Request::AcceptOffer(request.clone()) };
    Some(Ask::Family {
        scope: c::Scope::Project(request.project),
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&bounds).ok()?,
        },
    })
}
pub(crate) fn ready(state: &mut Accepts, client: &Client, env: &Env<Limits>, out: &mut Queue<Out>) {
    let Some(me) = crate::forge::me(client) else { return };
    for _ in 0..state.waiting.len() {
        let Some((_, called)) = state.waiting.pop_first() else { break };
        if let [project] = me.projects.as_slice() {
            send(state, client, env, called, project.project, out);
        } else {
            let task = number(&called.call, 0).expect("copy holder");
            let handle = Handle { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32) | 1 };
            state.reading.insert(handle, called);
            out.push(Out::Client { event: Event::Read { handle, read: Readable::Jig(c::Read::Task { task }) } });
        }
    }
}
fn budget(call: &Call, at: usize) -> w::OpenBudget {
    match number(call, at) {
        Some(amount) => w::OpenBudget::Amount(w::OpenAmount { amount }),
        None => w::OpenBudget::AsAllowed,
    }
}
fn send(state: &mut Accepts, client: &Client, env: &Env<Limits>, called: Called, project: u32, out: &mut Queue<Out>) {
    let call = &called.call;
    let request = w::AcceptOffer {
        project,
        task: number(call, 0).expect("copy holder"),
        offer: u32::try_from(number(call, 1).expect("offer number")).expect("bounded offer number"),
        budget: budget(call, 2),
    };
    let Some(sent) = ask(&request, &env.limits) else {
        fail(called, b"task accept past the forge's bounds", out);
        return;
    };
    let key = jig::key::local(Owner::Forge.asker(), called.call_number);
    assert!(client.pending(key).is_none(), "unique call number");
    let name = Some(crate::key::engine(call.key.as_ref().expect("accept requires key")));
    state.pending.insert(key, Pending { request, called: Some(called) });
    out.push(Out::Client { event: Event::Send { key, name, request: sent } });
}
pub(crate) fn told(state: &mut Accepts, client: &Client, env: &Env<Limits>, told: &Told, out: &mut Queue<Out>) {
    match told {
        Told::Kept { key, request } => {
            let Ask::Family { record, .. } = request else { return };
            if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
                return;
            }
            let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
            let Some(request) = wire::decode_requesting(&record.bytes, &bounds) else { return };
            let w::Request::AcceptOffer(request) = request.request else { return };
            state.pending.insert(*key, Pending { request, called: None });
        }
        Told::Answered { key, outcome } => {
            let Some(pending) = state.pending.remove(key) else { return };
            let json = match &pending.called {
                Some(called) => called.json,
                None => state.json,
            };
            let printed = print(&pending, client, outcome, json, &env.limits);
            match pending.called {
                Some(called) => out.push(Out::Printed { number: called.number, printed }),
                None => out.push(Out::Kept { line: if printed.status == 0 { printed.stdout } else { printed.stderr } }),
            }
        }
        Told::Page { handle, page } => {
            let Some(called) = state.reading.remove(handle) else { return };
            let project = if let Readout::Jig(c::ReadResult::Value(document)) = page {
                match render::read_task(document) {
                    Some((task, _)) => Some(task.project),
                    None => None,
                }
            } else {
                None
            };
            if let Some(project) = project {
                send(state, client, env, called, project, out);
            } else {
                let mut measure = Text::measure();
                let task = number(&called.call, 0).expect("copy holder");
                let reason = w::LandRefused { task, offer: 0, reason: w::LandRefusal::NoCopy };
                accept_words(&reason, b"", &mut measure);
                let mut text = Text::writing_exact(measure);
                accept_words(&reason, b"", &mut text);
                out.push(Out::Printed {
                    number: called.number,
                    printed: render::failure(&text.finish(), called.json, 2),
                });
            }
        }
        Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Pending { .. }
        | Told::Text { .. }
        | Told::Link { .. }
        | Told::Dropped { .. } => {}
    }
}
fn project_name<'a>(p: &'a Pending, client: &'a Client) -> &'a [u8] {
    if let Some(me) = crate::forge::me(client) {
        for project in &me.projects {
            if project.project == p.request.project {
                return project.name.bytes();
            }
        }
    }
    b"(no longer offered)"
}
fn core_refused(tool: &Tool, why: &c::Refusal, json: bool, limits: &Limits) -> jig::Printed {
    let book = render::document::phrasebook(limits.tools.text);
    let mut measure = Text::measure();
    measure.put(b"temper ctl: ");
    measure.put(tool.name);
    measure.put(b": ");
    render::acts::refusal(why, &book, &mut measure);
    let mut out = Text::writing_exact(measure);
    out.put(b"temper ctl: ");
    out.put(tool.name);
    out.put(b": ");
    render::acts::refusal(why, &book, &mut out);
    render::failure(&out.finish(), json, 2)
}
fn opened(task: u64, prefix: &[u8], goals: &[u64], after: Option<u64>, json: bool, limits: &Limits) -> jig::Printed {
    let bytes = if json {
        let bounds = skein_json::writer::Limits { depth: 2, length: limits.tools.text };
        let mut measure = skein_json::writer::Encoder::measure(&bounds);
        opened_json(task, goals, after, &mut measure);
        let Ok(length) = measure.measured() else { return render::failure(b"result limit", json, 1) };
        let mut out = skein_json::writer::Encoder::write(length, &bounds);
        opened_json(task, goals, after, &mut out);
        render::outcome::newline(&out.finish())
    } else {
        let mut measure = Text::measure();
        opened_text(task, prefix, goals, after, &mut measure);
        let mut out = Text::writing_exact(measure);
        opened_text(task, prefix, goals, after, &mut out);
        out.finish()
    };
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::new([]) }
}
fn opened_text(task: u64, prefix: &[u8], goals: &[u64], after: Option<u64>, out: &mut Text) {
    named_number(out, prefix, task);
    if !goals.is_empty() {
        out.put(b", goals");
        for goal in goals {
            named_number(out, b" ", *goal);
        }
    }
    if let Some(change) = after {
        named_number(out, b", once change ", change);
        out.put(b" lands");
    }
    out.put(b"\n");
}
fn opened_json(task: u64, goals: &[u64], after: Option<u64>, out: &mut skein_json::writer::Encoder) {
    out.object_start();
    out.key(b"task");
    out.unsigned(task);
    if !goals.is_empty() {
        out.key(b"goals");
        out.array_start();
        for goal in goals {
            out.unsigned(*goal);
        }
        out.array_end();
    }
    if let Some(change) = after {
        out.key(b"after");
        out.unsigned(change);
    }
    out.object_end();
}
fn print(p: &Pending, client: &Client, outcome: &Outcome, json: bool, limits: &Limits) -> jig::Printed {
    let request = ask(&p.request, limits).expect("validated request");
    let tool = &ROW;
    let mut operation = render::outcome::Operation::for_call(&request, tool);
    operation.word = tool.name;
    if let Outcome::Answered(jig_client::Answered::Family(record)) = outcome {
        if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
            return render::failure(b"task accept answer decoding failed", json, 1);
        }
        let bounds = forge::wire_limits(&limits.domain.forge).expect("checked limits");
        let mut reader = skein_lib::Reader::new(&record.bytes);
        let Ok(answer) = w::Answer::decode(&bounds, &mut reader) else {
            return render::failure(b"task accept answer decoding failed", json, 1);
        };
        if !reader.is_empty() {
            return render::failure(b"task accept answer decoding failed", json, 1);
        }
        if let w::Outcome::OfferLanding(row) = &answer.outcome {
            return opened(row.task, b"landing: task ", &[], None, json, limits);
        }
        if let w::Outcome::OfferStarted(row) = &answer.outcome {
            let prefix = if row.goals.is_empty() { b"started: task ".as_slice() } else { b"started: milestone " };
            return opened(row.task, prefix, row.goals.as_slice(), row.after, json, limits);
        }
        if let w::Outcome::WorkRefused(row) = &answer.outcome {
            return render::failure(&row.words, json, 2);
        }
        if let w::Outcome::LandRefused(why) = &answer.outcome {
            let mut measure = Text::measure();
            accept_words(why, project_name(p, client), &mut measure);
            let mut text = Text::writing_exact(measure);
            accept_words(why, project_name(p, client), &mut text);
            return render::failure(&text.finish(), json, 2);
        }
        if let Some(forge::Answer::CoreRefused(why)) =
            forge::answer(&limits.domain, &jig_client::Answered::Family(record.clone()))
        {
            return core_refused(tool, &why, json, limits);
        }
        if let w::Outcome::Unknown = &answer.outcome {
            return render::outcome::print(
                &operation,
                &Outcome::Unknown,
                json,
                None,
                &limits.tools,
                &crate::root::SHELL_PARTS,
            );
        }
        return render::failure(b"unexpected task accept answer", json, 1);
    }
    if let Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused { refusal, .. })) = outcome {
        return core_refused(tool, refusal, json, limits);
    }
    render::outcome::print(&operation, outcome, json, None, &limits.tools, &crate::root::SHELL_PARTS)
}

fn named_number(out: &mut Text, name: &[u8], number: u64) {
    out.put(name);
    out.number(number);
}

fn accept_words(why: &w::LandRefused, project: &[u8], out: &mut Text) {
    let offer = u64::from(why.offer);
    match &why.reason {
        w::LandRefusal::NoCopy => {
            named_number(out, b"task ", why.task);
            out.put(b" is no chat");
        }
        w::LandRefusal::Ended => {
            named_number(out, b"task ", why.task);
            out.put(b" has ended");
        }
        w::LandRefusal::NotRequester(value) => {
            named_number(out, b"only person ", value.person);
            named_number(out, b" accepts task ", why.task);
            out.put(b"'s offers");
        }
        w::LandRefusal::NoOffer => {
            named_number(out, b"task ", why.task);
            named_number(out, b" has made no offer ", offer);
        }
        w::LandRefusal::Superseded(value) => {
            named_number(out, b"offer ", offer);
            named_number(out, b" is superseded by offer ", u64::from(value.newest));
        }
        w::LandRefusal::Retired => {
            named_number(out, b"offer ", offer);
            out.put(b" is retired: its base moved");
        }
        w::LandRefusal::DelegateNotAccepted => {
            named_number(out, b"offer ", offer);
            out.put(b" is a delegate exit's offer and isn't accepted by this build yet");
        }
        w::LandRefusal::Landing(value) => {
            named_number(out, b"offer ", offer);
            named_number(out, b" is already accepted: change ", value.task);
            out.put(b" is landing");
        }
        w::LandRefusal::Landed => {
            named_number(out, b"offer ", offer);
            out.put(b" has landed");
        }
        w::LandRefusal::NotLanded => {
            named_number(out, b"offer ", offer);
            out.put(b"'s change ended without landing");
        }
        w::LandRefusal::Started(value) => {
            named_number(out, b"offer ", offer);
            named_number(out, b" started task ", value.task);
        }
        w::LandRefusal::Words(value) => out.put(&value.words),
        w::LandRefusal::HeadMoved(value) => {
            named_number(out, b"offer ", offer);
            named_number(out, b" is superseded: change ", value.change);
            out.put(b" moved");
        }
        w::LandRefusal::Busy(value) => {
            named_number(out, b"task ", why.task);
            named_number(out, b"'s change ", value.change);
            out.put(b" is still landing");
        }
        w::LandRefusal::WayNotExit(value) => {
            out.put(b"way `");
            out.put(&value.way);
            out.put(b"` is no longer an exit in ");
            out.put(project);
            out.put(b"; its exits: ");
            if value.exits.is_empty() {
                out.put(b"none");
            }
            let mut separator = b"".as_slice();
            for exit in &value.exits {
                out.put(separator);
                out.put(exit);
                separator = b", ";
            }
            again_words(value.again, out);
        }
        w::LandRefusal::RecipeChanged(value) => {
            out.put(b"way `");
            out.put(&value.way);
            named_number(out, b"` changed at revision ", value.current_revision);
            named_number(out, b" since offer ", offer);
            named_number(out, b" was made at revision ", value.offered_revision);
            again_words(value.again, out);
        }
    }
}

fn again_words(again: Option<u32>, out: &mut Text) {
    if let Some(number) = again {
        named_number(out, b"; offer ", u64::from(number));
        out.put(b" stands for the same commit");
    }
}
