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
use jig_domain_core::{SettledAnswer, SettledCall};
use skein_lib::{List, ReplyTo, Token};
use temper_engine_domain_reporting::host_reads;

pub use temper_engine_domain_boundary::{AskHow, HostDelivery, HostRequest};

use temper_engine_domain_reporting::calls::{self, ChangeChoice, JigCall, JigRender, WorkView};
pub(crate) use temper_engine_domain_reporting::calls::{DocumentFlight, Flight, FlightRender, Staged};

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
        call.decoded = stage(domain, channel.0, key.task, key.attempt, (&call.name, &call.tool, false), body);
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
        if let Some(kept) = domain.host_calls.jig_call_mut(&key) {
            kept.pending = kept.pending.checked_add(1).expect("pending replies fit the fleet");
        } else {
            domain.host_calls.begin_jig(key, context).expect("reply contexts fit admitted fleet calls");
        }
    }
    super::route_engine_requests(domain, env, decision, outputs);
}

/// Bind the key's context to the engine's reply once it gives a value to render.
/// Staged tools already have a flight under their reply, not under the call key.
pub(super) fn bind_jig(domain: &mut Domain, to: ReplyTo, key: CallKey) -> ReplyTo {
    let right = to.into_token();
    let Some(mut flight) = domain.host_calls.bind_jig(right, key) else { return ReplyTo::new(right) };
    if let Some(run) = domain.claimed_run(key.task, key.attempt) {
        flight.project = Some(run.project);
        flight.requester = Some(run.requester);
    }
    domain.host_calls.begin_render(right, flight).expect("render flights fit the fleet");
    ReplyTo::new(right)
}

pub(crate) fn arrival(domain: &mut Domain, channel: Token, call: IncomingCall) {
    let IncomingCall { run, attempt, name, tool, input, writes, deadline, decoded, start_contract } = call;
    let status = if let Some(run) = domain.claimed_run(run.raw(), attempt.raw()) {
        super::forge_route::status_route::status_agent(run.executor)
    } else {
        false
    };
    let decoded = match decoded {
        CallInput::Tool(Call { tool: crate::Tool::See { .. }, .. }) if status => {
            let CallInput::Tool(body) = decoded else { unreachable!("see call") };
            stage(domain, channel, run.raw(), attempt.raw(), (&name, &tool, start_contract), body)
        }
        CallInput::Jig { .. } | CallInput::Tool(_) if status => host::Decoded::Answered(SettledAnswer::Host {
            error: true,
            body: b"This run has only the see tool for project tasks.".as_slice().into(),
        }),
        CallInput::Answered(answer) => host::Decoded::Answered(answer),
        CallInput::Jig { decoded, from } => {
            let call = Box::new(host::Call { run, attempt, name, tool, input, writes, deadline, decoded });
            domain.work.push(Work::JigCall { channel, call, from });
            return;
        }
        CallInput::Tool(body) => stage(domain, channel, run.raw(), attempt.raw(), (&name, &tool, start_contract), body),
    };
    domain.work.push(Work::Engine(engine::Event::Host(
        Channel(channel),
        host::In::Call(Box::new(host::Call { run, attempt, name, tool, input, writes, deadline, decoded })),
    )));
}

fn stage(
    domain: &mut Domain,
    channel: Token,
    task: u64,
    attempt: u64,
    (name, tool, start_contract): (&[u8], &[u8], bool),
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
    } else if let crate::Tool::Finding(crate::FindingCall::Show { .. }) = &body.tool
        && let Some(run) = domain.claimed_run(task, attempt)
        && let Some(triager) = super::findings::triager(domain, run.project)
    {
        Box::new([triager])
    } else {
        Box::new([])
    };
    let answers = if let crate::Tool::Decided(call) = &body.tool { call.answers } else { None };
    domain
        .host_calls
        .stage(
            owner,
            Staged {
                task,
                attempt,
                name: name.into(),
                tool: tool.into(),
                body,
                reply_bound,
                first_read_check,
                start_contract,
            },
        )
        .expect("the staged call lives only through its fence");
    host::Decoded::Staged { owner, connector, completion, position, recorded, checks, named_tasks, answers }
}

fn call_checks(domain: &Domain, task: u64, attempt: u64, tool: &crate::Tool) -> (Box<[host::CallCheck]>, u32) {
    use jig_domain_core::ToolKind;
    use jig_domain_core_vocabulary::notes::{Recall, Scope};
    let mut checks = List::with_capacity(5);
    if let crate::Tool::Decided(call) = tool
        && domain.forge.copy(task).is_some()
    {
        checks
            .push(host::CallCheck::CharterTool {
                charter: temper_engine_domain_room::COPY_CHAT_CHARTER,
                tool: ToolKind::Control,
                instead: call.answers.is_some().then_some(ToolKind::Message { target: task }),
            })
            .expect("one tool family");
    } else if let Some(kind) = super::tool_kind(tool) {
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
            dropped = domain.host_calls.staged(owner);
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
        let render = if let crate::Tool::See { line, from, page } = staged.body.tool {
            let reading = if file { super::see::SeeReading::File } else { super::see::SeeReading::Head };
            FlightRender::Settings {
                see: Some(Box::new(super::see::SeeFlight { line, page, reading })),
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
        domain.host_calls.begin_render(right, flight).expect("engine admitted the read reply slot");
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
    domain.host_calls.begin_render(right, flight).expect("engine admitted the reply slot");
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
        drop(domain.host_calls.take_render(&right));
        crate::stopping::call(domain, to);
        return;
    }
    if let Some(flight) = domain.host_calls.render_mut(&right)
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
    let requests::Ask::Call { owner, to, key, caller, disposition, named_tasks, deadline, answering } = ask else {
        unreachable!("call take-up")
    };
    let Staged { name, tool, body, reply_bound, start_contract, .. } =
        domain.host_calls.take_staged(&owner).expect("take up the one staged call");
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
    let offers_start =
        start_contract && caller.tools.0 & caller.context.authority.tools.0 & caller.tool_families.delegate.0 != 0;
    flight.work =
        match (caller.context.recipes.is_some(), offers_start, caller.context.ended_by == ops::EndedBy::Standing) {
            (true, true, _) => WorkView::RecipeStart,
            (true, false, _) => WorkView::LegacyMember,
            (false, true, true) => WorkView::StandingStart,
            (false, true, false) | (false, false, _) => WorkView::Plain,
        };
    assert!(domain.host_calls.begin_render(right, flight).is_ok(), "typed flights fit fleet calls");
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
        let mut calls = List::with_capacity(u32::try_from(changes.len()).expect("admitted change batch"));
        for change in changes {
            calls.push(change).expect("one call per change");
        }
        change_choice(domain, caller.delegation.project, calls.as_slice())
    } else if let crate::Tool::Start { batch } = &body.tool {
        let mut calls = List::with_capacity(u32::try_from(batch.len()).expect("admitted start batch"));
        for start in batch {
            calls.push(&start.call).expect("one call per start");
        }
        change_choice(domain, caller.delegation.project, calls.as_slice())
    } else if let crate::Tool::Delegate { .. } = &body.tool {
        FlightRender::PersonRoles(Box::new([]))
    } else if let crate::Tool::Amend { amendment, .. } = &body.tool {
        FlightRender::Amended(crate::Changed::amendment(amendment))
    } else {
        FlightRender::Plain
    };
    let flight = domain.host_calls.render_mut(&right).expect("current typed flight");
    flight.render = render;
    flight.job = job;
    flight.page = page;
    if super::tools::resume_call(domain, env, decision, right, key, disposition, decided) {
        return;
    }
    let settings = super::settings_parts::Caller { tools: caller.tools, roster: caller.roster.clone() };
    let facts = super::tools::CallFacts { caller: &caller, named: &named_tasks, answering: answering.as_ref() };
    if let crate::Tool::ProposeSettingsNote { .. } = &body.tool {
        domain.host_calls.render_mut(&right).expect("settings note flight").settings_caller = Some(Box::new(settings));
        relay_payload(domain, env, decision, to, key, body, None, Some(facts));
    } else {
        relay_payload(domain, env, decision, to, key, body, Some(&settings), Some(facts));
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

fn change_choice(domain: &Domain, project: u32, changes: &[&crate::ChangeCall]) -> FlightRender {
    let mut producers = List::with_capacity(u32::try_from(changes.len()).expect("admitted change batch"));
    let mut questions_ignored = false;
    for change in changes {
        questions_ignored |= change.questions_ignored;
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
        ignored: if questions_ignored {
            Box::new([b"Ignored questions: questions always go up.".as_slice().into()])
        } else {
            Box::new([])
        },
    }))
}

pub(super) fn change_ignored(domain: &mut Domain, right: Token, ignored: Box<[Box<[u8]>]>) {
    if !ignored.is_empty()
        && let Some(flight) = domain.host_calls.render_mut(&right)
        && let FlightRender::Change(change) = &mut flight.render
    {
        if change.ignored.is_empty() {
            change.ignored = ignored;
        } else {
            let mut notices = List::from_boxed(core::mem::replace(&mut change.ignored, Box::new([])));
            let count = u32::try_from(ignored.len()).expect("bounded change choice notices");
            notices.raise(notices.len().saturating_add(count));
            for line in ignored {
                notices.push(line).expect("room for every ignored choice");
            }
            change.ignored = notices.into_boxed();
        }
    }
}

fn admit_archive(domain: &mut Domain, right: Token, key: CallKey, tool: &crate::Tool) -> bool {
    if crate::translate::is_core_read(tool)
        || !super::call_needs_input(tool)
        || domain.archive_reads.len() < domain.archive_reads.capacity()
    {
        return true;
    }
    let flight = domain.host_calls.take_render(&right).expect("current typed flight");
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
    let Some(flight) = domain.host_calls.render(&right) else { return };
    let delivery = host_reads::render(&domain.forge, flight, ReplyTo::new(right), answer);
    emit(decision, limits, Delivery::Host(Box::new(delivery)));
}

pub(crate) fn rendered(domain: &mut Domain, to: ReplyTo, answer: SettledAnswer) {
    let right = to.into_token();
    let Some(settled) = host_reads::rendered(&mut domain.host_calls, &domain.limits, right, answer) else { return };
    if let Some(fact) = settled.diagnostic {
        super::diagnostics::emit(domain, fact);
    }
    let to = ReplyTo::new(right);
    if settled.recorded {
        domain.work.push(Work::Engine(engine::Event::Hosting(Hosting::Rendered {
            to,
            key: settled.key,
            call: settled.call,
        })));
    } else {
        answered(domain, to, Some(settled.call));
    }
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
    if let FlightRender::Settings { see: Some(_), .. } = &domain.host_calls.render(&right).expect("decoded read").render
    {
        super::see::forge_answered(domain, to, answer);
        return;
    }
    let flight = domain.host_calls.render_mut(&right).expect("a read answers its decoded flight");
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
    let flight = domain.host_calls.render(&right).expect("a read answers its decoded flight");
    let request = crate::boundary::delivery_output(Delivery::Host(Box::new(HostDelivery::Render {
        to,
        key: flight.key.expect("decoded read"),
        name: flight.name.clone(),
        tool: flight.tool.clone(),
        read: flight.render.read(),
        job: flight.job,
        page: flight.page,
        ask: AskHow::None,
        start_view: false,
        answer,
    })));
    assert!(super::now(domain, request), "read render door reserved");
}

/// A settings read crosses the same journal door as other fresh reads.
pub(crate) fn settings(
    domain: &mut Domain,
    to: ReplyTo,
    answer: Box<jig_domain_core::SettingsAnswer>,
    facts: Option<Box<host::SettingsFacts>>,
) {
    let right = to.into_token();
    let flight = domain.host_calls.render(&right).expect("settings read flight");
    let delivery = host_reads::settings(&domain.forge, flight, ReplyTo::new(right), answer, facts);
    let request = crate::boundary::delivery_output(Delivery::Host(Box::new(delivery)));
    assert!(super::now(domain, request), "settings read render door reserved");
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
    let Some(flight) = domain.host_calls.render(&right) else { return };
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
    domain.host_calls.render_mut(&right).expect("note flight").note_decoding = true;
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

pub(super) fn kept(
    domain: &mut Domain,
    right: Token,
    answer: &CallAnswer,
    executors: Box<[jig_domain_core_vocabulary::authority::ExecutorFinding]>,
) {
    calls::kept(&mut domain.host_calls, right, answer, executors);
}
