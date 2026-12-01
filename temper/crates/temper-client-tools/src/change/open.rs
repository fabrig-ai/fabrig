//! Open a person's pushed branch (temper/docs/design/client/ctl/areas.md, area 6).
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
use alloc::{boxed::Box, collections::BTreeMap};
use jig_client::{Ask, Client, Event, Handle, Key, Outcome, Readable, Readout, Told, contract as c};
use skein_lib::{Env, Queue};
use temper_client_domain_forge::{forge, owner::Owner};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

pub const ROW: Tool = Tool {
    name: b"change open",
    line: b"Open a change from a branch you pushed",
    prints: b"`task N`, the change task made; a refusal names why nothing was made",
    result: b"change_open",
    forms: &[&[
        flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The project"),
        flag(b"repository", b"OWNER/NAME", Kind::Literal, Optional, b"Its repository; the project's only repository when absent"),
        flag(b"branch", b"BRANCH", Kind::Literal, Optional, b"Required: the source branch, 1 to 1024 bytes"),
        flag(b"at", b"COMMIT", Kind::Literal, Optional, b"40 or 64 hexadecimal digits; its head when taking the change when absent"),
        flag(b"into", b"BRANCH", Kind::Literal, Optional, b"The landing branch, 1 to 1024 bytes; the repository's default when absent"),
        flag(b"title", b"TEXT", Kind::Text, Optional, b"Required: the pull request's title, 1 to 256 bytes"),
        flag(b"body", b"TEXT", Kind::Text, Optional, b"The pull request's body after the opening line, 1 to 16384 bytes"),
        flag(b"budget", b"AMOUNT", Kind::Amount, Optional, b"What reviews, resolutions and repairs may spend; or --as-allowed"),
        switch(b"as-allowed", b"Take what your role allows instead of a named budget"),
    ]],
    keyed: Keyed::Required,
    area: 6,
    notes: b"Give --branch, --title, and either --budget or --as-allowed.\n--repository is OWNER/NAME. --at is sent lowercase.\nA replay under the same key answers the first. A change that fails later\nwas opened: read it with change show TASK.\n",
};
pub const ACCEPT: Tool = Tool {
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
    area: 6,
    notes: b"Give either --budget or --as-allowed. A replay under the same key answers the first.\n",
};

#[derive(Debug)]
enum Opening {
    Open(w::OpenChange),
    Accept(w::AcceptOffer),
}
impl Opening {
    fn project(&self) -> u32 {
        match self {
            Self::Open(value) => value.project,
            Self::Accept(value) => value.project,
        }
    }
    fn tool(&self) -> &'static Tool {
        match self {
            Self::Open(_) => &ROW,
            Self::Accept(_) => &ACCEPT,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Opens {
    waiting: BTreeMap<u32, Called>,
    reading: BTreeMap<Handle, Called>,
    pending: BTreeMap<Key, Pending>,
    pub(crate) json: bool,
}
#[derive(Debug)]
struct Pending {
    request: Opening,
    project: Option<Box<[u8]>>,
    called: Option<Called>,
}
impl Opens {
    pub(crate) fn new() -> Self {
        Self { waiting: BTreeMap::new(), reading: BTreeMap::new(), pending: BTreeMap::new(), json: false }
    }
    pub(crate) fn calls(&self) -> usize {
        self.waiting.len().saturating_add(self.reading.len()).saturating_add(self.pending.len())
    }
}
pub(crate) fn owns(call: &Call) -> bool {
    let name = crate::table::TOOLS.get(usize::from(call.tool)).expect("parsed tool").name;
    name == ROW.name || name == ACCEPT.name
}
fn text(call: &Call, at: usize) -> Option<&[u8]> {
    match value(call, at) {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}
fn missing(call: &Call, out: &mut Text) {
    out.put(b"change open needs: ");
    let mut separator = b"".as_slice();
    for (absent, words) in [
        (value(call, 2).is_none(), b"--branch BRANCH".as_slice()),
        (value(call, 5).is_none(), b"--title TEXT"),
        (value(call, 7).is_none() && value(call, 8).is_none(), b"--budget AMOUNT or --as-allowed"),
    ] {
        if absent {
            out.put(separator);
            out.put(words);
            separator = b"; ";
        }
    }
}
fn repository(bytes: &[u8]) -> Option<w::DraftRepository> {
    let slash = skein_lib::bytes::find(bytes, b"/")?;
    let owner = bytes.get(..slash)?;
    let name = bytes.get(slash.checked_add(1)?..)?;
    if owner.is_empty() || name.is_empty() || name.contains(&b'/') {
        return None;
    }
    {
        let value = w::DraftRepository { owner: owner.into(), name: name.into() };
        value.measure(&w::CEILINGS).ok()?;
        Some(value)
    }
}
fn hexadecimal(bytes: &[u8]) -> bool {
    for byte in bytes {
        if !byte.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}
fn owned(bytes: Option<&[u8]>) -> Option<Box<[u8]>> {
    Some(Box::from(bytes?))
}
fn checked(call: &Call) -> Result<(), &'static [u8]> {
    if let Some(bytes) = text(call, 1)
        && repository(bytes).is_none()
    {
        return Err(b"change open: --repository must be OWNER/NAME");
    }
    if let Some(bytes) = text(call, 2)
        && (bytes.is_empty() || bytes.len() > 1024)
    {
        return Err(b"change open: --branch must be 1 to 1024 bytes");
    }
    if let Some(bytes) = text(call, 3)
        && ((bytes.len() != 40 && bytes.len() != 64) || !hexadecimal(bytes))
    {
        return Err(b"change open: --at must be 40 or 64 hexadecimal digits");
    }
    if let Some(bytes) = text(call, 4)
        && (bytes.is_empty() || bytes.len() > 1024)
    {
        return Err(b"change open: --into must be 1 to 1024 bytes");
    }
    if let Some(bytes) = text(call, 5)
        && (bytes.is_empty() || bytes.len() > 256)
    {
        return Err(b"change open: --title must be 1 to 256 bytes");
    }
    if let Some(bytes) = text(call, 6)
        && (bytes.is_empty() || bytes.len() > 16_384)
    {
        return Err(b"change open: --body must be 1 to 16384 bytes");
    }
    if value(call, 7).is_some() && value(call, 8).is_some() {
        return Err(b"change open: --budget and --as-allowed are alternatives");
    }
    Ok(())
}
fn fail(called: Called, why: &[u8], out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed: render::failure(why, called.json, 1) });
}
pub(crate) fn call(state: &mut Opens, client: &Client, env: &Env<Limits>, called: Called, out: &mut Queue<Out>) {
    if called.value.is_some() || jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools).is_err() {
        fail(called, b"invalid change open call", out);
        return;
    }
    if accepting(&called.call) {
        if value(&called.call, 2).is_some() == value(&called.call, 3).is_some() {
            fail(called, b"task accept needs either --budget AMOUNT or --as-allowed", out);
        } else {
            state.waiting.insert(called.call_number, called);
            ready(state, client, env, out);
        }
        return;
    }
    if value(&called.call, 2).is_none()
        || value(&called.call, 5).is_none()
        || (value(&called.call, 7).is_none() && value(&called.call, 8).is_none())
    {
        let mut measure = Text::measure();
        missing(&called.call, &mut measure);
        let mut words = Text::writing_exact(measure);
        missing(&called.call, &mut words);
        fail(called, &words.finish(), out);
        return;
    }
    if let Err(why) = checked(&called.call) {
        fail(called, why, out);
        return;
    }
    state.waiting.insert(called.call_number, called);
    ready(state, client, env, out);
}
fn lowercase(bytes: Option<&[u8]>) -> Option<Box<[u8]>> {
    let mut bytes = Box::<[u8]>::from(bytes?);
    bytes.make_ascii_lowercase();
    Some(bytes)
}
fn accepting(call: &Call) -> bool {
    crate::table::TOOLS.get(usize::from(call.tool)).expect("parsed tool").name == ACCEPT.name
}
fn ask(request: &Opening, limits: &Limits) -> Option<Ask> {
    let bounds = forge::wire_limits(&limits.domain.forge)?;
    let record = w::Requesting {
        request: match request {
            Opening::Open(value) => w::Request::OpenChange(value.clone()),
            Opening::Accept(value) => w::Request::AcceptOffer(value.clone()),
        },
    };
    Some(Ask::Family {
        scope: c::Scope::Project(request.project()),
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&bounds).ok()?,
        },
    })
}
pub(crate) fn ready(state: &mut Opens, client: &Client, env: &Env<Limits>, out: &mut Queue<Out>) {
    let Some(me) = crate::forge::me(client) else { return };
    for _ in 0..state.waiting.len() {
        let Some((_, called)) = state.waiting.pop_first() else { break };
        if accepting(&called.call) {
            if let [project] = me.projects.as_slice() {
                send(state, client, env, called, project.project, out);
            } else {
                let task = number(&called.call, 0).expect("copy holder");
                let handle = Handle { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32) | 1 };
                state.reading.insert(handle, called);
                out.push(Out::Client { event: Event::Read { handle, read: Readable::Jig(c::Read::Task { task }) } });
            }
            continue;
        }
        let Some(project) = jig::runner::reads::project(&called.call, me) else {
            fail(called, b"unknown project", out);
            continue;
        };
        send(state, client, env, called, project, out);
    }
}
fn budget(call: &Call, at: usize) -> w::OpenBudget {
    match number(call, at) {
        Some(amount) => w::OpenBudget::Amount(w::OpenAmount { amount }),
        None => w::OpenBudget::AsAllowed,
    }
}
fn send(state: &mut Opens, client: &Client, env: &Env<Limits>, called: Called, project: u32, out: &mut Queue<Out>) {
    let call = &called.call;
    let request = if accepting(call) {
        Opening::Accept(w::AcceptOffer {
            project,
            task: number(call, 0).expect("copy holder"),
            offer: u32::try_from(number(call, 1).expect("offer number")).expect("bounded offer number"),
            budget: budget(call, 2),
        })
    } else {
        Opening::Open(w::OpenChange {
            project,
            repository: match text(call, 1) {
                Some(bytes) => repository(bytes),
                None => None,
            },
            branch: text(call, 2).expect("required branch").into(),
            at: lowercase(text(call, 3)),
            into: owned(text(call, 4)),
            title: text(call, 5).expect("required title").into(),
            body: owned(text(call, 6)),
            budget: budget(call, 7),
        })
    };
    let Some(sent) = ask(&request, &env.limits) else {
        let why = skein_lib::bytes::concat(&[request.tool().name, b" past the forge's bounds"]);
        fail(called, &why, out);
        return;
    };
    let project = match value(call, 0) {
        Some(Value::Project(Project::Name(name))) => Some(name.clone()),
        _ => None,
    };
    let key = jig::key::local(Owner::Forge.asker(), called.call_number);
    assert!(client.pending(key).is_none(), "unique call number");
    let name = Some(crate::key::engine(call.key.as_ref().expect("opening requires key")));
    state.pending.insert(key, Pending { request, project, called: Some(called) });
    out.push(Out::Client { event: Event::Send { key, name, request: sent } });
}
pub(crate) fn told(state: &mut Opens, client: &Client, env: &Env<Limits>, told: &Told, out: &mut Queue<Out>) {
    match told {
        Told::Kept { key, request } => {
            let Ask::Family { record, .. } = request else { return };
            if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
                return;
            }
            let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
            let Some(request) = wire::decode_requesting(&record.bytes, &bounds) else { return };
            let request = if let w::Request::OpenChange(request) = request.request {
                Opening::Open(request)
            } else if let w::Request::AcceptOffer(request) = request.request {
                Opening::Accept(request)
            } else {
                return;
            };
            state.pending.insert(*key, Pending { request, project: None, called: None });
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
    if let Some(name) = &p.project {
        return name;
    }
    if let Some(me) = crate::forge::me(client) {
        for project in &me.projects {
            if project.project == p.request.project() {
                return project.name.bytes();
            }
        }
    }
    b"(no longer offered)"
}
fn refusal(open: &w::OpenChange, project: &[u8], why: &w::OpenRefusal, out: &mut Text) {
    match why {
        w::OpenRefusal::Several(rows) => {
            out.put(b"project ");
            out.put(project);
            out.put(b" has several repositories");
            for repository in &rows.repositories {
                out.put(b", ");
                out.put(&repository.owner);
                out.put(b"/");
                out.put(&repository.name);
            }
            out.put(b": name one with --repository");
        }
        w::OpenRefusal::NoRepository => {
            out.put(b"project ");
            out.put(project);
            out.put(b" has no repository a change lands into");
        }
        w::OpenRefusal::NotARepository => {
            if let Some(repository) = &open.repository {
                out.put(&repository.owner);
                out.put(b"/");
                out.put(&repository.name);
            }
            out.put(b" is not a repository of project ");
            out.put(project);
        }
        w::OpenRefusal::UnderPrefix(row) => {
            out.put(open.into.as_deref().unwrap_or(&open.branch));
            out.put(b" is under ");
            out.put(&row.owner);
            out.put(b"/");
            out.put(&row.name);
            out.put(b"'s prefix ");
            out.put(&row.prefix);
            out.put(b": a change lands into one of its landing branches");
        }
        w::OpenRefusal::CopyRef(row) => {
            out.put(&row.branch);
            out.put(b" is a copy ref and cannot be used as a change source");
        }
        w::OpenRefusal::NamePast(row) => {
            let branch = if u64::try_from(open.branch.len()).expect("bounded branch") > u64::from(row.bound) {
                &open.branch
            } else {
                open.into.as_deref().unwrap_or(&open.branch)
            };
            out.put(branch);
            out.put(b" is past the forge's ");
            out.number(u64::from(row.bound));
            out.put(b"-byte name bound");
        }
    }
}
fn refused(p: &Pending, open: &w::OpenChange, client: &Client, why: &w::OpenRefusal, json: bool) -> jig::Printed {
    let project = project_name(p, client);
    let mut measure = Text::measure();
    measure.put(b"temper ctl: change open: ");
    refusal(open, project, why, &mut measure);
    let mut out = Text::writing_exact(measure);
    out.put(b"temper ctl: change open: ");
    refusal(open, project, why, &mut out);
    render::failure(&out.finish(), json, 2)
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
    let tool = p.request.tool();
    let mut operation = render::outcome::Operation::for_call(&request, tool);
    operation.word = tool.name;
    if let Outcome::Answered(jig_client::Answered::Family(record)) = outcome {
        if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
            return render::failure(b"change open answer decoding failed", json, 1);
        }
        let bounds = forge::wire_limits(&limits.domain.forge).expect("checked limits");
        let mut reader = skein_lib::Reader::new(&record.bytes);
        let Ok(answer) = w::Answer::decode(&bounds, &mut reader) else {
            return render::failure(b"change open answer decoding failed", json, 1);
        };
        if !reader.is_empty() {
            return render::failure(b"change open answer decoding failed", json, 1);
        }
        match (&p.request, &answer.outcome) {
            (Opening::Open(_), w::Outcome::Opened(row)) => return opened(row.task, b"task ", &[], None, json, limits),
            (Opening::Open(open), w::Outcome::OpenRefused(why)) => return refused(p, open, client, &why.reason, json),
            (Opening::Accept(_), w::Outcome::OfferLanding(row)) => {
                return opened(row.task, b"landing: task ", &[], None, json, limits);
            }
            (Opening::Accept(_), w::Outcome::OfferStarted(row)) => {
                let prefix = if row.goals.is_empty() { b"started: task ".as_slice() } else { b"started: milestone " };
                return opened(row.task, prefix, row.goals.as_slice(), row.after, json, limits);
            }
            (Opening::Accept(_), w::Outcome::WorkRefused(row)) => {
                return render::failure(&row.words, json, 2);
            }
            (Opening::Accept(_), w::Outcome::LandRefused(why)) => {
                let mut measure = Text::measure();
                accept_words(why, project_name(p, client), &mut measure);
                let mut text = Text::writing_exact(measure);
                accept_words(why, project_name(p, client), &mut text);
                return render::failure(&text.finish(), json, 2);
            }
            _ => {}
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
                crate::root::DIAGNOSTIC_PREFIX,
            );
        }
        return render::failure(b"unexpected change open answer", json, 1);
    }
    if let Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused { refusal, .. })) = outcome {
        return core_refused(tool, refusal, json, limits);
    }
    render::outcome::print(&operation, outcome, json, None, &limits.tools, crate::root::DIAGNOSTIC_PREFIX)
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
        w::LandRefusal::Landed => {
            named_number(out, b"offer ", offer);
            out.put(b" has landed");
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
