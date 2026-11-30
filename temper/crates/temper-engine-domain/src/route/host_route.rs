//! Typed host calls cross the protocol boundary before tool decisions and after
//! their answers (jig's domain/engine/executors-tools.md, 1; jig's domain/hosts/README.md, 2).
use super::{Call, CallAnswer, CallKey, Decision, Delivery, Domain, Env, Limits, Request, Work, emit, relay_payload};
use crate::{CallInput, IncomingCall};
use alloc::boxed::Box;
use jig_domain_core::engine;
use jig_domain_core::engine::{
    Peer,
    host::{self, Channel, Hosting},
};
use jig_domain_core::{SettledAnswer, SettledCall, reads::Read, settings::Setting};
use skein_lib::{Decimal, List, ReplyTo, Token, Writer};
use temper_engine_domain_see::{ProjectPerson, SeeAnswer, SeeSettings, inventory};

pub use temper_engine_domain_boundary::{AskHow, HostDelivery, HostRequest};

#[derive(Hash, Debug)]
pub(crate) struct Flight {
    pub task: u64,
    pub attempt: u64,
    pub key: Option<CallKey>,
    pub note_decoding: bool,
    pub settings_caller: Option<Box<super::settings_parts::Caller>>,
    pub render: FlightRender,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub job: Option<skein_forge::api::JobAttempt>,
    pub page: Option<(u32, u32)>,
}

impl Flight {
    pub(crate) fn new(key: CallKey, name: Box<[u8]>, tool: Box<[u8]>, render: FlightRender) -> Self {
        Self {
            task: key.task,
            attempt: key.attempt,
            key: Some(key),
            note_decoding: false,
            settings_caller: None,
            render,
            name,
            tool,
            job: None,
            page: None,
        }
    }
}

/// Only one tool's rendering context is kept per flight. Boxing the change
/// keeps the slot the same size as the existing amendment context.
#[derive(Hash, Debug)]
pub(crate) enum FlightRender {
    Plain,
    TaskRead,
    ProjectRead,
    ForgeRead(Box<skein_forge::api::Read>),
    /// The branch phase of a file read (domain/agent/tools.md, The engine's shape).
    BranchFile {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        path: Box<[u8]>,
        max_bytes: u32,
    },
    Settings {
        see: Option<Box<super::see::SeeFlight>>,
        from: u32,
        requested: Option<u64>,
        asked: Option<(Setting, u32)>,
    },
    Amended(crate::Changed),
    Change(Box<ChangeChoice>),
    PersonRoles(Box<[u32]>),
    Document(Box<DocumentFlight>),
    Remember(Box<super::remember::RememberFlight>),
}

impl FlightRender {
    fn read(&self) -> Option<Box<skein_forge::api::Read>> {
        match self {
            Self::ForgeRead(read) => Some(read.clone()),
            Self::BranchFile { branch, .. } => {
                Some(Box::new(skein_forge::api::Read::Branch { branch: branch.clone() }))
            }
            Self::Plain
            | Self::TaskRead
            | Self::ProjectRead
            | Self::Settings { .. }
            | Self::Amended(_)
            | Self::Change(_)
            | Self::PersonRoles(_)
            | Self::Document(_)
            | Self::Remember(_) => None,
        }
    }

    fn is_core_read(&self) -> bool {
        match self {
            Self::TaskRead | Self::ProjectRead | Self::Settings { .. } => true,
            Self::Plain
            | Self::ForgeRead(_)
            | Self::BranchFile { .. }
            | Self::Amended(_)
            | Self::Change(_)
            | Self::PersonRoles(_)
            | Self::Document(_)
            | Self::Remember(_) => false,
        }
    }
}

/// The call's words join the note family's durable result (domain/agent/ask-temper.md, 3).
#[derive(Hash, Debug)]
pub(crate) struct DocumentFlight {
    pub action: crate::DocumentAction,
    pub heading: Box<[u8]>,
    pub checked: Option<crate::NoteFamily>,
}

impl DocumentFlight {
    pub(crate) fn join(&self, answer: CallAnswer) -> CallAnswer {
        use crate::{DocumentOutcome, DocumentRefusal};
        let outcome = match answer {
            CallAnswer::NoteWritten { name, revision, lines, added, removed, first, .. } => {
                DocumentOutcome::Written { name, revision, lines, added, removed, first }
            }
            CallAnswer::NoteRefused(why) => DocumentOutcome::Refused(match why {
                jig_domain_notes::Refusal::Moved { .. } | jig_domain_notes::Refusal::Missing => DocumentRefusal::Moved,
                jig_domain_notes::Refusal::Busy => DocumentRefusal::Busy,
                jig_domain_notes::Refusal::PastBound { bytes, bound } => DocumentRefusal::PastBound { bytes, bound },
                jig_domain_notes::Refusal::Oversized
                | jig_domain_notes::Refusal::Full
                | jig_domain_notes::Refusal::Exists
                | jig_domain_notes::Refusal::RevisionExhausted
                | jig_domain_notes::Refusal::PastEnd { .. } => DocumentRefusal::Note(why),
            }),
            CallAnswer::ToolDenied { answer, findings } => match self.checked {
                Some(family) => DocumentOutcome::Refused(DocumentRefusal::Denied { family, answer, findings }),
                None => return CallAnswer::ToolDenied { answer, findings },
            },
            answer @ (CallAnswer::Follow(_)
            | CallAnswer::Finding(_)
            | CallAnswer::Red(_)
            | CallAnswer::Decided { .. }
            | CallAnswer::TaskRead(_)
            | CallAnswer::SettingsRefused(_)
            | CallAnswer::HoldOwner { .. }
            | CallAnswer::Again { .. }
            | CallAnswer::PassedUp { .. }
            | CallAnswer::Revised { .. }
            | CallAnswer::Amended { .. }
            | CallAnswer::Moved { .. }
            | CallAnswer::ForgeEffect { .. }
            | CallAnswer::ForgeEffectRefused(_)
            | CallAnswer::ForgeEffectDenied { .. }
            | CallAnswer::ForgeRead(_)
            | CallAnswer::EscalationDecided { .. }
            | CallAnswer::EscalationRefused(_)
            | CallAnswer::Proposed { .. }
            | CallAnswer::ProposalDecided { .. }
            | CallAnswer::ProposalRefused(_)
            | CallAnswer::Controlled
            | CallAnswer::ControlRefused(_)
            | CallAnswer::EffectRefused(_)
            | CallAnswer::ControlDenied { .. }
            | CallAnswer::WordsRecorded { .. }
            | CallAnswer::Sent { .. }
            | CallAnswer::Introduced
            | CallAnswer::MessageRefused(_)
            | CallAnswer::Subscribed { .. }
            | CallAnswer::Unsubscribed
            | CallAnswer::SubscriptionRefused(_)
            | CallAnswer::ForgeSubscriptionRefused { .. }
            | CallAnswer::Delegated(_)
            | CallAnswer::DelegationDenied { .. }
            | CallAnswer::DelegationRefused(_)
            | CallAnswer::ReadRepositoryRefused { .. }
            | CallAnswer::SubscriptionRepositoryRefused { .. }
            | CallAnswer::ChangeRefused { .. }
            | CallAnswer::NoteDeleted { .. }
            | CallAnswer::NoteRecalled { .. }
            | CallAnswer::Document(_)
            | CallAnswer::Remember(_)
            | CallAnswer::Parts(_)
            | CallAnswer::Unavailable) => return answer,
        };
        CallAnswer::Document(Box::new(crate::Documented {
            action: self.action,
            heading: self.heading.clone(),
            outcome,
        }))
    }
}

#[derive(Hash, Debug)]
pub(crate) struct ChangeChoice {
    named: Option<Box<[u8]>>,
    project: u32,
    producers: Box<[Option<u32>]>,
    ignored: Box<[Box<[u8]>]>,
}

#[derive(Hash, Debug)]
pub(crate) struct Staged {
    pub(super) name: Box<[u8]>,
    pub(super) tool: Box<[u8]>,
    pub(super) body: Call,
}

/// Render context for replies that jig routes, by their call key rather than a staged part.
#[derive(Hash, Debug)]
pub(crate) struct JigCall {
    name: Box<[u8]>,
    tool: Box<[u8]>,
    render: JigRender,
    pending: u32,
}

#[derive(Clone, Copy, Hash, Debug)]
enum JigRender {
    Plain,
    TaskRead,
    Settings { from: u32, requested: Option<u64>, asked: Option<(Setting, u32)> },
}

impl JigRender {
    fn at_arrival(read: &Read, from: u32) -> Self {
        if let Read::Setting { setting, revision, .. } = read {
            Self::Settings { from, requested: None, asked: Some((*setting, *revision)) }
        } else if let Read::Revision { number } = read {
            Self::Settings { from, requested: Some(u64::from(*number)), asked: None }
        } else if let Read::Settings | Read::Revisions { .. } = read {
            Self::Settings { from, requested: None, asked: None }
        } else if let Read::RelatedTaskText { .. } = read {
            Self::TaskRead
        } else {
            Self::Plain
        }
    }

    fn flight(self) -> FlightRender {
        match self {
            Self::Plain => FlightRender::Plain,
            Self::TaskRead => FlightRender::TaskRead,
            Self::Settings { from, requested, asked } => FlightRender::Settings { see: None, from, requested, asked },
        }
    }
}

pub(super) fn jig_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    channel: Token,
    mut call: Box<host::Call>,
    from: u32,
) {
    let (completion, position, render) = match &call.decoded {
        host::Decoded::Act { completion, position, .. } => (*completion, *position, JigRender::Plain),
        host::Decoded::Read { completion, position, read, .. } => {
            (*completion, *position, JigRender::at_arrival(read, from))
        }
        host::Decoded::Answered(_) | host::Decoded::Staged { .. } => {
            unreachable!("only an operation or read has reply context")
        }
    };
    let key = CallKey { task: call.run.raw(), attempt: call.attempt.raw(), completion, position };
    let channel = Channel(channel);
    if domain.settling.active() {
        // While the forge settles, take up live calls only to answer busy.
        // Staging the refusal preserves the fleet's envelope fence first.
        let body = Call { completion, position, tool: crate::Tool::Unavailable };
        call.decoded = stage(domain, &call.name, &call.tool, body);
        let outputs = super::forge_route::step_engine(domain, env, engine::Event::Host(channel, host::In::Call(call)));
        super::route_engine_requests(domain, env, decision, outputs);
        return;
    }
    let context = JigCall { name: call.name.clone(), tool: call.tool.clone(), render, pending: 1 };
    let outputs = super::forge_route::step_engine(domain, env, engine::Event::Host(channel, host::In::Call(call)));
    // A refusal relayed in this step is for the arriving envelope, even if an
    // earlier call with the same key still awaits its answer. Keep no context
    // for that refusal and leave the earlier call's context alone.
    let mut relayed = false;
    for output in &outputs {
        // A stored replay is already rendered; the engine holds its relay for durability.
        if let engine::Request::Held(Peer::Resume(_)) = output
            && outputs.len() == 1
        {
            relayed = true;
            break;
        }
        if let engine::Request::Now(Peer::Host(on, host::Down::Relayed { run, attempt, call, .. }))
        | engine::Request::Held(Peer::Host(on, host::Down::Relayed { run, attempt, call, .. })) = output
            && *on == channel
            && run.raw() == key.task
            && attempt.raw() == key.attempt
            && *call == context.name
        {
            relayed = true;
            break;
        }
    }
    if !relayed {
        if let Some(kept) = domain.jig_calls.get_mut(&key) {
            kept.pending = kept.pending.checked_add(1).expect("pending replies fit the fleet");
        } else {
            domain.jig_calls.insert(key, context).expect("reply contexts fit admitted fleet calls");
        }
    }
    super::route_engine_requests(domain, env, decision, outputs);
}

/// Bind the key's context to the engine's reply once it gives a value to render.
/// Staged tools already have a flight under their reply, not under the call key.
pub(super) fn bind_jig(domain: &mut Domain, to: ReplyTo, key: CallKey) -> ReplyTo {
    let right = to.into_token();
    if domain.call_renders.contains_key(&right) {
        return ReplyTo::new(right);
    }
    let Some(kept) = domain.jig_calls.get_mut(&key) else { return ReplyTo::new(right) };
    let context = if kept.pending == 1 {
        domain.jig_calls.remove(&key).expect("kept reply context")
    } else {
        kept.pending = kept.pending.checked_sub(1).expect("a pending reply is bound once");
        JigCall { name: kept.name.clone(), tool: kept.tool.clone(), render: kept.render, pending: 1 }
    };
    let flight = Flight::new(key, context.name, context.tool, context.render.flight());
    domain.call_renders.insert(right, flight).expect("render flights fit the fleet");
    ReplyTo::new(right)
}

pub(crate) fn arrival(domain: &mut Domain, channel: Token, call: IncomingCall) {
    let IncomingCall { run, attempt, name, tool, writes, deadline, decoded } = call;
    let decoded = match decoded {
        CallInput::Answered(answer) => host::Decoded::Answered(answer),
        CallInput::Jig { decoded, from } => {
            let call = Box::new(host::Call { run, attempt, name, tool, writes, deadline, decoded });
            domain.work.push(Work::JigCall { channel, call, from });
            return;
        }
        CallInput::Tool(body) => stage(domain, &name, &tool, body),
    };
    domain.work.push(Work::Engine(engine::Event::Host(
        Channel(channel),
        host::In::Call(Box::new(host::Call { run, attempt, name, tool, writes, deadline, decoded })),
    )));
}

fn stage(domain: &mut Domain, name: &[u8], tool: &[u8], body: Call) -> host::Decoded {
    let owner = domain.fresh_part();
    let completion = body.completion;
    let position = body.position;
    let recorded = !crate::translate::is_core_read(&body.tool);
    let connector = jig_domain_contract::Connector(domain.config.forge_connector);
    domain
        .staged_calls
        .insert(owner, Staged { name: name.into(), tool: tool.into(), body })
        .expect("the staged call lives only through its fence");
    host::Decoded::Staged {
        owner,
        connector,
        completion,
        position,
        recorded,
        checks: Box::new([]),
        named_tasks: Box::new([]),
    }
}

pub(crate) fn decoded_note(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, to: ReplyTo, body: Call) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    if domain.settling.active() {
        drop(domain.call_renders.remove(&right));
        crate::stopping::call(domain, to);
        return;
    }
    if let Some(flight) = domain.call_renders.get_mut(&right)
        && let Some(key) = flight.key
        && flight.note_decoding
        && key.completion == body.completion
        && key.position == body.position
    {
        flight.note_decoding = false;
        let body = super::checked_call(body, &env.limits);
        let caller = flight.settings_caller.take();
        relay_payload(domain, env, decision, to, key, body, caller.as_deref());
    }
}

pub(super) fn take_up(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    owner: Token,
    to: ReplyTo,
    key: CallKey,
    mut caller: Option<super::settings_parts::Caller>,
) {
    let Staged { name, tool, body } = domain.staged_calls.remove(&owner).expect("take up the one staged call");
    if domain.settling.active() || domain.stopping {
        crate::stopping::call(domain, to);
        return;
    }
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let flight = Flight::new(key, name, tool, FlightRender::Plain);
    assert!(domain.call_renders.insert(right, flight).is_ok(), "typed flights fit fleet calls");
    let body = super::checked_call(body, &env.limits);
    let Some(to) = admit(domain, to, key, &body.tool) else { return };
    let mut job = None;
    let mut page = None;
    let render = if let crate::Tool::Finding(crate::FindingCall::List { .. } | crate::FindingCall::Show { .. })
    | crate::Tool::Red(crate::RedCall::List)
    | crate::Tool::Follow(crate::FollowCall::List | crate::FollowCall::Show { .. }) = &body.tool
    {
        FlightRender::ProjectRead
    } else if let crate::Tool::ReadForge { read, .. } | crate::Tool::ReadNamed { read, .. } = &body.tool {
        job = super::diagnostics::job_attempt(read);
        if let skein_forge::api::Read::Reviews { page: at, skip, .. }
        | skein_forge::api::Read::Remarks { page: at, skip, .. }
        | skein_forge::api::Read::PullFiles { page: at, skip, .. } = read
        {
            page = Some((*at, *skip));
        }
        FlightRender::ForgeRead(Box::new(read.clone()))
    } else if let crate::Tool::Document { action, body } = &body.tool {
        FlightRender::Document(Box::new(DocumentFlight {
            action: *action,
            heading: super::document::heading(*action, body),
            checked: None,
        }))
    } else if let crate::Tool::Change { changes } = &body.tool {
        change_choice(domain, key.task, changes)
    } else if let crate::Tool::Delegate { batch } = &body.tool {
        person_roles(domain, key.task, batch)
    } else if let crate::Tool::Amend { amendment, .. } = &body.tool {
        FlightRender::Amended(crate::Changed::amendment(amendment))
    } else {
        FlightRender::Plain
    };
    let flight = domain.call_renders.get_mut(&right).expect("current typed flight");
    flight.render = render;
    flight.job = job;
    flight.page = page;
    if let crate::Tool::ProposeSettingsNote { .. } = &body.tool
        && let Some(settings) = caller.take()
    {
        flight.settings_caller = Some(Box::new(settings));
    }
    relay_payload(domain, env, decision, to, key, body, caller.as_ref());
}

fn change_choice(domain: &Domain, task: u64, changes: &[crate::ChangeCall]) -> FlightRender {
    let Some(context) = domain.engine.core().tasks.delegation(task) else { return FlightRender::Plain };
    let mut producers = List::with_capacity(u32::try_from(changes.len()).expect("admitted change batch"));
    for change in changes {
        let charter = change.producer.unwrap_or(domain.forge.charters().change);
        let executor = jig_domain_tasks::AuthorityExecutor::Charter(charter);
        let permission = jig_domain_authority::Executor::Charter(charter);
        let mut missing = !context.authority.delegation.kinds.contains(&executor)
            || !domain.engine.core().authority.rules().ceiling.delegation.kinds.contains(&permission);
        if let Some(policy) = domain.engine.core().authority.policy(context.project) {
            missing |= !policy.ceiling.delegation.kinds.contains(&permission);
        }
        let producer = if missing { Some(charter) } else { None };
        producers.push(producer).expect("bounded producer context");
    }
    FlightRender::Change(Box::new(ChangeChoice {
        named: match changes.first() {
            Some(change) => change.repository.clone(),
            None => None,
        },
        project: context.project,
        producers: producers.into_boxed(),
        ignored: Box::new([]),
    }))
}

pub(super) fn change_ignored(domain: &mut Domain, right: Token, ignored: Box<[Box<[u8]>]>) {
    if !ignored.is_empty()
        && let Some(flight) = domain.call_renders.get_mut(&right)
        && let FlightRender::Change(change) = &mut flight.render
    {
        change.ignored = ignored;
    }
}

fn person_roles(domain: &Domain, task: u64, batch: &[crate::Delegate]) -> FlightRender {
    let Some(context) = domain.engine.core().tasks.delegation(task) else { return FlightRender::Plain };
    let mut roles = List::with_capacity(u32::try_from(batch.len()).expect("admitted delegate batch"));
    for member in batch {
        if let jig_domain_tasks::Executor::Person(jig_domain_tasks::PersonAddress::Role(role)) = member.executor {
            let permission = jig_domain_authority::Executor::Role(role);
            let mut missing =
                !context.authority.delegation.kinds.contains(&jig_domain_tasks::AuthorityExecutor::Role(role))
                    || !domain.engine.core().authority.rules().ceiling.delegation.kinds.contains(&permission);
            if let Some(policy) = domain.engine.core().authority.policy(context.project) {
                missing |= !policy.ceiling.delegation.kinds.contains(&permission);
            }
            if missing {
                roles.push(role).expect("bounded person roles");
            }
        }
    }
    FlightRender::PersonRoles(roles.into_boxed())
}

/// Name refused person roles before settlement so retries keep the same feedback.
fn person_refusal(domain: &Domain, render: &FlightRender, key: CallKey, answer: SettledAnswer) -> SettledAnswer {
    let FlightRender::PersonRoles(roles) = render else { return answer };
    if roles.is_empty() {
        return answer;
    }
    let Some(CallAnswer::DelegationDenied { .. }) = super::call_answer(domain, key) else { return answer };
    let SettledAnswer::Host { error: true, body } = &answer else { return answer };
    let mut capacity = body.len();
    for role in roles {
        let digits = Decimal::of(u64::from(*role)).as_bytes().len();
        capacity = capacity
            .saturating_add(b"Person role  requires {\"role\":} in delegation.kinds; ".len())
            .saturating_add(digits.saturating_mul(2));
    }
    if capacity > skein_lib::usize_of(domain.limits.call_answer_bytes) {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    let mut words = Writer::new(capacity);
    for role in roles {
        let number = Decimal::of(u64::from(*role));
        if words.put(b"Person role ").is_err()
            || words.put(number.as_bytes()).is_err()
            || words.put(b" requires {\"role\":").is_err()
            || words.put(number.as_bytes()).is_err()
            || words.put(b"} in delegation.kinds; ").is_err()
        {
            return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
        }
    }
    finish_refusal(words, body)
}

fn finish_refusal(mut words: Writer, body: &[u8]) -> SettledAnswer {
    if words.put(body).is_err() {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    SettledAnswer::Host { error: true, body: words.finish() }
}

fn admit(domain: &mut Domain, to: ReplyTo, key: CallKey, tool: &crate::Tool) -> Option<ReplyTo> {
    let refusal = if key.completion == 0 {
        Some(("call-proof", "completion is zero", true))
    } else if !super::current_proof(domain, key.task, key.attempt) {
        Some(("call-proof", "task attempt is not current", true))
    } else if crate::translate::is_core_read(tool) {
        None
    } else if !domain.engine.core().call_room(key) {
        Some(("core-call-room", "named call has no record room", false))
    } else if super::call_needs_input(tool) && domain.archive_reads.len() >= domain.archive_reads.capacity() {
        Some(("archive-read-room", "archive read room full", false))
    } else {
        None
    };
    let Some((layer, reason, invalid)) = refusal else {
        return Some(to);
    };
    let right = to.into_token();
    let flight = domain.call_renders.remove(&right).expect("current typed flight");
    super::diagnostics::emit(
        domain,
        crate::Fact::CallAdmissionRefused {
            task: key.task,
            attempt: key.attempt,
            tool: flight.tool.clone(),
            layer,
            reason,
        },
    );
    let answer = if invalid {
        Some(SettledCall {
            serial: 0,
            tool: flight.tool,
            answer: SettledAnswer::Host { error: true, body: Box::from(&b"invalid call"[..]) },
        })
    } else {
        None
    };
    answered(domain, ReplyTo::new(right), answer);
    None
}

pub(crate) fn render(domain: &mut Domain, limits: &Limits, decision: &mut Decision, to: ReplyTo, answer: CallAnswer) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    // A flight dropped with its call has no host left to answer.
    let Some(flight) = domain.call_renders.get(&right) else { return };
    let key = flight.key.expect("decoded typed call");
    if !flight.render.is_core_read()
        && !is_decided(&answer)
        && let Some(call) = domain.engine.core().call_settled.get(&key).cloned()
    {
        drop(domain.call_renders.remove(&right));
        hold_answer(limits, decision, to, call);
        return;
    }
    if let FlightRender::Settings { see: Some(see), from, .. } = &flight.render {
        match see.reading {
            super::see::SeeReading::Settings | super::see::SeeReading::Proposal | super::see::SeeReading::Person(_) => {
                emit(
                    decision,
                    limits,
                    Delivery::Host(Box::new(HostDelivery::See {
                        to,
                        line: see.line.clone(),
                        from: *from,
                        answer: Box::new(SeeAnswer::Call { tool: b"settings", answer: Box::new(answer) }),
                    })),
                );
                return;
            }
            super::see::SeeReading::Head | super::see::SeeReading::File => {}
        }
    }
    // Fresh and unsettled replay replies carry only the core's part.
    let answer = match &flight.render {
        FlightRender::Document(document) => document.join(answer),
        FlightRender::Remember(remember) => remember.join(answer),
        FlightRender::Amended(changed) => {
            if let CallAnswer::Revised { task, revision } = answer {
                CallAnswer::Amended { task, revision, changed: *changed }
            } else {
                answer
            }
        }
        FlightRender::Change(change) => {
            if let CallAnswer::DelegationRefused(problem) = &answer
                && problem.why == jig_domain_tasks::Refusal::Unknown
            {
                CallAnswer::ChangeRefused {
                    problem: Box::new(problem.clone()),
                    named: change.named.clone(),
                    repositories: super::forge_route::change_repositories(domain, change.project),
                }
            } else {
                answer
            }
        }
        FlightRender::Plain
        | FlightRender::TaskRead
        | FlightRender::ProjectRead
        | FlightRender::ForgeRead(_)
        | FlightRender::BranchFile { .. }
        | FlightRender::Settings { .. }
        | FlightRender::PersonRoles(_) => answer,
    };
    emit(
        decision,
        limits,
        Delivery::Host(Box::new(HostDelivery::Render {
            to,
            key,
            name: flight.name.clone(),
            tool: flight.tool.clone(),
            read: flight.render.read(),
            job: flight.job,
            page: flight.page,
            ask: if is_decided(&answer) { super::decided::how(domain, key.task) } else { AskHow::None },
            answer,
        })),
    );
}

fn is_decided(answer: &CallAnswer) -> bool {
    let CallAnswer::Decided { .. } = answer else { return false };
    true
}

pub(crate) fn rendered(domain: &mut Domain, to: ReplyTo, answer: SettledAnswer) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let Some(flight) = domain.call_renders.remove(&right) else { return };
    let Some(key) = flight.key else {
        return;
    };
    let answer = change_refusal(domain, &flight.render, key, answer);
    let answer = person_refusal(domain, &flight.render, key, answer);
    let mut call = SettledCall { serial: 0, tool: flight.tool, answer };
    let reading = flight.render.is_core_read();
    // A replayed decision is rendered from its stored part with the caller's current HOW.
    let recorded = !reading
        && domain.engine.core().call_parts.contains_key(&key)
        && !domain.engine.core().call_settled.contains_key(&key);
    let answer_bytes = if reading {
        Some(0)
    } else {
        match super::call_answer(domain, key) {
            Some(answer) => crate::store::call_answer_bytes(&answer),
            None => Some(0),
        }
    };
    change_notices(domain, &flight.render, &mut call, answer_bytes);
    let excess = render_excess(domain, &call, answer_bytes);
    let fits = excess.is_none();
    if let Some((reason, measured, limit)) = excess {
        call.answer = match flight.render {
            FlightRender::ForgeRead(read) => {
                super::diagnostics::emit(
                    domain,
                    crate::Fact::ReadRefused {
                        task: key.task,
                        attempt: key.attempt,
                        tool: call.tool.clone(),
                        layer: "host-render",
                        reason,
                        findings: Box::new([]),
                        error: None,
                        job: flight.job,
                    },
                );
                read_size_refusal(domain, &call.tool, reason, measured, limit, &read)
            }
            FlightRender::Plain
            | FlightRender::TaskRead
            | FlightRender::ProjectRead
            | FlightRender::BranchFile { .. }
            | FlightRender::Settings { .. }
            | FlightRender::Amended(_)
            | FlightRender::Change(_)
            | FlightRender::Document(_)
            | FlightRender::Remember(_)
            | FlightRender::PersonRoles(_) => SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) },
        };
    }
    if fits && recorded {
        domain.work.push(Work::Engine(engine::Event::Hosting(Hosting::Rendered { to, key, call })));
    } else {
        answered(domain, to, Some(call));
    }
}

/// Add notices only after jig admitted the delegation, and before keeping the answer.
fn change_notices(domain: &Domain, render: &FlightRender, call: &mut SettledCall, answer_bytes: Option<u64>) {
    let FlightRender::Change(change) = render else { return };
    let SettledAnswer::Host { error: false, body } = &mut call.answer else { return };
    if change.ignored.is_empty() {
        return;
    }
    let journal = u64::from(domain.limits.journal.transcript_bytes).saturating_sub(answer_bytes.unwrap_or(u64::MAX));
    let bound = journal.min(u64::from(domain.limits.call_answer_bytes));
    let bound = usize::try_from(bound).expect("the answer bound fits usize").saturating_sub(call.tool.len());
    let mut size = body.len();
    let mut lines = 0_usize;
    for words in &change.ignored {
        let next = size.saturating_add(1).saturating_add(words.len());
        if next > bound {
            break;
        }
        size = next;
        lines = lines.saturating_add(1_usize);
    }
    if lines != 0 {
        let mut answer = Writer::new(size);
        answer.put(body).expect("measured call answer");
        for words in change.ignored.iter().take(lines) {
            answer.put(b"\n").expect("measured notice separator");
            answer.put(words).expect("measured notice");
        }
        *body = answer.finish();
    }
}

/// Report the first exceeded bound, counting the tool and any retained typed answer.
fn render_excess(domain: &Domain, call: &SettledCall, answer_bytes: Option<u64>) -> Option<(&'static str, u64, u64)> {
    let bytes = call.owned_bytes().unwrap_or(u64::MAX);
    let limit = u64::from(domain.limits.call_answer_bytes);
    if !call.valid(&super::core_limits(&domain.limits)) {
        return Some(("core.call_answer_bytes exceeded", bytes, limit));
    }
    let total = match answer_bytes {
        Some(answer) => bytes.saturating_add(answer),
        None => u64::MAX,
    };
    let limit = u64::from(domain.limits.journal.transcript_bytes);
    if total > limit { Some(("root.journal.transcript_bytes exceeded", total, limit)) } else { None }
}

/// Keep refusal metadata before fallback advice, within both settled-answer bounds.
fn read_size_refusal(
    domain: &Domain,
    tool: &[u8],
    reason: &str,
    measured: u64,
    limit: u64,
    read: &skein_forge::api::Read,
) -> SettledAnswer {
    let measured = Decimal::of(measured);
    let limit = Decimal::of(limit);
    let compare = if let skein_forge::api::Read::Compare { .. } = read {
        b"For an existing pull, use read_issues what=pull for its head, then read_issues what=pull_files with that head and page=1; advance page while more follows. ".as_slice()
    } else {
        b"".as_slice()
    };
    let parts = [
        b"Forge read refused: ".as_slice(), reason.as_bytes(), b"; measured ", measured.as_bytes(),
        b" bytes, limit ", limit.as_bytes(),
        b" bytes (including tool name; journal also counts retained typed answer). ", compare,
        b"If a pull-file page is too large, or no pull exists, use read_forge what=file to list directories at both endpoints, then read selected files at each endpoint with max_bytes.",
    ];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("fixed refusal and u64 digits");
    }
    let bound = domain.limits.call_answer_bytes.min(domain.limits.journal.transcript_bytes);
    let capacity = skein_lib::usize_of(bound).saturating_sub(tool.len());
    let mut words = Writer::new(length.min(capacity));
    for part in parts {
        let prefix = part.get(..part.len().min(words.room())).expect("bounded refusal prefix");
        words.put(prefix).expect("prefix fits remaining room");
    }
    SettledAnswer::Host { error: true, body: words.finish() }
}

/// Add the blocked producers before settlement, so replay keeps these words.
fn change_refusal(domain: &Domain, render: &FlightRender, key: CallKey, answer: SettledAnswer) -> SettledAnswer {
    let FlightRender::Change(change) = render else { return answer };
    let Some(CallAnswer::DelegationDenied { .. }) = super::call_answer(domain, key) else { return answer };
    let SettledAnswer::Host { error: true, body } = &answer else { return answer };
    let mut capacity = body.len();
    for (index, producer) in change.producers.iter().enumerate() {
        if let Some(charter) = producer {
            let member = u64::try_from(index).expect("bounded change index").checked_add(1).expect("change member");
            let length = b"Change member : producer charter ; "
                .len()
                .checked_add(Decimal::of(member).as_bytes().len())
                .expect("bounded member number")
                .checked_add(Decimal::of(u64::from(*charter)).as_bytes().len())
                .expect("bounded charter number");
            capacity = capacity.checked_add(length).expect("admitted change context");
        }
    }
    if capacity > usize::try_from(domain.limits.call_answer_bytes).expect("u32 fits") {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    let mut words = Writer::new(capacity);
    for (index, producer) in change.producers.iter().enumerate() {
        if let Some(charter) = producer {
            let member = u64::try_from(index).expect("bounded change index").checked_add(1).expect("change member");
            if words.put(b"Change member ").is_err()
                || words.put(Decimal::of(member).as_bytes()).is_err()
                || words.put(b": producer charter ").is_err()
                || words.put(Decimal::of(u64::from(*charter)).as_bytes()).is_err()
                || words.put(b"; ").is_err()
            {
                return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
            }
        }
    }
    finish_refusal(words, body)
}

pub(crate) fn answered(domain: &mut Domain, to: ReplyTo, answer: Option<SettledCall>) {
    domain.work.push(Work::Engine(engine::Event::Hosting(Hosting::Answered { to, answer })));
}

fn hold_answer(limits: &Limits, decision: &mut Decision, to: ReplyTo, call: SettledCall) {
    emit(decision, limits, Delivery::Hosting(Box::new(Hosting::Answered { to, answer: Some(call) })));
}

/// No settled record is kept; send the retryable refusal to the original call.
pub(crate) fn refused(limits: &Limits, decision: &mut Decision, to: ReplyTo, tool: Box<[u8]>) {
    let call = SettledCall {
        serial: 0,
        tool,
        answer: SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) },
    };
    hold_answer(limits, decision, to, call);
}

/// A read's owned value crosses the journal door before any durable decision.
pub(crate) fn read(domain: &mut Domain, to: ReplyTo, answer: CallAnswer) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    if let FlightRender::Settings { see: Some(_), .. } = &domain.call_renders.get(&right).expect("decoded read").render
    {
        super::see::forge::answered(domain, to, answer);
        return;
    }
    let flight = domain.call_renders.get_mut(&right).expect("a read answers its decoded flight");
    let key = flight.key.expect("decoded read");
    if let FlightRender::BranchFile { repository, branch, path, max_bytes } = &flight.render {
        if let CallAnswer::ForgeRead(result) = &answer
            && let Ok(skein_forge::api::Answer::Commit(head)) = result.as_ref()
        {
            let repository = *repository;
            let read = skein_forge::api::Read::File { head: *head, path: path.clone(), max_bytes: *max_bytes };
            flight.render = FlightRender::ForgeRead(Box::new(read.clone()));
            let limits = domain.limits;
            Domain::read_forge_call(domain, &limits, to, key, repository, read);
            return;
        }
        flight.render = FlightRender::ForgeRead(Box::new(skein_forge::api::Read::Branch { branch: branch.clone() }));
    }
    if let CallAnswer::ReadRepositoryRefused { .. } = &answer {
        super::diagnostics::read(domain, key, "forge-route", "repository name unresolved", None, Box::new([]));
    }
    let flight = domain.call_renders.get(&right).expect("a read answers its decoded flight");
    let request = crate::boundary::delivery_output(Delivery::Host(Box::new(HostDelivery::Render {
        to,
        key: flight.key.expect("decoded read"),
        name: flight.name.clone(),
        tool: flight.tool.clone(),
        read: flight.render.read(),
        job: flight.job,
        page: flight.page,
        ask: AskHow::None,
        answer,
    })));
    assert!(super::now(domain, request), "read render door reserved");
}

/// A settings read crosses the same journal door as other fresh reads.
pub(crate) fn settings(domain: &mut Domain, to: ReplyTo, answer: Box<jig_domain_core::SettingsAnswer>) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let flight = domain.call_renders.get(&right).expect("settings read flight");
    let FlightRender::Settings { see, from, requested, asked } = &flight.render else {
        unreachable!("settings rendering context")
    };
    let mut application = super::tools::settings_value(domain, &answer);
    let mut answer = answer;
    let newest = domain.engine.core().current.newest();
    if let jig_domain_core::SettingsAnswer::Unknown = answer.as_ref()
        && let Some((
            setting @ Setting::Application { kind: kind @ (2 | 6 | 7 | 8 | 9 | 10 | 11 | 12), scope, number },
            revision,
        )) = *asked
        && (revision == 0 || revision == newest)
        && match kind {
            9 | 11 => scope == 0 && number > 0 && number <= jig_domain_people::NUMBERS,
            2 | 6 | 7 | 8 | 10 | 12 => domain.engine.core().people.project_members(scope).is_some(),
            _ => false,
        }
        && let Some(value) = match kind {
            2 => match domain.forge.setting(kind, scope, number) {
                Some(value) => Some(Some(value.clone())),
                None => None,
            },
            9 | 11 => Some(domain.forge.setting(kind, scope, number).cloned()),
            10 if number == 1 => Some(domain.forge.setting(kind, scope, number).cloned()),
            6..=8 if number == 1 => match temper_engine_domain_forge::settings::project_stock(kind) {
                Some(value) => Some(Some(value)),
                None => None,
            },
            _ => None,
        }
    {
        application = value;
        answer = Box::new(jig_domain_core::SettingsAnswer::Setting(jig_domain_core::reads::SettingDocument {
            project: None,
            overlay: None,
            setting,
            revision: newest,
            value: None,
            application: None,
            proposed: None,
        }));
    }
    let project_landing_rule = if see.is_some()
        && let jig_domain_core::SettingsAnswer::Unknown = answer.as_ref()
        && let Some((Setting::Application { kind: 1, scope: 0, number }, _)) = *asked
        && let Some(context) = domain.engine.core().tasks.delegation(flight.task)
        && domain.forge.setting(2, context.project, number).is_some()
    {
        Some(number)
    } else {
        None
    };
    let repositories = inventory::repositories(domain.engine.core(), &domain.forge, flight.task, &answer);
    let people = settings_people(domain, flight, &answer);
    let forge_people = inventory::forge_people(domain.engine.core(), &domain.forge, flight.task, &answer);
    let offer = inventory::offer(domain.engine.core(), flight.task, &answer);
    let delivery = match see {
        Some(see) => HostDelivery::See {
            to,
            line: see.line.clone(),
            from: *from,
            answer: Box::new(SeeAnswer::Settings(Box::new(SeeSettings {
                answer: *answer,
                repositories,
                people,
                forge_people,
                offer,
                application,
                requested: *requested,
                project_landing_rule,
            }))),
        },
        None => HostDelivery::Settings {
            to,
            repositories,
            people,
            forge_people,
            offer,
            application,
            answer,
            from: *from,
            requested: *requested,
        },
    };
    let request = crate::boundary::delivery_output(Delivery::Host(Box::new(delivery)));
    assert!(super::now(domain, request), "settings read render door reserved");
}

/// Project roles and forge identities are context of an authorized inventory alone.
fn settings_people(domain: &Domain, flight: &Flight, answer: &jig_domain_core::SettingsAnswer) -> Box<[ProjectPerson]> {
    use jig_domain_core::SettingsAnswer;
    match answer {
        SettingsAnswer::Inventory(_) => {}
        SettingsAnswer::Setting(_)
        | SettingsAnswer::Revision(_)
        | SettingsAnswer::Revisions(_)
        | SettingsAnswer::Unknown => return Box::new([]),
    }
    let Some(context) = domain.engine.core().tasks.delegation(flight.task) else { return Box::new([]) };
    let Some(members) = domain.engine.core().people.project_members(context.project) else { return Box::new([]) };
    let Some(task) = domain.engine.core().tasks.task(flight.task) else { return Box::new([]) };
    let requester = match task.requester {
        jig_domain_tasks::Party::Person(person) => Some(person),
        jig_domain_tasks::Party::Task(_) | jig_domain_tasks::Party::Deployment { .. } => None,
    };
    let mut people = List::with_capacity(u32::try_from(members.len()).expect("bounded project members"));
    for member in members {
        match domain.engine.core().people.kind(member.person) {
            Some(jig_domain_people::Kind::Person) => {}
            Some(jig_domain_people::Kind::Service) | None => continue,
        }
        let Some(identity) = domain.engine.core().people.identity(member.person) else { continue };
        people
            .push(ProjectPerson {
                person: member.person,
                role: member.role.number(),
                login: identity.login.clone(),
                forges: super::forge_route::person_forges(domain, context.project, member.person),
                you: requester == Some(member.person),
            })
            .expect("at most one person per holding");
    }
    people.into_boxed()
}

/// Load one settings source without applying it or adding note assembly state.
pub(crate) fn settings_note(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, to: ReplyTo, call: Call) {
    let crate::Tool::ProposeSettingsNote { note, ref reason, .. } = call.tool else { unreachable!("note source") };
    if reason.len() > skein_lib::usize_of(env.limits.tasks.message_bytes) {
        note_refused(domain, to, b"settings reason exceeds the message bound");
        return;
    }
    let right = to.into_token();
    let flight = domain.call_renders.get(&right).expect("settings note flight");
    let key = flight.key.expect("decoded settings note");
    if let Some(part) = domain
        .engine
        .core()
        .authorize_tool(key, jig_domain_core::ToolKind::Recall { by: jig_domain_notes::Recall::Name { name: note } })
    {
        domain.work.push(Work::Engine(engine::Event::Hosting(Hosting::Decided { to: ReplyTo::new(right), key, part })));
        return;
    }
    let read = crate::boundary::Read::SettingsNote { to: right, call: Box::new(call) };
    match domain.archive_reads.insert(Some(read)) {
        Ok(id) => emit(
            decision,
            &env.limits,
            Delivery::Load {
                waiter: id.token(),
                range: crate::Range::Core(crate::CoreRange::ApplicationNotes(jig_domain_notes::Range::Entry {
                    name: note,
                })),
                after: None,
            },
        ),
        Err(_) => note_refused(domain, ReplyTo::new(right), b"settings note load busy"),
    }
}

pub(crate) fn note_refused(domain: &mut Domain, to: ReplyTo, words: &[u8]) {
    rendered(domain, to, SettledAnswer::Host { error: true, body: words.into() });
}

pub(crate) fn settings_note_loaded(
    domain: &mut Domain,
    to: ReplyTo,
    call: Call,
    rows: Box<[crate::Record]>,
    cut: bool,
) {
    let right = to.into_token();
    let Some(flight) = domain.call_renders.get(&right) else { return };
    let task = flight.task;
    let crate::Tool::ProposeSettingsNote { note, revision, .. } = call.tool else { unreachable!("note source") };
    if cut || rows.len() != 1 {
        note_refused(domain, ReplyTo::new(right), b"settings note missing or exceeds load bounds");
        return;
    }
    let Some(crate::Record::Core(jig_domain_core::Record::Notes(jig_domain_notes::Record::Entry(entry)))) =
        rows.into_iter().next()
    else {
        note_refused(domain, ReplyTo::new(right), b"settings note missing");
        return;
    };
    if entry.name != note
        || !jig_domain_notes::valid_entry(&entry, &domain.limits.notes)
        || !domain.engine.core().note_readable(task, &entry.scope)
    {
        note_refused(domain, ReplyTo::new(right), b"settings note inaccessible");
        return;
    }
    if entry.revision != revision {
        note_refused(domain, ReplyTo::new(right), b"settings note revision moved; recall and submit its revision");
        return;
    }
    domain.call_renders.get_mut(&right).expect("note flight").note_decoding = true;
    assert!(
        super::now(
            domain,
            Request::Worker(crate::WorkerRequest::Host(Box::new(HostRequest::SettingsNote {
                to: ReplyTo::new(right),
                call: Box::new(call),
                body: entry.body,
            })))
        ),
        "note decode door reserved"
    );
}
