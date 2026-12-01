//! Typed host calls cross the protocol boundary before tool decisions and after
//! their answers (jig's domain/engine/executors-tools.md, 1; jig's domain/hosts/README.md, 2).
use super::{Call, CallAnswer, CallKey, Decision, Delivery, Domain, Env, Limits, Request, Work, emit, relay_payload};
use crate::{CallInput, IncomingCall};
use alloc::boxed::Box;
use jig_domain_contract::{ops, requests};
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
    pub project: Option<u32>,
    pub project_open: bool,
    pub deadline: Option<skein_lib::Wall>,
    pub requester: Option<ops::Party>,
    pub read_payer: Option<u64>,
    pub see_access: super::see::Access,
    pub reply_bound: Option<u32>,
    pub how: AskHow,
    pub work_member: bool,
    pub kept: Option<Box<KeptAnswer>>,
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
            project: None,
            project_open: false,
            deadline: None,
            requester: None,
            read_payer: None,
            see_access: super::see::Access::General,
            reply_bound: None,
            how: AskHow::None,
            work_member: false,
            kept: None,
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

/// The retained part's measurement and any unpersisted delegation refusal names.
#[derive(Hash, Debug)]
pub(crate) struct KeptAnswer {
    bytes: Option<u64>,
    executors: Box<[jig_domain_core_vocabulary::authority::ExecutorFinding]>,
}

pub(super) fn kept(
    domain: &mut Domain,
    right: Token,
    answer: &CallAnswer,
    executors: Box<[jig_domain_core_vocabulary::authority::ExecutorFinding]>,
) {
    if !executors.is_empty() {
        let CallAnswer::DelegationDenied { .. } = answer else { unreachable!("executor findings name a denial") };
    }
    if let Some(flight) = domain.call_renders.get_mut(&right) {
        flight.kept = Some(Box::new(KeptAnswer { bytes: crate::store::call_answer_bytes(answer), executors }));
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
                jig_domain_core_vocabulary::notes::Refusal::Moved { .. }
                | jig_domain_core_vocabulary::notes::Refusal::Missing => DocumentRefusal::Moved,
                jig_domain_core_vocabulary::notes::Refusal::Busy => DocumentRefusal::Busy,
                jig_domain_core_vocabulary::notes::Refusal::PastBound { bytes, bound } => {
                    DocumentRefusal::PastBound { bytes, bound }
                }
                jig_domain_core_vocabulary::notes::Refusal::Oversized
                | jig_domain_core_vocabulary::notes::Refusal::Full
                | jig_domain_core_vocabulary::notes::Refusal::Exists
                | jig_domain_core_vocabulary::notes::Refusal::RevisionExhausted
                | jig_domain_core_vocabulary::notes::Refusal::PastEnd { .. } => DocumentRefusal::Note(why),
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
    producers: Box<[u32]>,
    ignored: Box<[Box<[u8]>]>,
}

#[derive(Hash, Debug)]
pub(crate) struct Staged {
    pub(super) task: u64,
    pub(super) attempt: u64,
    pub(super) name: Box<[u8]>,
    pub(super) tool: Box<[u8]>,
    pub(super) body: Call,
    pub(super) reply_bound: Option<u32>,
    pub(super) first_read_check: u32,
}

/// Render context for replies that jig routes, by their call key rather than a staged part.
#[derive(Hash, Debug)]
pub(crate) struct JigCall {
    name: Box<[u8]>,
    tool: Box<[u8]>,
    render: JigRender,
    pending: u32,
    reply_bound: Option<u32>,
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
        call.decoded = stage(domain, channel.0, key.task, key.attempt, &call.name, &call.tool, body);
        let outputs = super::forge_route::step_engine(domain, env, engine::Event::Host(channel, host::In::Call(call)));
        super::route_engine_requests(domain, env, decision, outputs);
        return;
    }
    let context = JigCall {
        name: call.name.clone(),
        tool: call.tool.clone(),
        render,
        pending: 1,
        reply_bound: domain.attempt_reply_bound(channel.0),
    };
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
        JigCall {
            name: kept.name.clone(),
            tool: kept.tool.clone(),
            render: kept.render,
            pending: 1,
            reply_bound: kept.reply_bound,
        }
    };
    let mut flight = Flight::new(key, context.name, context.tool, context.render.flight());
    flight.reply_bound = context.reply_bound;
    if let Some(run) = domain.claimed_run(key.task, key.attempt) {
        flight.project = Some(run.project);
        flight.requester = Some(run.requester);
    }
    domain.call_renders.insert(right, flight).expect("render flights fit the fleet");
    ReplyTo::new(right)
}

pub(crate) fn arrival(domain: &mut Domain, channel: Token, call: IncomingCall) {
    let IncomingCall { run, attempt, name, tool, writes, deadline, decoded } = call;
    let status = if let Some(run) = domain.claimed_run(run.raw(), attempt.raw()) {
        super::forge_route::status_route::status_agent(run.executor)
    } else {
        false
    };
    let decoded = match decoded {
        CallInput::Tool(Call { tool: crate::Tool::See { .. }, .. }) if status => {
            let CallInput::Tool(body) = decoded else { unreachable!("see call") };
            stage(domain, channel, run.raw(), attempt.raw(), &name, &tool, body)
        }
        CallInput::Jig { .. } | CallInput::Tool(_) if status => host::Decoded::Answered(SettledAnswer::Host {
            error: true,
            body: b"This run has only the see tool for project tasks.".as_slice().into(),
        }),
        CallInput::Answered(answer) => host::Decoded::Answered(answer),
        CallInput::Jig { decoded, from } => {
            let call = Box::new(host::Call { run, attempt, name, tool, writes, deadline, decoded });
            domain.work.push(Work::JigCall { channel, call, from });
            return;
        }
        CallInput::Tool(body) => stage(domain, channel, run.raw(), attempt.raw(), &name, &tool, body),
    };
    domain.work.push(Work::Engine(engine::Event::Host(
        Channel(channel),
        host::In::Call(Box::new(host::Call { run, attempt, name, tool, writes, deadline, decoded })),
    )));
}

fn stage(
    domain: &mut Domain,
    channel: Token,
    task: u64,
    attempt: u64,
    name: &[u8],
    tool: &[u8],
    body: Call,
) -> host::Decoded {
    let body = super::checked_call(body, &domain.limits);
    let owner = domain.fresh_part();
    let completion = body.completion;
    let position = body.position;
    let recorded = !crate::translate::is_core_read(&body.tool);
    let connector = jig_domain_contract::Connector(domain.config.forge_connector);
    let (checks, first_read_check) = call_checks(domain, task, attempt, &body.tool);
    let reply_bound = domain.attempt_reply_bound(channel);
    let named_tasks: Box<[u64]> = if let crate::Tool::Amend { target, .. } = &body.tool {
        Box::new([*target])
    } else if let crate::Tool::Finding(crate::FindingCall::Triage { act, .. }) = &body.tool
        && let Some(run) = domain.claimed_run(task, attempt)
    {
        super::findings::named_for(domain, run.project, act)
    } else {
        Box::new([])
    };
    domain
        .staged_calls
        .insert(
            owner,
            Staged { task, attempt, name: name.into(), tool: tool.into(), body, reply_bound, first_read_check },
        )
        .expect("the staged call lives only through its fence");
    host::Decoded::Staged { owner, connector, completion, position, recorded, checks, named_tasks }
}

fn call_checks(domain: &Domain, task: u64, attempt: u64, tool: &crate::Tool) -> (Box<[host::CallCheck]>, u32) {
    use jig_domain_core::ToolKind;
    use jig_domain_core_vocabulary::notes::{Recall, Scope};
    let mut checks = List::with_capacity(5);
    if let Some(kind) = super::tool_kind(tool) {
        checks.push(host::CallCheck::Tool(kind)).expect("one tool family");
    }
    if let crate::Tool::Document { .. } = tool
        && let Some(run) = domain.claimed_run(task, attempt)
    {
        let scope = Scope::Goal { project: run.project, goal: task };
        let mut scopes = List::with_capacity(1);
        scopes.push(scope.clone()).expect("own goal");
        let recall = Recall::Search { scopes, query: Box::new([]) };
        checks.push(host::CallCheck::Tool(ToolKind::Recall { by: recall })).expect("document recall");
        checks.push(host::CallCheck::Tool(ToolKind::Note { scope })).expect("document write");
    }
    if let crate::Tool::ProposeSettingsNote { note, reason, .. } = tool
        && reason.len() <= skein_lib::usize_of(domain.limits.tasks.message_bytes)
    {
        let kind = ToolKind::Recall { by: Recall::Name { name: *note } };
        checks.push(host::CallCheck::Tool(kind)).expect("settings source recall");
    }
    let first = checks.len();
    if let Some(run) = domain.claimed_run(task, attempt) {
        super::forge_route::reads::checks(domain, run.project, tool, &mut checks);
    }
    (checks.into_boxed(), first)
}

pub(super) fn proof_diagnostic(domain: &mut Domain, outputs: &skein_lib::Queue<engine::Request>) {
    // The engine has already answered the fence. Observe its result; this does
    // not admit, synthesize or otherwise change the relay.
    let mut dropped = None;
    let mut invalid = false;
    for output in outputs {
        if let engine::Request::Ask(_, jig_domain_contract::Ask::Requests(requests::Ask::Drop { owner })) = output {
            dropped = domain.staged_calls.get(owner);
        }
        if let engine::Request::Now(Peer::Host(_, host::Down::Relayed { answer: Some(call), .. }))
        | engine::Request::Held(Peer::Host(_, host::Down::Relayed { answer: Some(call), .. })) = output
            && let SettledAnswer::Host { error: true, body } = &call.answer
            && body.as_ref() == b"invalid call"
        {
            invalid = true;
        }
    }
    if let Some(staged) = dropped
        && invalid
    {
        let reason = if staged.body.completion == 0 { "completion is zero" } else { "task attempt is not current" };
        super::diagnostics::emit(
            domain,
            crate::Fact::CallAdmissionRefused {
                task: staged.task,
                attempt: staged.attempt,
                tool: staged.tool.clone(),
                layer: "call-proof",
                reason,
            },
        );
    }
}

pub(super) fn admission_refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    staged: Staged,
    refusal: host::AdmissionRefusal,
) {
    let right = to.into_token();
    let reading = crate::translate::is_core_read(&staged.body.tool);
    let ops::Why::Denied { answer, findings } = refusal.refused.why else {
        refused(&env.limits, decision, ReplyTo::new(right), staged.tool);
        return;
    };
    if refusal.detail == host::AdmissionDetail::Read {
        let file = refusal.check_position > skein_lib::usize_of(staged.first_read_check);
        let rendered = CallAnswer::ToolDenied { answer, findings };
        let mut tool = staged.tool;
        let render = if let crate::Tool::See { line, from } = staged.body.tool {
            let reading = if file { super::see::SeeReading::File } else { super::see::SeeReading::Head };
            FlightRender::Settings {
                see: Some(Box::new(super::see::SeeFlight { line, reading })),
                from,
                requested: None,
                asked: None,
            }
        } else if let crate::Tool::ReadBranchFile { branch, .. } = staged.body.tool {
            tool = if file { b"read_file".as_slice().into() } else { b"read_branch".as_slice().into() };
            if file {
                FlightRender::Plain
            } else {
                FlightRender::ForgeRead(Box::new(skein_forge::api::Read::Branch { branch }))
            }
        } else {
            FlightRender::Plain
        };
        let mut flight = Flight::new(key, staged.name, tool, render);
        flight.reply_bound = staged.reply_bound;
        domain.call_renders.insert(right, flight).expect("engine admitted the read reply slot");
        super::forge_route::reads::refused(domain, key, "authority", "connector read denied", &rendered);
        return read(domain, ReplyTo::new(right), rendered);
    }
    let mut render = FlightRender::Plain;
    if let crate::Tool::Document { action, body } = &staged.body.tool {
        let checked = match refusal.detail {
            host::AdmissionDetail::Tool(jig_domain_core::ToolFamily::Recall) => Some(crate::NoteFamily::Recall),
            host::AdmissionDetail::Tool(jig_domain_core::ToolFamily::Note) => Some(crate::NoteFamily::Note),
            host::AdmissionDetail::Tool(_)
            | host::AdmissionDetail::Note(_)
            | host::AdmissionDetail::Read
            | host::AdmissionDetail::RunWrite
            | host::AdmissionDetail::Choice { .. }
            | host::AdmissionDetail::Delegation(_) => None,
        };
        render = FlightRender::Document(Box::new(DocumentFlight {
            action: *action,
            heading: super::document::heading(*action, body),
            checked,
        }));
    }
    let mut flight = Flight::new(key, staged.name, staged.tool, render);
    flight.reply_bound = staged.reply_bound;
    domain.call_renders.insert(right, flight).expect("engine admitted the reply slot");
    if reading {
        read(domain, ReplyTo::new(right), CallAnswer::ToolDenied { answer, findings });
    } else {
        let part = jig_domain_core::CallPart::ToolDenied { answer, findings };
        let event = engine::Event::Hosting(Hosting::Decided { to: ReplyTo::new(right), key, part });
        domain.work.push(Work::Engine(event));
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
        relay_payload(domain, env, decision, to, key, body, caller.as_deref(), None);
    }
}

pub(super) fn take_up(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    ask: requests::Ask,
    decided: Option<Box<jig_domain_core::CallPart>>,
) {
    let requests::Ask::Call { owner, to, key, caller, disposition, named_tasks, deadline, .. } = ask else {
        unreachable!("call take-up")
    };
    let Staged { name, tool, body, reply_bound, .. } =
        domain.staged_calls.remove(&owner).expect("take up the one staged call");
    if domain.settling.active() || domain.stopping {
        crate::stopping::call(domain, to);
        return;
    }
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let mut flight = Flight::new(key, name, tool, FlightRender::Plain);
    flight.project = Some(caller.delegation.project);
    flight.project_open = caller.project_open;
    flight.deadline = Some(deadline);
    flight.requester = Some(caller.delegation.requester);
    if let ops::Party::Task(requester) = caller.delegation.requester
        && let Some(parent) = caller.context.lineage.first()
        && parent.task == requester
        && parent.requester == (ops::Party::Deployment { project: caller.delegation.project })
        && let ops::Executor::Procedure { .. } = parent.executor
        && let ops::Payer::Party(person) = caller.context.payer
    {
        flight.read_payer = Some(person);
    }
    if super::forge_route::status_route::status_agent(caller.context.executor) {
        flight.see_access = super::see::Access::ProjectTasks;
    }
    flight.reply_bound = reply_bound;
    flight.how = call_how(&caller);
    flight.work_member = caller.context.recipes.is_some();
    assert!(domain.call_renders.insert(right, flight).is_ok(), "typed flights fit fleet calls");
    if disposition == requests::Disposition::Fresh && !admit_archive(domain, right, key, &body.tool) {
        return;
    }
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
        change_choice(domain, caller.delegation.project, changes)
    } else if let crate::Tool::Delegate { .. } = &body.tool {
        FlightRender::PersonRoles(Box::new([]))
    } else if let crate::Tool::Amend { amendment, .. } = &body.tool {
        FlightRender::Amended(crate::Changed::amendment(amendment))
    } else {
        FlightRender::Plain
    };
    let flight = domain.call_renders.get_mut(&right).expect("current typed flight");
    flight.render = render;
    flight.job = job;
    flight.page = page;
    if super::tools::resume_call(domain, env, decision, right, key, disposition, decided) {
        return;
    }
    let settings = super::settings_parts::Caller { tools: caller.tools, roster: caller.roster.clone() };
    if let crate::Tool::ProposeSettingsNote { .. } = &body.tool {
        domain.call_renders.get_mut(&right).expect("settings note flight").settings_caller = Some(Box::new(settings));
        relay_payload(domain, env, decision, to, key, body, None, Some((&caller, &named_tasks)));
    } else {
        relay_payload(domain, env, decision, to, key, body, Some(&settings), Some((&caller, &named_tasks)));
    }
}

fn call_how(caller: &requests::Caller) -> AskHow {
    let families = caller.tool_families;
    match caller.delegation.requester {
        ops::Party::Task(_) if caller.delegation.authority.tools.0 & families.message.0 != 0 => AskHow::Message,
        ops::Party::Person(person) if caller.tools.0 & families.delegate.0 != 0 => AskHow::Person(person),
        ops::Party::Task(_) | ops::Party::Person(_) | ops::Party::Deployment { .. } => AskHow::None,
    }
}

fn change_choice(domain: &Domain, project: u32, changes: &[crate::ChangeCall]) -> FlightRender {
    let mut producers = List::with_capacity(u32::try_from(changes.len()).expect("admitted change batch"));
    for change in changes {
        let charter = change.producer.unwrap_or(domain.forge.charters().change);
        producers.push(charter).expect("one producer per change");
    }
    FlightRender::Change(Box::new(ChangeChoice {
        named: match changes.first() {
            Some(change) => change.repository.clone(),
            None => None,
        },
        project,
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

/// Name refused person roles before settlement so retries keep the same feedback.
fn person_refusal(domain: &Domain, flight: &Flight, answer: SettledAnswer) -> SettledAnswer {
    let FlightRender::PersonRoles(_) = &flight.render else { return answer };
    let Some(kept) = &flight.kept else { return answer };
    if kept.executors.is_empty() {
        return answer;
    }
    let mut roles = List::with_capacity(u32::try_from(kept.executors.len()).expect("bounded executor findings"));
    for finding in &kept.executors {
        if let jig_domain_core_vocabulary::authority::Executor::Role(role) = finding.executor
            && !roles.as_slice().contains(&(finding.member, role))
        {
            roles.push((finding.member, role)).expect("one role per finding");
        }
    }
    if roles.is_empty() {
        return answer;
    }
    let SettledAnswer::Host { error: true, body } = &answer else { return answer };
    let mut capacity = body.len();
    for (_, role) in &roles {
        let digits = Decimal::of(u64::from(*role)).as_bytes().len();
        capacity = capacity
            .saturating_add(b"Person role  requires {\"role\":} in delegation.kinds; ".len())
            .saturating_add(digits.saturating_mul(2));
    }
    if capacity > skein_lib::usize_of(domain.limits.call_answer_bytes) {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    let mut words = Writer::new(capacity);
    for (_, role) in &roles {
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

fn admit_archive(domain: &mut Domain, right: Token, key: CallKey, tool: &crate::Tool) -> bool {
    if crate::translate::is_core_read(tool)
        || !super::call_needs_input(tool)
        || domain.archive_reads.len() < domain.archive_reads.capacity()
    {
        return true;
    }
    let flight = domain.call_renders.remove(&right).expect("current typed flight");
    super::diagnostics::emit(
        domain,
        crate::Fact::CallAdmissionRefused {
            task: key.task,
            attempt: key.attempt,
            tool: flight.tool,
            layer: "archive-read-room",
            reason: "archive read room full",
        },
    );
    answered(domain, ReplyTo::new(right), None);
    false
}

pub(crate) fn render(domain: &mut Domain, limits: &Limits, decision: &mut Decision, to: ReplyTo, answer: CallAnswer) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    // A flight dropped with its call has no host left to answer.
    let Some(flight) = domain.call_renders.get(&right) else { return };
    let key = flight.key.expect("decoded typed call");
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
                && problem.why == jig_domain_core_vocabulary::tasks::Refusal::Unknown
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
            ask: if is_decided(&answer) { flight.how } else { AskHow::None },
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
    let answer = change_refusal(domain, &flight, answer);
    let answer = person_refusal(domain, &flight, answer);
    let mut call = SettledCall { serial: 0, tool: flight.tool, answer };
    let recorded = !flight.render.is_core_read() && flight.kept.is_some();
    let answer_bytes = match flight.kept {
        Some(kept) if recorded => kept.bytes,
        Some(_) | None => Some(0),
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
fn change_refusal(domain: &Domain, flight: &Flight, answer: SettledAnswer) -> SettledAnswer {
    let FlightRender::Change(change) = &flight.render else { return answer };
    let Some(kept) = &flight.kept else { return answer };
    if kept.executors.is_empty() {
        return answer;
    }
    let SettledAnswer::Host { error: true, body } = &answer else { return answer };
    let mut producers = List::with_capacity(u32::try_from(kept.executors.len()).expect("bounded executor findings"));
    let mut capacity = body.len();
    for finding in &kept.executors {
        let index = usize::try_from(finding.member).expect("bounded change index");
        if let jig_domain_core_vocabulary::authority::Executor::Charter(charter) = finding.executor
            && change.producers.get(index) == Some(&charter)
            && !producers.as_slice().contains(&(finding.member, charter))
        {
            producers.push((finding.member, charter)).expect("one producer per finding");
            let member = u64::from(finding.member).checked_add(1).expect("change member");
            capacity = capacity
                .saturating_add(b"Change member : producer charter ; ".len())
                .saturating_add(Decimal::of(member).as_bytes().len())
                .saturating_add(Decimal::of(u64::from(charter)).as_bytes().len());
        }
    }
    if capacity > usize::try_from(domain.limits.call_answer_bytes).expect("u32 fits") {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    let mut words = Writer::new(capacity);
    for (index, charter) in &producers {
        let member = u64::from(*index).checked_add(1).expect("change member");
        words.put(b"Change member ").expect("measured refusal");
        words.put(Decimal::of(member).as_bytes()).expect("measured refusal");
        words.put(b": producer charter ").expect("measured refusal");
        words.put(Decimal::of(u64::from(*charter)).as_bytes()).expect("measured refusal");
        words.put(b"; ").expect("measured refusal");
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
#[expect(clippy::too_many_lines, reason = "setting fallback and inventory rendering share one host delivery")]
pub(crate) fn settings(
    domain: &mut Domain,
    to: ReplyTo,
    answer: Box<jig_domain_core::SettingsAnswer>,
    facts: Option<Box<host::SettingsFacts>>,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let flight = domain.call_renders.get(&right).expect("settings read flight");
    let FlightRender::Settings { see, from, requested, asked } = &flight.render else {
        unreachable!("settings rendering context")
    };
    let (project, head, scope_exists, listed) = match facts {
        Some(facts) => match *facts {
            host::SettingsFacts::Inventory(inventory) => (None, None, false, Some(inventory)),
            host::SettingsFacts::Setting { project, head, scope_exists } => {
                (Some(project), Some(head), scope_exists, None)
            }
        },
        None => (None, None, false, None),
    };
    let mut application = match head {
        Some(head) => super::tools::settings_value(domain, &answer, head),
        None => None,
    };
    let mut answer = answer;
    if let jig_domain_core::SettingsAnswer::Unknown = answer.as_ref()
        && let Some((
            setting @ Setting::Application { kind: kind @ (2 | 6 | 7 | 8 | 9 | 10 | 11 | 12), scope, number },
            revision,
        )) = *asked
        && let Some(newest) = head
        && (revision == 0 || revision == newest)
        && match kind {
            9 | 11 => scope == 0 && number > 0 && number <= jig_domain_core_vocabulary::people::NUMBERS,
            2 | 6 | 7 | 8 | 10 | 12 => scope_exists,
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
        && let Some(project) = project
        && domain.forge.setting(2, project, number).is_some()
    {
        Some(number)
    } else {
        None
    };
    let (repositories, people, forge_people, offer) = match listed {
        Some(listed) => (
            temper_engine_domain_see::forge::repositories(&domain.forge, listed.project),
            settings_people(domain, flight.requester, listed.project, &listed.members),
            inventory::forge_people(&domain.forge, listed.project),
            inventory::offer(listed.models),
        ),
        None => (Box::from([]), Box::from([]), Box::from([]), Box::from([])),
    };
    let delivery = match see {
        Some(see) => {
            // This read is authorized even if kind 14 is absent. Answer with the areas in force.
            let answer = if let Some((Setting::Application { kind: 14, scope, number: 1 }, 0)) = *asked
                && scope != 0
            {
                SeeAnswer::Areas(Box::new(temper_engine_domain_see::forge::areas(&domain.forge, scope)))
            } else {
                SeeAnswer::Settings(Box::new(SeeSettings {
                    answer: *answer,
                    repositories,
                    people,
                    forge_people,
                    offer,
                    application,
                    requested: *requested,
                    project_landing_rule,
                }))
            };
            HostDelivery::See { to, line: see.line.clone(), from: *from, answer: Box::new(answer) }
        }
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
fn settings_people(
    domain: &Domain,
    requester: Option<ops::Party>,
    project: u32,
    members: &[host::SettingsMember],
) -> Box<[ProjectPerson]> {
    let mut people = List::with_capacity(u32::try_from(members.len()).expect("bounded project members"));
    for member in members {
        match member.kind {
            jig_domain_core_vocabulary::people::Kind::Person => {}
            jig_domain_core_vocabulary::people::Kind::Service => continue,
        }
        people
            .push(ProjectPerson {
                person: member.person,
                role: member.role.number(),
                login: member.identity.login.clone(),
                forges: super::forge_route::person_forges(domain, project, member.person, &member.identity.key),
                you: requester == Some(ops::Party::Person(member.person)),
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
    let read = crate::boundary::Read::SettingsNote { to: right, call: Box::new(call) };
    match domain.archive_reads.insert(Some(read)) {
        Ok(id) => emit(
            decision,
            &env.limits,
            Delivery::Load {
                waiter: id.token(),
                range: crate::Range::Core(crate::CoreRange::ApplicationNotes(
                    jig_domain_core_vocabulary::notes::Range::Entry { name: note },
                )),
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
    env: &Env<Limits>,
    to: ReplyTo,
    call: Call,
    rows: Box<[crate::Record]>,
    cut: bool,
) {
    let right = to.into_token();
    let Some(flight) = domain.call_renders.get(&right) else { return };
    let (task, attempt) = (flight.task, flight.attempt);
    let crate::Tool::ProposeSettingsNote { note, revision, .. } = call.tool else { unreachable!("note source") };
    if cut || rows.len() > 1 {
        note_refused(domain, ReplyTo::new(right), b"settings note missing or exceeds load bounds");
        return;
    }
    let empty = rows.is_empty();
    let entry = if let Some(crate::Record::Core(jig_domain_core::Record::Notes(
        jig_domain_core_vocabulary::notes::Record::Entry(entry),
    ))) = rows.into_iter().next()
    {
        Some(Box::new(entry))
    } else {
        None
    };
    let check = Hosting::RecallLoadedNote { to: ReplyTo::new(right), task, attempt, name: note, revision, entry };
    let mut out = crate::engine::step(&mut domain.engine, env, engine::Event::Hosting(check));
    let Some(engine::Request::Now(Peer::Hosting(host::Assemble::LoadedNote { to, recall }))) = out.pop() else {
        unreachable!("checked recall answers in the same step")
    };
    assert!(to == ReplyTo::new(right) && out.is_empty(), "checked recall has one terminal");
    let entry = match recall {
        host::LoadedNote::Missing => {
            let words = if empty {
                b"settings note missing or exceeds load bounds".as_slice()
            } else {
                b"settings note missing"
            };
            note_refused(domain, ReplyTo::new(right), words);
            return;
        }
        host::LoadedNote::Inaccessible => {
            note_refused(domain, ReplyTo::new(right), b"settings note inaccessible");
            return;
        }
        host::LoadedNote::Moved { .. } => {
            note_refused(domain, ReplyTo::new(right), b"settings note revision moved; recall and submit its revision");
            return;
        }
        host::LoadedNote::Entry(entry) => entry,
    };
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

#[cfg(test)]
mod tests;
