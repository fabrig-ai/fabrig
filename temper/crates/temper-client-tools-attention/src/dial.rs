//! A party's project dials (temper/docs/design/client/ctl/tools-acts.md, 1; tools-reads.md, 1).
mod print;

use crate::{family, finish, forge_answer, jig, watch};
use alloc::boxed::Box;
use jig::{
    Limits,
    call::{Call, Value, value},
    render,
    runner::{Called, Out},
    table::{
        Argument, Keyed, Kind,
        Occurs::{Optional, Required},
        Reach, Tool, flag, positional,
    },
};
use jig_client::{Answered, Ask, Client, Event, Handle, Key, Latest, Outcome, State, Told, Why, contract as c};
use skein_lib::{List, Map, Queue, bytes::concat};
use temper_client_domain_forge::{forge, key::TOOLS, owner::Owner};
use temper_client_protocol_wire::{self as wire, v1 as w};

const PROJECT: Argument =
    flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"A project listed by me");
pub const SHOW: Tool = Tool {
    name: b"dial show",
    line: b"Read your dial positions",
    prints: b"One `PROJECT POSITION` line per project, in me's order",
    result: b"dials",
    forms: &[&[Argument { occurs: Optional, ..PROJECT }]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"Omit --project to show every project listed by me. A project with no dial row shows as-set.\n",
};
pub const SET: Tool = Tool {
    name: b"dial set",
    line: b"Set your dial position on a project",
    prints: b"`dial: PROJECT POSITION` once answered, even if it was already set",
    result: b"dial",
    forms: &[&[
        PROJECT,
        positional(b"position", b"POSITION", Kind::Literal, Required, b"hands-on, as-set or hands-off"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Act,
    area: 1,
    notes: b"Changes only your dial for that project.\n",
};

#[derive(Debug)]
pub struct Dials {
    waiting: Queue<Waiting>,
    watching: Map<Handle, Showing>,
    sending: Map<Key, Setting>,
}

#[derive(Debug)]
struct Waiting {
    called: Called,
    position: Option<w::ReachDial>,
}

#[derive(Debug)]
struct Dial {
    number: u32,
    name: Box<[u8]>,
    position: w::ReachDial,
}

#[derive(Debug)]
struct Showing {
    called: Called,
    dials: List<Dial>,
}

#[derive(Debug)]
struct Setting {
    called: Called,
    dial: Dial,
}

impl Dials {
    #[must_use]
    pub fn new(rows: u32) -> Self {
        Self {
            waiting: Queue::with_capacity(rows),
            watching: Map::with_capacity(rows),
            sending: Map::with_capacity(rows),
        }
    }

    #[must_use]
    pub fn calls(&self) -> usize {
        skein_lib::usize_of(self.waiting.len())
            .saturating_add(skein_lib::usize_of(self.watching.len()))
            .saturating_add(skein_lib::usize_of(self.sending.len()))
    }
}

#[must_use]
pub fn owns(name: &[u8]) -> bool {
    name == SHOW.name || name == SET.name
}

pub fn call(
    state: &mut Dials,
    me: Option<&c::Me>,
    limits: &Limits,
    table: &[&Tool],
    called: Called,
    out: &mut Queue<Out>,
) {
    if jig::argv::check(table, &called.call, limits).is_err() {
        fail(called, b"invalid dial call", 1, out);
        return;
    }
    let position = if table.get(usize::from(called.call.tool)).expect("parsed tool").name == SET.name {
        let Some(Value::Text(words)) = value(&called.call, 1) else { unreachable!("checked position argument") };
        let Some(position) = position(words) else {
            let why = concat(&[words, b" is no dial position: write hands-on, as-set or hands-off"]);
            fail(called, &why, 2, out);
            return;
        };
        Some(position)
    } else {
        None
    };
    state.waiting.push(Waiting { called, position });
    ready(state, me, out);
}

fn position(words: &[u8]) -> Option<w::ReachDial> {
    if words == b"hands-on" {
        Some(w::ReachDial::HandsOn)
    } else if words == b"as-set" {
        Some(w::ReachDial::AsSet)
    } else if words == b"hands-off" {
        Some(w::ReachDial::HandsOff)
    } else {
        None
    }
}

pub fn ready(state: &mut Dials, me: Option<&c::Me>, out: &mut Queue<Out>) {
    let Some(me) = me else { return };
    for _ in 0..state.waiting.len() {
        let Waiting { called, position } = state.waiting.pop().expect("counted waiting calls");
        let project = if value(&called.call, 0).is_some() {
            let Some(project) = member(&called.call, me) else {
                fail(called, b"unknown project", 2, out);
                continue;
            };
            Some(project)
        } else {
            None
        };
        if let Some(position) = position {
            let mut dial = project.expect("dial set requires --project");
            dial.position = position;
            prepare(state, Setting { called, dial }, out);
        } else {
            show(state, called, project, me, out);
        }
    }
}

fn member(call: &Call, me: &c::Me) -> Option<Dial> {
    let number = jig::runner::reads::project(call, me)?;
    // The common resolver accepts a number without testing membership.
    for project in &me.projects {
        if project.project == number {
            return Some(project_dial(project));
        }
    }
    None
}

fn project_dial(project: &c::MeProject) -> Dial {
    Dial { number: project.project, name: Box::from(project.name.bytes()), position: w::ReachDial::AsSet }
}

fn prepare(state: &mut Dials, setting: Setting, out: &mut Queue<Out>) {
    let project = setting.dial.number;
    let request = w::Request::SetDial(w::SetDial { project, position: setting.dial.position.clone() });
    let record = family(wire::requesting(&w::Requesting { request }));
    let key = jig::key::local(Owner::Forge.asker(), setting.called.call_number);
    let name = jig::key::named(TOOLS, setting.called.call.key.as_ref().expect("checked dial set key"));
    state.sending.insert(key, setting).expect("admitted call has a request slot");
    out.push(Out::Client {
        event: Event::Send {
            key,
            name: Some(name),
            request: Ask::Family { scope: c::Scope::Project(project), record },
        },
    });
}

fn show(state: &mut Dials, called: Called, project: Option<Dial>, me: &c::Me, out: &mut Queue<Out>) {
    let dials = if let Some(dial) = project {
        List::from_boxed(Box::new([dial]))
    } else {
        let mut dials = List::with_capacity(me.projects.len());
        for project in &me.projects {
            dials.push(project_dial(project)).expect("counted projects");
        }
        dials
    };
    let handle = Handle { asker: Owner::Forge.asker(), number: u64::from(called.call_number) << 32_u32 };
    state.watching.insert(handle, Showing { called, dials }).expect("admitted call has a watch slot");
    out.push(Out::Client { event: Event::Watch { handle, subject: watch(c::Scope::Own, w::Watch::Dial) } });
}

pub fn told(
    state: &mut Dials,
    client: &Client,
    forge_limits: forge::Limits,
    limits: &Limits,
    parts: &dyn render::Parts,
    told: &Told,
    out: &mut Queue<Out>,
) {
    match told {
        Told::Changed { handle } => latest(state, client, forge_limits, limits, *handle, out),
        Told::Ended { handle, why } => {
            if let Some(showing) = state.watching.remove(handle) {
                out.push(Out::Client { event: Event::Unwatch { handle: *handle } });
                let (words, status): (&[u8], u8) = match why {
                    Why::Unknown | Why::SubjectEnded => (b"unknown", 2),
                    Why::NotAllowed => (b"not_allowed", 2),
                    Why::SignedOut => (b"signed out", 1),
                    Why::NotServed => (b"version not served", 1),
                    Why::Limit => (b"watch table limit", 1),
                };
                fail(showing.called, words, status, out);
            }
        }
        Told::Answered { key, outcome } => {
            if let Some(setting) = state.sending.remove(key) {
                let printed = answer(&setting, outcome, forge_limits, limits, parts);
                finish(setting.called, printed, out);
            }
        }
        Told::Page { .. }
        | Told::Link { .. }
        | Told::Pending { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Text { .. } => {}
    }
}

fn latest(
    state: &mut Dials,
    client: &Client,
    forge_limits: forge::Limits,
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
    let mut showing = state.watching.remove(&handle).expect("checked dial watch");
    out.push(Out::Client { event: Event::Unwatch { handle } });
    if let Some(Latest::Family(record)) = doc.latest
        && record.family == wire::FORGE
        && record.version == wire::CLIENT_VERSION
        && let Some(bounds) = forge::wire_limits(&forge_limits)
        && let Some(document) = wire::decode_dials(&record.bytes, &bounds)
    {
        for dial in showing.dials.iter_mut() {
            for row in &document.rows {
                if row.project == dial.number {
                    dial.position = row.position.clone();
                    break;
                }
                if row.project > dial.number {
                    break;
                }
            }
        }
        let printed = print::dials(showing.dials.as_slice(), print::Layout::Show, showing.called.json, limits);
        finish(showing.called, printed, out);
    } else {
        fail(showing.called, b"invalid dial document", 1, out);
    }
}

fn answer(
    setting: &Setting,
    outcome: &Outcome,
    forge_limits: forge::Limits,
    limits: &Limits,
    parts: &dyn render::Parts,
) -> jig::Printed {
    let json = setting.called.json;
    if let Outcome::Answered(Answered::Family(_)) = outcome {
        let answer = forge_answer(outcome, forge_limits);
        if answer == Some(w::Outcome::Dial) {
            return print::dials(core::slice::from_ref(&setting.dial), print::Layout::Set, json, limits);
        }
        if answer == Some(w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge })) {
            return render::failure(b"dial set: your dials are full", json, 2);
        }
        if answer != Some(w::Outcome::Unknown) {
            return render::failure(b"invalid dial set answer", json, 1);
        }
        return other_outcome(&Outcome::Unknown, json, limits, parts);
    }
    if let Outcome::Answered(Answered::Jig(c::Answer::Done(_))) = outcome {
        return render::failure(b"invalid dial set answer", json, 1);
    }
    other_outcome(outcome, json, limits, parts)
}

fn other_outcome(outcome: &Outcome, json: bool, limits: &Limits, parts: &dyn render::Parts) -> jig::Printed {
    let request = Ask::Family { scope: c::Scope::Own, record: family(Box::default()) };
    let operation = render::outcome::Operation::for_call(&request, &SET);
    render::outcome::print(&operation, outcome, json, None, limits, parts)
}

fn fail(called: Called, words: &[u8], status: u8, out: &mut Queue<Out>) {
    let printed = render::failure(words, called.json, status);
    finish(called, printed, out);
}
