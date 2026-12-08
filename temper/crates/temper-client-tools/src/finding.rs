//! Findings on the forge family (temper/docs/design/client/ctl/tools-reads.md, 1, and temper/docs/design/client/ctl/tools-acts.md, 1).
mod render;
use crate::{
    jig::{
        self,
        call::{Call, Project, Value, Values, value},
        rows,
        runner::{Called, Out},
    },
    root::Limits,
};
use alloc::{boxed::Box, collections::BTreeMap};
use jig_client::{
    Answered, Ask, Client, Event, Family, Handle, Key, Latest, Outcome, Readable, Readout, State, Told, Watchable, Why,
    contract as c,
};
use skein_lib::{Env, List, Queue};
use temper_client_domain_forge::{forge, owner::Owner};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_tools_attention::finding_read;

#[derive(Debug)]
pub(crate) struct Findings {
    waiting: BTreeMap<u32, Called>,
    sent: BTreeMap<Key, Pending>,
    views: BTreeMap<Handle, Pending>,
    reads: BTreeMap<Handle, Pending>,
    pub(crate) json: bool,
}
#[derive(Clone, Debug)]
enum Act {
    List,
    Show,
    File,
    Hand,
    Route,
    Backlog,
    Drop,
    Repair(Box<[u32]>),
    Escalate(Box<[u32]>),
    Blame(Option<Box<[u8]>>),
    Proof,
    Accept,
    Reject,
}
#[derive(Debug)]
struct Pending {
    called: Option<Called>,
    json: bool,
    project: u32,
    number: u32,
    area: Option<Box<[u8]>>,
    act: Act,
}
impl Findings {
    pub(crate) fn new() -> Self {
        Self {
            waiting: BTreeMap::new(),
            sent: BTreeMap::new(),
            views: BTreeMap::new(),
            reads: BTreeMap::new(),
            json: false,
        }
    }
    pub(crate) fn calls(&self) -> usize {
        self.waiting
            .len()
            .checked_add(self.sent.len())
            .expect("bounded calls")
            .checked_add(self.views.len())
            .expect("bounded calls")
            .checked_add(self.reads.len())
            .expect("bounded calls")
    }
}
pub(crate) fn owns(call: &Call) -> bool {
    (rows::FINDING_LIST_AT..=rows::FINDING_DROP_AT).contains(&call.tool)
        || call.tool == rows::FINDING_REPAIR_AT
        || call.tool == rows::FINDING_BLAME_AT
        || call.tool == rows::FINDING_ESCALATE_AT
        || call.tool == rows::FINDING_PROOF_AT
        || call.tool == rows::FINDING_ACCEPT_AT
        || call.tool == rows::FINDING_REJECT_AT
}
pub(crate) fn call(state: &mut Findings, client: &Client, env: &Env<Limits>, called: Called, out: &mut Queue<Out>) {
    state.waiting.insert(called.call_number, called);
    ready(state, client, env, out);
}
pub(crate) fn ready(state: &mut Findings, client: &Client, env: &Env<Limits>, out: &mut Queue<Out>) {
    let Some(me) = crate::forge::me(client) else { return };
    for _ in 0..state.waiting.len() {
        let Some((&number, _)) = state.waiting.first_key_value() else { break };
        let called = state.waiting.remove(&number).expect("waiting call");
        if called.value.is_some() || jig::argv::check(crate::table::TOOLS, &called.call, &env.limits.tools).is_err() {
            fail(called, b"invalid finding call", out);
            continue;
        }
        if check(&called.call).is_err() {
            fail(called, FILTER_FLAGS, out);
            continue;
        }
        let prepared = prepare(&called.call, me);
        let (project, finding, area, act, request) = match prepared {
            Ok(prepared) => prepared,
            Err(why) => {
                fail(called, why, out);
                continue;
            }
        };
        let pending = Pending { json: called.json, called: Some(called), project, number: finding, area, act };
        let handle = Handle { asker: Owner::Forge.asker(), number: (u64::from(number) << 32_u32) | 2 };
        match &pending.act {
            Act::List => watch(state, handle, pending, out),
            Act::Show => read(state, handle, pending, out),
            Act::File
            | Act::Hand
            | Act::Route
            | Act::Backlog
            | Act::Drop
            | Act::Repair(_)
            | Act::Escalate(_)
            | Act::Blame(_)
            | Act::Proof
            | Act::Accept
            | Act::Reject => {
                let key = jig::key::local(Owner::Forge.asker(), number);
                let request = w::Requesting { request: request.expect("act request") };
                let name = Some(crate::key::engine(
                    pending.called.as_ref().expect("live call").call.key.as_ref().expect("keyed act"),
                ));
                out.push(Out::Client {
                    event: Event::Send {
                        key,
                        name,
                        request: Ask::Family {
                            scope: c::Scope::Project(project),
                            record: family(request.encode(&w::CEILINGS).expect("request")),
                        },
                    },
                });
                state.sent.insert(key, pending);
            }
        }
    }
}
fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}
fn text(call: &Call, index: usize) -> Result<&[u8], &'static [u8]> {
    match value(call, index) {
        Some(Value::Text(text)) => Ok(text),
        _ => Err(b"finding text or body not loaded"),
    }
}
fn proof(call: &Call, index: usize) -> Option<w::FindingProof> {
    match value(call, index) {
        Some(Value::Word(0)) => Some(w::FindingProof::Runs),
        Some(Value::Word(1)) => Some(w::FindingProof::Test),
        Some(Value::Word(2)) => Some(w::FindingProof::Person),
        _ => None,
    }
}
fn proof_why(call: &Call, index: usize) -> Result<Box<[u8]>, &'static [u8]> {
    let why = text(call, index)?;
    if why.is_empty() || why.len() > 200 {
        return Err(b"proof why must be one line of 1 to 200 bytes");
    }
    Ok(why.into())
}
fn selected(project: &Project, me: &c::Me) -> Option<u32> {
    match project {
        Project::Number(number) => Some(*number),
        Project::Name(name) => {
            for row in &me.projects {
                if row.name.bytes() == name.as_ref() {
                    return Some(row.project);
                }
            }
            None
        }
    }
}
// The file constructor owns the wire bounds; empty required words are checked here.
#[expect(clippy::type_complexity, reason = "one prepared call carries its read or request context")]
fn prepare(call: &Call, me: &c::Me) -> Result<(u32, u32, Option<Box<[u8]>>, Act, Option<w::Request>), &'static [u8]> {
    let (project, number) = reference(call, me)?;
    let mut area = None;
    let (act, request) = match call.tool {
        rows::FINDING_LIST_AT => (Act::List, None),
        rows::FINDING_SHOW_AT => (Act::Show, None),
        rows::FINDING_FILE_AT => {
            let file = prepare_file(call, project)?;
            area.clone_from(&file.area);
            (Act::File, Some(w::Request::FileFinding(file)))
        }
        rows::FINDING_HAND_AT => {
            area = Some(Box::from(text(call, 1)?));
            let why = text(call, 2)?;
            if why.is_empty() {
                return Err(b"hand-off why must not be empty");
            }
            let hand = {
                let value = w::HandFinding { project, number, area: text(call, 1)?.into(), why: why.into() };
                match value.encode(&w::CEILINGS) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            }
            .or(Err(b"hand-off words past their bounds".as_slice()))?;
            (Act::Hand, Some(w::Request::HandFinding(hand)))
        }
        rows::FINDING_ACCEPT_AT | rows::FINDING_REJECT_AT => {
            let (act, accept, why) = if call.tool == rows::FINDING_ACCEPT_AT {
                (Act::Accept, true, None)
            } else {
                let why = text(call, 1)?;
                if why.is_empty() || why.len() > 200 {
                    return Err(b"rejection why must be one line of 1 to 200 bytes");
                }
                (Act::Reject, false, Some(why.into()))
            };
            (act, Some(w::Request::AnswerFinding(w::AnswerFinding { project, number, claim: None, accept, why })))
        }
        rows::FINDING_REPAIR_AT | rows::FINDING_ESCALATE_AT => {
            let (act, triage) = grouped_triage(call, me, project, number)?;
            (act, Some(w::Request::TriageFinding(w::TriageFinding { project, number, act: triage })))
        }
        rows::FINDING_PROOF_AT => {
            let proof = proof(call, 1).expect("required proof word");
            let why = proof_why(call, 2)?;
            let act = w::Triage::Proof(w::FindingProofAct { proof, why });
            (Act::Proof, Some(w::Request::TriageFinding(w::TriageFinding { project, number, act })))
        }
        rows::FINDING_BLAME_AT => {
            let blame = blame(call)?;
            let act = Act::Blame(blame.landing.clone());
            (act, Some(w::Request::TriageFinding(w::TriageFinding { project, number, act: w::Triage::Blame(blame) })))
        }
        rows::FINDING_ROUTE_AT | rows::FINDING_BACKLOG_AT | rows::FINDING_DROP_AT => {
            let (act, triage) = match call.tool {
                rows::FINDING_ROUTE_AT => {
                    (Act::Route, w::Triage::Route(w::FindingRoute { task: jig::call::number(call, 1).expect("goal") }))
                }
                rows::FINDING_BACKLOG_AT => (Act::Backlog, w::Triage::Backlog),
                _ => {
                    let reason = text(call, 1)?;
                    if reason.is_empty() {
                        return Err(b"drop reason must not be empty");
                    }
                    (
                        Act::Drop,
                        w::Triage::Drop(
                            {
                                let value = w::FindingDrop { reason: reason.into() };
                                match value.encode(&w::CEILINGS) {
                                    Ok(_) => Ok(value),
                                    Err(problem) => Err(problem),
                                }
                            }
                            .or(Err(b"drop reason past 400 bytes".as_slice()))?,
                        ),
                    )
                }
            };
            (act, Some(w::Request::TriageFinding(w::TriageFinding { project, number, act: triage })))
        }
        _ => unreachable!("finding tool"),
    };
    Ok((project, number, area, act, request))
}
fn prepare_file(call: &Call, project: u32) -> Result<w::FileFinding, &'static [u8]> {
    let kind = match value(call, 1) {
        Some(Value::Word(0)) => w::FindingKind::Qa,
        Some(Value::Word(1)) => w::FindingKind::Flake,
        Some(Value::Word(2)) => w::FindingKind::Red,
        Some(Value::Word(3)) => w::FindingKind::Review,
        Some(Value::Word(4)) => w::FindingKind::Feedback,
        _ => return Err(b"invalid finding kind"),
    };
    let severity = match value(call, 2) {
        Some(Value::Word(0)) => w::Severity::Low,
        Some(Value::Word(2)) => w::Severity::High,
        _ => w::Severity::Medium,
    };
    let title = text(call, 4)?;
    if title.is_empty() {
        return Err(b"finding title must not be empty");
    }
    let file = w::FileFinding {
        project,
        kind,
        severity,
        area: if value(call, 3).is_some() { Some(text(call, 3)?.into()) } else { None },
        title: title.into(),
        body: text(call, 5)?.into(),
        proof: proof(call, 6),
        proof_why: if value(call, 7).is_some() { Some(proof_why(call, 7)?) } else { None },
    };
    if file.encode(&w::CEILINGS).is_err() {
        return Err(b"finding words past their bounds");
    }
    Ok(file)
}
fn reference(call: &Call, me: &c::Me) -> Result<(u32, u32), &'static [u8]> {
    if call.tool == rows::FINDING_FILE_AT || call.tool == rows::FINDING_LIST_AT {
        let Some(Value::Project(project)) = value(call, 0) else { return Err(b"missing project") };
        Ok((selected(project, me).ok_or(b"unknown project".as_slice())?, 0))
    } else {
        let bytes = if call.tool == rows::FINDING_REPAIR_AT || call.tool == rows::FINDING_ESCALATE_AT {
            let Some(Some(Values::Many(findings))) = call.values.first() else { return Err(b"missing findings") };
            let Some(Value::Text(first)) = findings.first() else { return Err(b"missing findings") };
            first.as_ref()
        } else {
            text(call, 0)?
        };
        finding_reference(bytes, me)
    }
}
fn finding_reference(bytes: &[u8], me: &c::Me) -> Result<(u32, u32), &'static [u8]> {
    let (project, number) = jig::argv::value::finding(bytes).ok_or(b"FINDING must be P/N".as_slice())?;
    let parsed = jig::argv::value::decode(
        crate::table::TOOLS,
        jig::table::Kind::Project { empty: false },
        jig::table::Bound::None,
        project,
    )
    .expect("project part");
    let Value::Project(project) = parsed else { unreachable!("project kind") };
    Ok((selected(&project, me).ok_or(b"unknown project".as_slice())?, number))
}
fn grouped_triage(call: &Call, me: &c::Me, project: u32, number: u32) -> Result<(Act, w::Triage), &'static [u8]> {
    let more = group(call, me, project, number)?;
    if call.tool == rows::FINDING_REPAIR_AT {
        let repair = repair(call, more)?;
        Ok((Act::Repair(repair.more.clone().into_boxed()), w::Triage::Repair(repair)))
    } else {
        let escalation = escalate(call, more, number)?;
        Ok((Act::Escalate(escalation.more.clone().into_boxed()), w::Triage::Escalate(escalation)))
    }
}
fn group(call: &Call, me: &c::Me, project: u32, number: u32) -> Result<List<u32>, &'static [u8]> {
    let Some(Some(Values::Many(findings))) = call.values.first() else { return Err(b"missing findings") };
    let repair = call.tool == rows::FINDING_REPAIR_AT;
    let cap = if repair { w::CEILINGS.finding_repair_more } else { w::CEILINGS.escalate_more };
    let mut more = List::with_capacity(cap);
    for finding in findings.iter().skip(1) {
        let Value::Text(bytes) = finding else { return Err(b"FINDING must be P/N") };
        let (next_project, next_number) = finding_reference(bytes, me)?;
        if next_project != project {
            return Err(if repair {
                b"repair findings must be of one project"
            } else {
                b"escalation findings must be of one project"
            });
        }
        if next_number == number || more.as_slice().contains(&next_number) {
            return Err(if repair { b"repair finding named twice" } else { b"escalation finding named twice" });
        }
        more.push(next_number).or(Err(b"takes at most 16 findings".as_slice()))?;
    }
    Ok(more)
}
fn repair(call: &Call, more: List<u32>) -> Result<w::FindingRepair, &'static [u8]> {
    let words = text(call, 1)?;
    if words.is_empty() {
        return Err(b"repair words must not be empty");
    }
    let way = optional_text(call, 3, b"--way must name a way")?;
    if way.len() > 32 {
        return Err(b"--way takes a name of 1 to 32 bytes");
    }
    let way = if way.is_empty() { None } else { Some(way) };
    let repair = w::FindingRepair { more, words: words.into(), answered: jig::call::number(call, 2), way };
    repair.measure(&w::CEILINGS).or(Err(b"repair words past 4096 bytes".as_slice()))?;
    Ok(repair)
}
fn optional_text(call: &Call, index: usize, empty: &'static [u8]) -> Result<Box<[u8]>, &'static [u8]> {
    if let Some(Value::Text(words)) = value(call, index) {
        if words.is_empty() {
            return Err(empty);
        }
        return Ok(words.clone());
    }
    Ok(Box::new([]))
}
fn escalate(call: &Call, more: List<u32>, number: u32) -> Result<w::Escalate, &'static [u8]> {
    let mut choices = List::with_capacity(w::CEILINGS.escalate_choices);
    if let Some(Some(Values::Many(words))) = call.values.get(2) {
        for choice in words {
            let Value::Text(choice) = choice else { return Err(b"--choice must be text") };
            choices.push(choice.clone()).or(Err(b"--choice takes at most six values".as_slice()))?;
        }
    }
    let repair = match jig::call::number(call, 6) {
        Some(place) => {
            let Some(index) = place.checked_sub(1) else { return Err(b"--repair is numbered from 1") };
            Some(u8::try_from(index).or(Err(b"--repair must name a choice".as_slice()))?)
        }
        None => None,
    };
    let because = match value(call, 7) {
        Some(Value::Word(0)) => w::EscalateBecause::Class,
        Some(Value::Word(1)) => w::EscalateBecause::Decision,
        _ => return Err(b"--because must be class or decision"),
    };
    let escalation = w::Escalate {
        more,
        question: text(call, 1)?.into(),
        context: optional_text(call, 3, b"--context must not be empty")?,
        choices,
        noun: text(call, 4)?.into(),
        phrase: optional_text(call, 5, b"--phrase must not be empty")?,
        repair,
        because,
    };
    if let Err(problem) = wire::check_escalation(number, &escalation, &w::CEILINGS) {
        return Err(match problem.path.name() {
            "Escalate.more" => b"FINDING takes one to sixteen distinct findings",
            "Escalate.question" => b"--question must be one line of 1 to 400 bytes",
            "Escalate.context" => b"--context takes at most 4096 bytes and no reserved line prefixes",
            "Escalate.choices" => b"--choice takes two to six choices, each one line of 1 to 120 bytes",
            "Escalate.noun" => b"--noun must be one line of 1 to 64 bytes",
            "Escalate.phrase" => b"--phrase must be one line of 1 to 180 bytes",
            "Escalate.repair" => b"--repair must name one of the choices, numbered from 1",
            _ => unreachable!("escalation's checked members"),
        });
    }
    Ok(escalation)
}
fn blame(call: &Call) -> Result<w::FindingBlameAct, &'static [u8]> {
    let landing = if call.form == 0 {
        Some(commit(text(call, 1)?).ok_or(b"landing must be 40 or 64 hex digits".as_slice())?)
    } else {
        None
    };
    let why = text(call, 2)?;
    if why.is_empty() {
        return Err(b"blame why must not be empty");
    }
    let blame = w::FindingBlameAct { landing, why: why.into() };
    blame.measure(&w::CEILINGS).or(Err(b"blame why past 200 bytes".as_slice()))?;
    Ok(blame)
}
fn commit(bytes: &[u8]) -> Option<Box<[u8]>> {
    if bytes.len() != 40 && bytes.len() != 64 {
        return None;
    }
    let mut commit = List::with_capacity(32);
    for [high, low] in bytes.as_chunks::<2>().0 {
        let high = hex_digit(*high)?;
        let low = hex_digit(*low)?;
        commit.push(high.checked_mul(16)?.checked_add(low)?).ok()?;
    }
    Some(commit.into_boxed())
}
fn hex_digit(digit: u8) -> Option<u8> {
    if digit.is_ascii_digit() {
        digit.checked_sub(b'0')
    } else if (b'a'..=b'f').contains(&digit) {
        digit.checked_sub(b'a')?.checked_add(10)
    } else if (b'A'..=b'F').contains(&digit) {
        digit.checked_sub(b'A')?.checked_add(10)
    } else {
        None
    }
}
pub(crate) const FILTER_FLAGS: &[u8] =
    b"finding list: --goal and --milestone take neither each other nor --state or --mine";
pub(crate) fn check(call: &Call) -> Result<(), jig::argv::Usage> {
    if call.tool == rows::FINDING_LIST_AT {
        for (left, right) in [(3, 4), (3, 1), (3, 2), (4, 1), (4, 2)] {
            if value(call, left).is_some() && value(call, right).is_some() {
                return Err(jig::argv::Usage::Together {
                    tool: call.tool,
                    form: call.form,
                    first: u8::try_from(left).expect("filter slot"),
                    second: u8::try_from(right).expect("filter slot"),
                });
            }
        }
    }
    Ok(())
}
pub(crate) fn subject(project: u32, state: Option<w::FindingState>, mine: bool) -> Watchable {
    filtered_subject(project, w::FindingsFilter::Triage(w::FindingsTriage { state, mine }))
}
pub(crate) fn filtered_subject(project: u32, filter: w::FindingsFilter) -> Watchable {
    let subject = w::FindingsSubject { project, filter };
    let watching = w::Watching { watch: w::Watch::Findings(subject) };
    Watchable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: family(watching.encode(&w::CEILINGS).expect("watch")),
    }
}
fn watch(state: &mut Findings, handle: Handle, pending: Pending, out: &mut Queue<Out>) {
    let (filter, mine) = match &pending.act {
        Act::List => {
            let call = &pending.called.as_ref().expect("live list").call;
            let filter = match value(call, 1) {
                Some(Value::Word(0)) => Some(w::FindingState::New),
                Some(Value::Word(1)) => Some(w::FindingState::Routed),
                Some(Value::Word(2)) => Some(w::FindingState::Backlog),
                Some(Value::Word(3)) => Some(w::FindingState::Dropped),
                Some(Value::Word(4)) => Some(w::FindingState::Claimed),
                _ => None,
            };
            (filter, value(call, 2).is_some())
        }
        Act::Show
        | Act::File
        | Act::Hand
        | Act::Route
        | Act::Backlog
        | Act::Drop
        | Act::Repair(_)
        | Act::Escalate(_)
        | Act::Blame(_)
        | Act::Proof
        | Act::Accept
        | Act::Reject => (None, false),
    };
    let call = &pending.called.as_ref().expect("live list").call;
    let watching = if let Some(goal) = jig::call::number(call, 3) {
        filtered_subject(pending.project, w::FindingsFilter::Goal(w::FindingsGoal { goal }))
    } else if let Some(milestone) = jig::call::number(call, 4) {
        filtered_subject(pending.project, w::FindingsFilter::Milestone(w::FindingsMilestone { milestone }))
    } else {
        subject(pending.project, filter, mine)
    };
    out.push(Out::Client { event: Event::Watch { handle, subject: watching } });
    state.views.insert(handle, pending);
}
fn read(state: &mut Findings, handle: Handle, pending: Pending, out: &mut Queue<Out>) {
    let read = w::Read::Finding(w::FindingRead { project: pending.project, number: pending.number });
    let reading = w::Reading { read };
    out.push(Out::Client {
        event: Event::Read {
            handle,
            read: Readable::Family {
                window: c::Window { rows: 0, after: None },
                scope: c::Scope::Project(pending.project),
                record: family(reading.encode(&w::CEILINGS).expect("read")),
            },
        },
    });
    state.reads.insert(handle, pending);
}
fn fail(called: Called, why: &[u8], out: &mut Queue<Out>) {
    let status =
        if called.call.tool == rows::FINDING_REPAIR_AT || called.call.tool == rows::FINDING_BLAME_AT { 2 } else { 1 };
    let printed = jig::render::failure(why, called.json, status);
    out.push(Out::Printed { number: called.number, printed });
}
fn finish(pending: Pending, printed: jig::Printed, out: &mut Queue<Out>) {
    match pending.called {
        Some(called) => out.push(Out::Printed { number: called.number, printed }),
        None => out.push(Out::Kept {
            line: if printed.status == 0 { jig::render::outcome::newline(&printed.stdout) } else { printed.stderr },
        }),
    }
}
pub(crate) fn told(state: &mut Findings, client: &Client, env: &Env<Limits>, told: &Told, out: &mut Queue<Out>) {
    match told {
        Told::Kept { key, request } => {
            if let Some(pending) = restored(request, state.json) {
                state.sent.insert(*key, pending);
            }
        }
        Told::Answered { key, outcome } => {
            answered(state, client, env, *key, outcome, out);
        }
        Told::Changed { handle } => {
            let Some(pending) = state.views.get(handle) else { return };
            let Some(document) = client.document(*handle) else { return };
            if (document.state == State::Opening || document.state == State::Behind) && document.latest.is_none() {
                return;
            }
            let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
            let findings = match document.latest {
                Some(Latest::Family(record))
                    if record.family == wire::FORGE && record.version == wire::CLIENT_VERSION =>
                {
                    wire::decode_findings(&record.bytes, &bounds)
                }
                _ => None,
            };
            let printed = match findings {
                Some(findings) if findings.project == pending.project => match &pending.act {
                    Act::List => finding_read::list(&findings, pending.json, &env.limits.tools),
                    Act::File
                    | Act::Hand
                    | Act::Show
                    | Act::Route
                    | Act::Backlog
                    | Act::Drop
                    | Act::Repair(_)
                    | Act::Escalate(_)
                    | Act::Blame(_)
                    | Act::Proof
                    | Act::Accept
                    | Act::Reject => {
                        unreachable!("finding watch context")
                    }
                },
                _ => jig::render::failure(b"unexpected findings document", pending.json, 1),
            };
            let pending = state.views.remove(handle).expect("view");
            out.push(Out::Client { event: Event::Unwatch { handle: *handle } });
            finish(pending, printed, out);
        }
        Told::Page { handle, page } => {
            let Some(pending) = state.reads.remove(handle) else { return };
            let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
            let answer = match page {
                Readout::Family { family: wire::FORGE, record: Some(record) } => {
                    wire::decode_finding_answer(record, &bounds)
                }
                Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => None,
            };
            let printed = match answer {
                Some(answer) => match &answer.result {
                    w::FindingResult::Finding(detail) if detail.row.number == pending.number => match &pending.act {
                        Act::Show => finding_read::show(pending.project, detail, pending.json, &env.limits.tools),
                        Act::File | Act::Hand | Act::Reject => {
                            render::acted(&pending, Some(&detail.row.holder), None, &env.limits)
                        }
                        Act::List
                        | Act::Route
                        | Act::Backlog
                        | Act::Drop
                        | Act::Repair(_)
                        | Act::Escalate(_)
                        | Act::Blame(_)
                        | Act::Proof
                        | Act::Accept => {
                            unreachable!("finding read context")
                        }
                    },
                    w::FindingResult::NoFinding => jig::render::failure(b"no finding", pending.json, 2),
                    w::FindingResult::Finding(_) => jig::render::failure(b"unexpected finding", pending.json, 1),
                },
                None => {
                    jig::render::read(page, client, *handle, pending.json, &env.limits.tools, &crate::root::SHELL_PARTS)
                }
            };
            finish(pending, printed, out);
        }
        Told::Ended { handle, why } => {
            let Some(pending) = state.views.remove(handle) else { return };
            let (words, status): (&[u8], u8) = match why {
                Why::NotAllowed => (b"not_allowed", 2),
                Why::Unknown | Why::SubjectEnded => (b"no findings", 2),
                Why::SignedOut => (b"signed out", 1),
                Why::NotServed => (b"version not served", 1),
                Why::Limit => (b"watch table limit", 1),
            };
            let printed = jig::render::failure(words, pending.json, status);
            finish(pending, printed, out);
        }
        Told::Link { .. } | Told::Pending { .. } | Told::Dropped { .. } | Told::Text { .. } => {}
    }
}
#[expect(clippy::too_many_lines, reason = "one exhaustive family outcome dispatcher refuses other request outcomes")]
fn answered(
    state: &mut Findings,
    client: &Client,
    env: &Env<Limits>,
    key: Key,
    outcome: &Outcome,
    out: &mut Queue<Out>,
) {
    let Some(mut pending) = state.sent.remove(&key) else { return };
    let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
    let answer = match outcome {
        Outcome::Answered(Answered::Family(record))
            if record.family == wire::FORGE && record.version == wire::CLIENT_VERSION =>
        {
            w::Answer::decode(&bounds, &mut skein_lib::Reader::new(&record.bytes)).ok()
        }
        Outcome::NotKept
        | Outcome::Answered(_)
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost => None,
    };
    let Some(answer) = answer else {
        let tool = match &pending.act {
            Act::File => &rows::FINDING_FILE,
            Act::Hand => &rows::FINDING_HAND,
            Act::Route => &rows::FINDING_ROUTE,
            Act::Backlog => &rows::FINDING_BACKLOG,
            Act::Drop => &rows::FINDING_DROP,
            Act::Repair(_) => &rows::FINDING_REPAIR,
            Act::Escalate(_) => &rows::FINDING_ESCALATE,
            Act::Blame(_) => &rows::FINDING_BLAME,
            Act::Proof => &rows::FINDING_PROOF,
            Act::Accept => &rows::FINDING_ACCEPT,
            Act::Reject => &rows::FINDING_REJECT,
            Act::List | Act::Show => unreachable!("act refusal"),
        };
        let operation = jig::render::outcome::Operation::for_call(
            &Ask::Family { scope: c::Scope::Project(pending.project), record: family(Box::default()) },
            tool,
        );
        let printed = jig::render::outcome::print(
            &operation,
            outcome,
            pending.json,
            crate::forge::me(client),
            &env.limits.tools,
            &crate::root::SHELL_PARTS,
        );
        finish(pending, printed, out);
        return;
    };
    match &answer.outcome {
        w::Outcome::Filed(filed) => {
            pending.number = filed.number;
        }
        w::Outcome::Handed => {}
        w::Outcome::Triaged(_) if let Act::Reject = &pending.act => {}
        w::Outcome::Triaged(value) => {
            let task = match &pending.act {
                Act::Escalate(_) => value.escalation,
                Act::Repair(_) => value.goal,
                Act::List
                | Act::Show
                | Act::File
                | Act::Hand
                | Act::Route
                | Act::Backlog
                | Act::Drop
                | Act::Blame(_)
                | Act::Proof
                | Act::Accept
                | Act::Reject => None,
            };
            let printed = render::acted(&pending, None, task, &env.limits);
            finish(pending, printed, out);
            return;
        }
        w::Outcome::FindingRefused(why) => {
            let printed = render::refused(&pending, &why.reason);
            finish(pending, printed, out);
            return;
        }
        w::Outcome::Adopted(_)
        | w::Outcome::CoreRefused(_)
        | w::Outcome::ForgeRefused(_)
        | w::Outcome::Unknown
        | w::Outcome::SettingUp
        | w::Outcome::SetUpRefused(_)
        | w::Outcome::Running
        | w::Outcome::StartRefused(_)
        | w::Outcome::StartFailed(_)
        | w::Outcome::Connecting
        | w::Outcome::Link(_)
        | w::Outcome::ConnectRefused(_)
        | w::Outcome::WelcomeRepository(_)
        | w::Outcome::Page(_)
        | w::Outcome::Accepted(_)
        | w::Outcome::Removed
        | w::Outcome::RemoveRefused(_)
        | w::Outcome::Reset
        | w::Outcome::Checkpointed(_)
        | w::Outcome::CheckpointRefused(_)
        | w::Outcome::Started(_)
        | w::Outcome::WorkRefused(_)
        | w::Outcome::Unread
        | w::Outcome::LinkClientKept
        | w::Outcome::Linked(_)
        | w::Outcome::LinkRefused(_)
        | w::Outcome::WorkMoved(_)
        | w::Outcome::EndRefused(_)
        | w::Outcome::Dismissed
        | w::Outcome::MakeKept
        | w::Outcome::MakeRefused(_)
        | w::Outcome::Looked
        | w::Outcome::Dial
        | w::Outcome::Overturned
        | w::Outcome::OverturnRefused(_)
        | w::Outcome::Tried
        | w::Outcome::Follow(_)
        | w::Outcome::Opened(_)
        | w::Outcome::OpenRefused(_)
        | w::Outcome::WaysRefused(_)
        | w::Outcome::WaysPushed(_)
        | w::Outcome::TourStarted
        | w::Outcome::FileSent(_)
        | w::Outcome::FileRefused(_)
        | w::Outcome::TourRefused
        | w::Outcome::OfferLanding(_)
        | w::Outcome::Attended
        | w::Outcome::OfferStarted(_)
        | w::Outcome::LandRefused(_)
        | w::Outcome::Tier(_)
        | w::Outcome::DeviceAdded(_)
        | w::Outcome::DeviceRemoved
        | w::Outcome::DeviceRefused(_)
        | w::Outcome::NotTheirs => {
            let printed = jig::render::failure(b"unexpected finding outcome", pending.json, 1);
            finish(pending, printed, out);
            return;
        }
    }
    let handle = Handle { asker: key.asker, number: key.number.checked_add(1).expect("read slot") };
    read(state, handle, pending, out);
}
fn restored(ask: &Ask, json: bool) -> Option<Pending> {
    let Ask::Family { record, .. } = ask else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let request = wire::decode_requesting(&record.bytes, &w::CEILINGS)?;
    let (project, number, area, act) = match &request.request {
        w::Request::FileFinding(file) => (
            file.project,
            0,
            match &file.area {
                Some(area) => Some(area.clone()),
                None => None,
            },
            Act::File,
        ),
        w::Request::HandFinding(hand) => (hand.project, hand.number, Some(hand.area.clone()), Act::Hand),
        w::Request::AnswerFinding(answer) => {
            (answer.project, answer.number, None, if answer.accept { Act::Accept } else { Act::Reject })
        }
        w::Request::TriageFinding(triage) => (
            triage.project,
            triage.number,
            None,
            match &triage.act {
                w::Triage::Route(_) => Act::Route,
                w::Triage::Backlog => Act::Backlog,
                w::Triage::Drop(_) => Act::Drop,
                w::Triage::Repair(value) => Act::Repair(value.more.clone().into_boxed()),
                w::Triage::Escalate(value) => Act::Escalate(value.more.clone().into_boxed()),
                w::Triage::Blame(value) => Act::Blame(value.landing.clone()),
                w::Triage::Proof(_) => Act::Proof,
            },
        ),
        w::Request::Adopt(_)
        | w::Request::AdoptFirst(_)
        | w::Request::SetUp(_)
        | w::Request::Connect(_)
        | w::Request::LinkClient(_)
        | w::Request::LinkAccount(_)
        | w::Request::Install(_)
        | w::Request::WelcomeRepository(_)
        | w::Request::Reachable(_)
        | w::Request::Accept(_)
        | w::Request::RemoveForge(_)
        | w::Request::StartPlayground
        | w::Request::EndPlayground
        | w::Request::Replace(_)
        | w::Request::Dismiss(_)
        | w::Request::MakeRepository(_)
        | w::Request::DismissMaking(_)
        | w::Request::Looked(_)
        | w::Request::SetDial(_)
        | w::Request::Overturn(_)
        | w::Request::Reserved24
        | w::Request::WriteWays(_)
        | w::Request::Attend(_)
        | w::Request::AcceptOffer(_)
        | w::Request::TierAct(_)
        | w::Request::FollowAct(_)
        | w::Request::AddDevice(_)
        | w::Request::RemoveDevice(_)
        | w::Request::Checkpoint
        | w::Request::StartWork(_)
        | w::Request::StartChat(_)
        | w::Request::SendFile(_)
        | w::Request::FilePiece(_)
        | w::Request::StartTour(_)
        | w::Request::MoveWork(_)
        | w::Request::TryAccount(_) => return None,
    };
    Some(Pending { called: None, json, project, number, area, act })
}
