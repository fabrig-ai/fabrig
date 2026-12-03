//! Discover, start and move work (temper/docs/design/client/ctl/ways.md, 1, 2 and 4).
pub(crate) mod args;
mod printed;

use args::StartDoor;

use crate::{
    jig::{
        self,
        call::{Call, Project, Value, Values, number, value},
        render,
        runner::{Called, Out},
    },
    root::Limits,
};
use alloc::boxed::Box;
use jig_client::{Answered, Ask, Client, Event, Family, Handle, Key, Outcome, Readable, Readout, Told, contract as c};
use skein_lib::{Decimal, Duration, Env, List, Map, Queue, Reader, Time, bytes};
use temper_client_domain_forge::{forge, owner::Owner};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

#[derive(Debug)]
pub(crate) struct Ways {
    waiting: Map<u32, Called>,
    reading: Map<u32, Reading>,
    pending: Map<Key, Pending>,
    pub(crate) json: bool,
}
#[derive(Debug)]
struct Reading {
    called: Called,
    project: u32,
    subject: Subject,
}
#[derive(Debug)]
enum Subject {
    List,
    Milestone(u64),
    Catalog { command: StartDoor, unread: Option<Unread> },
}
#[derive(Debug)]
struct Unread {
    until: Time,
    retry: Option<Time>,
}
#[derive(Debug)]
struct Pending {
    action: Action,
    called: Option<Called>,
}
#[derive(Debug)]
enum Action {
    Start { door: Option<StartDoor>, project: u32 },
    Move,
}
pub(crate) struct Legacy {
    pub(crate) called: Called,
    pub(crate) milestone: Option<Readout>,
}
impl Ways {
    pub(crate) fn new(rows: u32) -> Self {
        // Pending includes kept requests, which have their own bound at the client.
        Self {
            waiting: Map::with_capacity(rows),
            reading: Map::with_capacity(rows),
            pending: Map::uncapped(),
            json: false,
        }
    }
    pub(crate) fn calls(&self) -> usize {
        usize::try_from(self.waiting.len().saturating_add(self.reading.len()).saturating_add(self.pending.len()))
            .expect("call counts fit")
    }
    pub(crate) fn next_deadline(&self) -> Option<Time> {
        let mut earliest: Option<Time> = None;
        for (_, reading) in &self.reading {
            if let Subject::Catalog { unread: Some(wait), .. } = &reading.subject {
                let next = wait.retry.unwrap_or(wait.until);
                earliest = Some(if let Some(at) = earliest { at.min(next) } else { next });
            }
        }
        earliest
    }
}
pub(crate) fn owns(call: &Call) -> bool {
    let row = args::row(call);
    args::door(row).is_some() || row.name == args::LIST.name || row.name == args::UPDATE.name
}

fn finish(called: Called, printed: jig::Printed, out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed });
}
fn fail(called: Called, why: &[u8], out: &mut Queue<Out>) {
    let answer = render::failure(why, called.json, 1);
    finish(called, answer, out);
}
fn usage(called: Called, why: jig::argv::Usage, out: &mut Queue<Out>) {
    let mut measure = skein_lib::Writer::measure(1024);
    if crate::table::refusal(why, &[], &mut measure).is_err() {
        fail(called, b"invalid way call", out);
        return;
    }
    let mut text = skein_lib::Writer::new(measure.written());
    crate::table::refusal(why, &[], &mut text).expect("measured usage");
    fail(called, &text.finish(), out);
}
pub(crate) fn call(
    state: &mut Ways,
    client: &Client,
    env: &Env<Limits>,
    called: Called,
    out: &mut Queue<Out>,
) -> Option<Legacy> {
    if called.value.is_some() {
        fail(called, b"invalid way call", out);
        return None;
    }
    if let Err(why) = jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools) {
        usage(called, why, out);
        return None;
    }
    if called.call.values.contains(&Some(Values::One(Value::Stdin))) {
        fail(called, b"text not loaded", out);
        return None;
    }
    if let Err(why) = args::check(&called.call) {
        usage(called, why, out);
        return None;
    }
    if args::template(&called.call) && args::milestone(&called.call).is_none() {
        return Some(Legacy { called, milestone: None });
    }
    if args::row(&called.call).name == args::UPDATE.name {
        let task = number(&called.call, 0).expect("parsed task");
        send(state, called, w::Request::MoveWork(w::MoveWork { task }), c::Scope::Deployment, &env.limits, out);
        return None;
    }
    state.waiting.insert(called.call_number, called).expect("bounded calls");
    ready(state, client, env, out);
    None
}
pub(crate) fn ready(state: &mut Ways, client: &Client, env: &Env<Limits>, out: &mut Queue<Out>) {
    let Some(me) = crate::forge::me(client) else { return };
    for _ in 0..state.waiting.len() {
        let Some((&key, _)) = state.waiting.first() else { break };
        let mut called = state.waiting.remove(&key).expect("waiting call");
        let Some(project) = jig::runner::reads::project(&called.call, me) else {
            fail(called, b"unknown project", out);
            continue;
        };
        let row = args::row(&called.call);
        let subject = if let Some(command) = args::door(row) {
            if args::named_way(&called.call) {
                start(state, called, command, project, &env.limits, out);
                continue;
            }
            match args::milestone(&called.call) {
                Some(task) => {
                    use jig::runner::acts::{print_failure, resolve_creation_template};
                    if let Err(why) = resolve_creation_template(&mut called.call, me) {
                        let printed = print_failure(why, called.json, &crate::root::Parts);
                        finish(called, printed, out);
                        continue;
                    }
                    Subject::Milestone(task)
                }
                None => Subject::Catalog { command, unread: None },
            }
        } else {
            Subject::List
        };
        let reading = Reading { called, project, subject };
        read(&reading, &env.limits, out);
        state.reading.insert(key, reading).expect("bounded calls");
    }
}
fn handle(prefix: u32) -> Handle {
    Handle { asker: Owner::Forge.asker(), number: (u64::from(prefix) << 32u32) | 1 }
}
fn read(reading: &Reading, limits: &Limits, out: &mut Queue<Out>) {
    let read = match reading.subject {
        Subject::Milestone(task) => Readable::Jig(c::Read::Task { task }),
        Subject::Catalog { .. } | Subject::List => {
            let bounds = forge::wire_limits(&limits.domain.forge).expect("checked limits");
            let record = w::Reading { read: w::Read::Ways(w::WaysRead { project: reading.project }) };
            Readable::Family {
                scope: c::Scope::Project(reading.project),
                window: c::Window { rows: 1, after: None },
                record: Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: record.encode(&bounds).expect("fixed Ways read"),
                },
            }
        }
    };
    out.push(Out::Client { event: Event::Read { handle: handle(reading.called.call_number), read } });
}
fn catalog(page: &Readout, limits: &Limits) -> Option<w::Ways> {
    let Readout::Family { family: wire::FORGE, record: Some(record) } = page else { return None };
    let bounds = forge::wire_limits(&limits.domain.forge)?;
    let mut reader = Reader::new(record);
    let ways = w::Ways::decode(&bounds, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    Some(ways)
}
fn how_unread(call: Option<&Call>, project: u32, me: Option<&c::Me>) -> Box<[u8]> {
    if let Some(call) = call
        && let Some(Value::Project(Project::Name(name))) = value(call, 0)
    {
        return bytes::concat(&[b"waiting: ", name, b"'s .temper/ has not been read yet"]);
    }
    if let Some(me) = me {
        for row in &me.projects {
            if row.project == project {
                return bytes::concat(&[b"waiting: ", row.name.bytes(), b"'s .temper/ has not been read yet"]);
            }
        }
    }
    bytes::concat(&[b"waiting: ", Decimal::of(u64::from(project)).as_bytes(), b"'s .temper/ has not been read yet"])
}

fn announce(reading: &Reading, client: &Client, until: Time, out: &mut Queue<Out>) {
    let reason = how_unread(Some(&reading.called.call), reading.project, crate::forge::me(client));
    let notice = render::failure(&reason, reading.called.json, 1);
    out.push(Out::WaitingForWays { call_number: reading.called.call_number, until, line: notice.stderr });
}
fn expired(reading: Reading, client: &Client, out: &mut Queue<Out>) {
    let reason = how_unread(Some(&reading.called.call), reading.project, crate::forge::me(client));
    fail(reading.called, &reason, out);
}
pub(crate) fn fire(state: &mut Ways, client: &Client, env: &Env<Limits>, out: &mut Queue<Out>) {
    let mut due = List::with_capacity(state.reading.len());
    for (key, reading) in &state.reading {
        if let Subject::Catalog { unread: Some(wait), .. } = &reading.subject
            && env.now >= wait.retry.unwrap_or(wait.until)
        {
            due.push(*key).expect("one timer per reading");
        }
    }
    for key in &due {
        let mut reading = state.reading.remove(key).expect("due reading");
        let Subject::Catalog { unread: Some(wait), .. } = &mut reading.subject else { unreachable!("due unread") };
        if env.now >= wait.until {
            expired(reading, client, out);
        } else {
            wait.retry = None;
            read(&reading, &env.limits, out);
            state.reading.insert(*key, reading).expect("bounded calls");
        }
    }
}

pub(crate) fn page(
    state: &mut Ways,
    client: &Client,
    env: &Env<Limits>,
    received: Handle,
    page: &Readout,
    out: &mut Queue<Out>,
) -> Option<Legacy> {
    let key = u32::try_from(received.number >> 32u32).expect("high half");
    if received != handle(key) {
        return None;
    }
    let mut reading = state.reading.remove(&key)?;
    if let Subject::Milestone(task) = reading.subject {
        if let Readout::Jig(c::ReadResult::Value(document)) = page
            && let Some((parent, _)) = render::read_task(document)
            && parent.chip.task == task
            && parent.project == reading.project
            && temper_client_domain_forge::milestones::is(&parent.chip)
            && parent.recipes.is_some()
        {
            if let Some(why) = args::way_conflict(&reading.called.call) {
                fail(reading.called, why, out);
            } else {
                start(state, reading.called, StartDoor::Goal, reading.project, &env.limits, out);
            }
            return None;
        }
        if let Some(why) = args::legacy_conflict(&reading.called.call) {
            fail(reading.called, why, out);
            return None;
        }
        return Some(Legacy { called: reading.called, milestone: Some(page.clone()) });
    }
    let Some(ways) = catalog(page, &env.limits) else {
        let answer = if let Readout::Family { .. } = page {
            render::failure(b"ways unavailable", reading.called.json, 1)
        } else {
            render::read(
                page,
                client,
                Handle { asker: crate::root::RUNNER.asker(), number: 0 },
                reading.called.json,
                &env.limits.tools,
                &crate::root::Parts,
            )
        };
        finish(reading.called, answer, out);
        return None;
    };
    let Subject::Catalog { command, unread } = &reading.subject else {
        let answer = printed::catalog(&ways, reading.called.json, &env.limits.tools);
        finish(reading.called, answer, out);
        return None;
    };
    if let Some(wait) = unread
        && env.now >= wait.until
    {
        expired(reading, client, out);
        return None;
    }
    let command = *command;
    match ways.state {
        w::WaysState::Unread => {
            let until = if let Some(unread) = unread {
                unread.until
            } else {
                let until = env.now.saturating_add(env.limits.tools.wait);
                announce(&reading, client, until, out);
                until
            };
            if env.now >= until {
                expired(reading, client, out);
            } else {
                let retry = env.now.saturating_add(Duration::from_secs(1)).min(until);
                reading.subject = Subject::Catalog { command, unread: Some(Unread { retry: Some(retry), until }) };
                state.reading.insert(key, reading).expect("bounded calls");
            }
        }
        w::WaysState::Stock if command == StartDoor::Goal || command == StartDoor::Milestone => {
            if let Some(why) = args::legacy_conflict(&reading.called.call) {
                fail(reading.called, why, out);
                return None;
            }
            return Some(Legacy { called: reading.called, milestone: None });
        }
        w::WaysState::Own(_) | w::WaysState::Stock => {
            if let Some(why) = args::way_conflict(&reading.called.call) {
                fail(reading.called, why, out);
            } else {
                start(state, reading.called, command, reading.project, &env.limits, out);
            }
        }
    }
    None
}

fn start(state: &mut Ways, called: Called, command: StartDoor, project: u32, limits: &Limits, out: &mut Queue<Out>) {
    let request = match args::request(&called.call, command, project) {
        Ok(request) => request,
        Err(why) => return usage(called, why, out),
    };
    let request = if command == StartDoor::Chat {
        w::Request::StartChat(w::StartChat {
            project,
            words: request.words,
            budget: request.budget,
            deadline: request.deadline,
            llm: request.llm,
            after: request.after,
        })
    } else {
        w::Request::StartWork(request)
    };
    send(state, called, request, c::Scope::Project(project), limits, out);
}
fn send(state: &mut Ways, called: Called, request: w::Request, scope: c::Scope, limits: &Limits, out: &mut Queue<Out>) {
    let action = action(&request, args::door(args::row(&called.call))).expect("way request");
    let bounds = forge::wire_limits(&limits.domain.forge).expect("checked limits");
    let Ok(bytes) = (w::Requesting { request }).encode(&bounds) else {
        fail(called, b"work request is past the wire's bounds", out);
        return;
    };
    let key = jig::key::local(Owner::Forge.asker(), called.call_number);
    let name = match &called.call.key {
        Some(name) => Some(crate::key::engine(name)),
        None => None,
    };
    let request = Ask::Family { scope, record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes } };
    state.pending.insert(key, Pending { action, called: Some(called) }).expect("bounded client requests");
    out.push(Out::Client { event: Event::Send { key, name, request } });
}
fn action(request: &w::Request, door: Option<StartDoor>) -> Option<Action> {
    if let w::Request::StartWork(work) = request {
        return Some(Action::Start { door, project: work.project });
    }
    if let w::Request::StartChat(chat) = request {
        return Some(Action::Start { door: Some(StartDoor::Chat), project: chat.project });
    }
    if let w::Request::MoveWork(_) = request {
        return Some(Action::Move);
    }
    None
}
pub(crate) fn told(state: &mut Ways, client: &Client, env: &Env<Limits>, told: &Told, out: &mut Queue<Out>) {
    if let Told::Kept { key, request: Ask::Family { record, .. } } = told
        && record.family == wire::FORGE
        && record.version == wire::CLIENT_VERSION
    {
        let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
        if let Some(record) = wire::decode_requesting(&record.bytes, &bounds)
            && let Some(action) = action(&record.request, None)
        {
            state.pending.insert(*key, Pending { action, called: None }).expect("bounded kept requests");
        }
    }
    if let Told::Answered { key, outcome } = told
        && let Some(pending) = state.pending.remove(key)
    {
        let json = match &pending.called {
            Some(called) => called.json,
            None => state.json,
        };
        let answer = answer(&pending, client, outcome, json, &env.limits);
        match pending.called {
            Some(called) => finish(called, answer, out),
            None => out.push(Out::Kept { line: if answer.status == 0 { answer.stdout } else { answer.stderr } }),
        }
    }
}
fn answer(pending: &Pending, client: &Client, outcome: &Outcome, json: bool, limits: &Limits) -> jig::Printed {
    if let Outcome::Answered(answered @ Answered::Family(record)) = outcome
        && record.family == wire::FORGE
        && record.version == wire::CLIENT_VERSION
    {
        let bounds = forge::wire_limits(&limits.domain.forge).expect("checked limits");
        let mut reader = Reader::new(&record.bytes);
        if let Ok(answer) = w::Answer::decode(&bounds, &mut reader)
            && reader.is_empty()
        {
            if let (Action::Start { door, .. }, w::Outcome::Started(started)) = (&pending.action, &answer.outcome) {
                let mut result = printed::started(*door, started, json, &limits.tools);
                if *door == Some(StartDoor::Goal)
                    && result.status == 0
                    && let Some(called) = &pending.called
                    && let Some(Value::Text(text)) = value(&called.call, 2)
                {
                    render::goal_title::warn(text, json, &mut result.stderr);
                }
                return result;
            }
            if let (Action::Move, w::Outcome::WorkMoved(moved)) = (&pending.action, &answer.outcome) {
                return printed::moved(moved.revision, json, &limits.tools);
            }
            if let w::Outcome::WorkRefused(refusal) = &answer.outcome {
                return printed::refused(&refusal.words, json, &limits.tools);
            }
            if let w::Outcome::Unknown = &answer.outcome {
                return printed::refused(b"unknown work or project", json, &limits.tools);
            }
            if let w::Outcome::Unread = &answer.outcome {
                let reason = if let Action::Start { project, .. } = &pending.action {
                    let call = match &pending.called {
                        Some(called) => Some(&called.call),
                        None => None,
                    };
                    how_unread(call, *project, crate::forge::me(client))
                } else {
                    Box::from(b".temper/ has not been read yet".as_slice())
                };
                return render::failure(&reason, json, 1);
            }
        }
        if let Some(forge::Answer::CoreRefused(why)) = forge::answer(&limits.domain, answered) {
            return printed::core_refused(action_name(&pending.action), &why, json, &limits.tools);
        }
        return render::failure(b"unexpected work answer", json, 1);
    }
    if let Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal, .. })) = outcome {
        return printed::core_refused(action_name(&pending.action), refusal, json, &limits.tools);
    }
    let mut operation = render::outcome::Operation::of(&Ask::Family {
        scope: c::Scope::Deployment,
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: Box::default() },
    });
    operation.word = action_name(&pending.action);
    render::outcome::print(
        &operation,
        outcome,
        json,
        crate::forge::me(client),
        &limits.tools,
        crate::root::DIAGNOSTIC_PREFIX,
    )
}
fn action_name(action: &Action) -> &'static [u8] {
    match action {
        Action::Start { door, .. } => printed::operation(*door),
        Action::Move => args::UPDATE.name,
    }
}
