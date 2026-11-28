//! The core's immediate outputs: payload reads, preparation and the door
//! (jig's `domain/root.md`, 4; `testing/jig-test-domain/src/routes.rs`).
use super::{
    CallAnswer, Decision, Delivery, Domain, Env, HostRequest, Limits, List, PreparedWorkspace, Request, Work,
    forge_route, relay_call,
};
use crate::assemble::{finish_brief_plan, take_payload, take_sections};
use crate::boundary::Payload;
use alloc::boxed::Box;
use jig_domain_brief as brief;
use jig_domain_contract::parts;
use jig_domain_core as core;
use jig_domain_link::Grant;
use jig_domain_tasks as tasks;

#[expect(clippy::too_many_lines, reason = "one exhaustive dispatcher routes the core's immediate vocabulary")]
pub(crate) fn now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, now: core::Now) {
    match now {
        core::Now::PartBusy { key } => {
            domain.work.push(Work::Core(core::Event::Fleet(jig_domain_fleet::Event::PartBusy {
                run: skein_lib::Token::new(key.task),
                attempt: skein_lib::Token::new(key.attempt),
                part: key.number,
            })));
        }
        core::Now::Ask { channel, run, attempt, number, bytes } => {
            let request = Request::Worker(crate::WorkerRequest::Host(Box::new(HostRequest::Ask {
                channel,
                run,
                attempt,
                number,
                bytes,
            })));
            let _sent = super::now(domain, request);
        }
        core::Now::Link(value) => link_now(domain, value),
        core::Now::RelayBusy { channel, run, attempt, call } => {
            let delivery = super::host_route::busy(channel, run, attempt, call);
            assert!(super::now(domain, crate::boundary::delivery_output(delivery)), "busy answer door reserved");
        }
        core::Now::CallBusy { to } => crate::stopping::call(domain, to),
        core::Now::Call { to, run, attempt, call } => {
            if domain.settling.active() {
                crate::stopping::call(domain, to);
            } else {
                super::host_route::decode(domain, to, run.raw(), attempt.raw(), call);
            }
        }
        core::Now::DropCall { call } => {
            domain.hub_link.forget_call(&call.name);
            let request = Request::Worker(crate::WorkerRequest::Host(Box::new(HostRequest::Dropped { call })));
            let _sent = super::now(domain, request);
        }
        core::Now::Undelivered { message, .. } => drop(take_payload(domain, message.words)),
        core::Now::SettledCallRefused { to, name, .. } => {
            super::host_route::refused(domain, &env.limits, decision, to, name);
        }
        core::Now::SignInRefused { to } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::SignInRefused { to }));
        }
        core::Now::WatchRefused { watcher, why } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::WatchRefused { watcher, why }));
        }
        core::Now::RunText { watcher, turn, from, to, text, cut, call, writing } => {
            let request =
                Request::Party(crate::PartyRequest::RunText { watcher, turn, from, to, text, cut, call, writing });
            let _sent = super::now(domain, request);
        }
        core::Now::Activate { context } => {
            let ready = domain.ready() && crate::domain::within_budget(domain, &env.limits);
            domain.work.push(Work::Activate { context, ready });
        }
        core::Now::BriefFailed { task, failure } => {
            let counts = match failure.fate {
                brief::GatherFate::Capacity => "capacity",
                brief::GatherFate::Transient => "transient",
                brief::GatherFate::Infrastructure => "infrastructure",
                brief::GatherFate::Permanent => "permanent",
            };
            super::diagnostics::emit(domain, crate::Fact::BriefFailed { task, counts, reason: failure.reason() });
        }
        core::Now::RunPreparationFailed { task } => {
            drop(domain.brief_document_titles.remove(&task));
            drop(domain.job_workspaces.remove(&task));
        }
        core::Now::RunPrepared {
            task,
            attempt,
            conversation,
            live,
            charter,
            run,
            messages,
            saved,
            transcript,
            parts,
            answered,
            grants,
            brief,
            workspace,
        } => {
            let prepared = Prepared {
                task,
                attempt,
                conversation,
                live,
                charter,
                run,
                messages,
                saved,
                transcript,
                parts,
                answered,
                grants,
                brief,
                workspace,
            };
            run_prepared(domain, env, prepared);
        }
        core::Now::DropAssignment { task } => {
            drop(domain.job_workspaces.remove(&task));
            if let Some(assignment) = crate::link::take_assignment(domain, task) {
                domain.release_bytes(
                    crate::budget::assignment_bytes(&assignment),
                    "dropped assignment turns and sections were held",
                );
            }
        }
        core::Now::TaskRead { to, key: _, answer } => super::host_route::read(domain, to, CallAnswer::TaskRead(answer)),
        core::Now::ProposalRead { to, key: _, answer } => super::see::proposal::answered(domain, to, answer),
        core::Now::SettingsAnswer { to, key: _, answer } => super::host_route::settings(domain, to, answer),
        core::Now::PersonAnswer { to, key: _, answer } => super::see::person::answered(domain, to, *answer),
        core::Now::EffectAnswer { to, key: _, part } => {
            let answer = CallAnswer::from_core(&part).expect("effect wait answer");
            relay_call(domain, &env.limits, decision, to, answer);
        }
        core::Now::NoteBusy { to, key: _ } => {
            relay_call(domain, &env.limits, decision, to, CallAnswer::NoteRefused(jig_domain_notes::Refusal::Busy));
        }
        core::Now::RestoreRefused => {
            domain.stop_core();
        }
        core::Now::Account(request) => {
            assert!(super::now(domain, Request::Account(request)), "admitted account output fits the door");
        }
        core::Now::NotesIndexed { owner, lines, more } => {
            forge_route::status_route::notes_indexed(domain, env, owner, lines, more);
        }
        core::Now::NotesRecalled { owner, entries, more: _ } => {
            forge_route::status_route::notes_recalled(domain, env, owner, entries);
        }
        core::Now::NotesRefused { owner, why: _ } => {
            forge_route::status_route::notes_refused(domain, env, owner);
        }
    }
}

fn link_now(domain: &mut Domain, value: core::LinkNow) {
    match value {
        core::LinkNow::Asked { channel, run, attempt, number, answer } => {
            let delivery =
                Delivery::Link { channel, down: jig_domain_host::LinkDown::Asked { run, attempt, number, answer } };
            assert!(super::now(domain, crate::boundary::delivery_output(delivery)), "ask answer door reserved");
        }
        core::LinkNow::Relayed { channel, run, attempt, call, answer } => {
            let delivery = super::host_route::relayed(domain, channel, run, attempt, call, answer);
            assert!(super::now(domain, crate::boundary::delivery_output(delivery)), "read answer door reserved");
        }
        core::LinkNow::DropPayload { payload } => {
            if let Some(payload) = take_payload(domain, payload) {
                domain.release_bytes(crate::budget::payload_bytes(&payload), "dropped turn payload was held");
            }
        }
        core::LinkNow::PartPayload { run, attempt, part, body } => {
            if let Some(payload) = domain.hub_link.payload(body) {
                let bytes = crate::budget::payload_bytes(payload);
                domain.release_bytes(bytes, "part payload moved into the core");
            }
            crate::link::route(domain, jig_domain_hub_link::Event::PartPayload { run, attempt, part, body });
        }
        core::LinkNow::TurnPayload { run, attempt, turn, body } => {
            crate::link::route(domain, jig_domain_hub_link::Event::TurnPayload { run, attempt, turn, body });
        }
        core::LinkNow::AnswerPayload { run, attempt, payload, worker, window } => {
            crate::link::answer(domain, run, attempt, payload, worker, window);
        }
        core::LinkNow::AcceptedTurn { payload, task, attempt, turn, accepted } => {
            crate::link::route(
                domain,
                jig_domain_hub_link::Event::AcceptedTurn { payload, task, attempt, turn, accepted },
            );
        }
        core::LinkNow::RefusedPayload { request, problem } => {
            if forge_route::follow_make_refused(domain, request.raw(), problem.why) {
                return;
            }
            if let Some(value) = domain.hub_link.payload(request) {
                let bytes = crate::budget::payload_bytes(value);
                let answer =
                    if let Payload::Answer { task, attempt, .. } = value { Some((*task, *attempt)) } else { None };
                domain.release_bytes(bytes, "refused turn payload was held");
                if let Some(key) = answer {
                    domain.forge_left.remove(&key);
                }
            }
            domain.answer_parts.remove(&request);
            crate::link::route(domain, jig_domain_hub_link::Event::RefusedPayload { request, problem });
        }
    }
}

fn workspace_facts_waiting(domain: &Domain, context: &tasks::RunContext) -> bool {
    if domain.forge.workspace_reads_waiting() {
        return true;
    }
    match context.requester {
        tasks::Party::Task(parent) => domain.forge.producer_workspace_waiting(context.task, parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => false,
    }
}

fn waiting_for_goal_workspace(domain: &Domain, context: &parts::Preparation) -> bool {
    let charter = match context.executor {
        tasks::Executor::Agent { charter } => charter,
        tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => return false,
    };
    let Some(charter) = domain.engine.core().charter(charter) else { return false };
    !crate::no_workspace(&charter.policy) && domain.forge.goal_workspace_waiting(context.task, charter.policy.modify)
}

pub(super) fn plan_brief(domain: &mut Domain, env: &Env<Limits>, context: Box<parts::Preparation>) {
    if waiting_for_goal_workspace(domain, &context) {
        keep_plan_wait(domain, context);
        return;
    }
    let workspace = if let Some(mut run) = domain.engine.core().tasks.run_context(context.task) {
        run.project = context.project;
        run.requester = context.requester;
        run.saved.clone_from(&context.saved);
        run.spec.clone_from(&context.spec);
        run.executor = context.executor;
        let workspace = forge_route::run_workspace(domain, env, &run, context.root);
        if workspace.is_none() && workspace_facts_waiting(domain, &run) {
            keep_plan_wait(domain, context);
            return;
        }
        workspace
    } else {
        None
    };
    let design = match &workspace {
        Some(workspace) => !workspace.designs.is_empty(),
        None => false,
    };
    let workspace = match workspace {
        Some(workspace) => match keep_workspace(domain, env, context.task, workspace) {
            Some(items) => parts::Workspace::Items(items),
            None => parts::Workspace::Unprepared,
        },
        None => parts::Workspace::Unprepared,
    };
    finish_brief_plan(domain, env, &context, workspace, design);
}

fn keep_workspace(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut workspace: forge_route::RunWorkspace,
) -> Option<parts::Items> {
    let claim_names = forge_route::claim_names(domain, &env.limits, task, &workspace.names, &workspace.designs)?;
    let mut holds = List::with_capacity(env.limits.tasks.holdings);
    for name in &workspace.names {
        holds.push(forge_route::hub_name(domain.config.forge_connector, name, &env.limits.tasks)?).ok()?;
    }
    let mut credentials = List::with_capacity(env.limits.forge.resources_per_task);
    for repository in &workspace.workspace.repositories {
        if !credentials.as_slice().contains(&repository.identity) {
            credentials.push(repository.identity).expect("one identity per repository");
        }
    }
    let token = domain.hub_link.fresh();
    let items = parts::Items {
        token,
        size: workspace.size,
        writes: ::core::mem::replace(&mut workspace.writes, Box::new([])),
        holds: holds.into_boxed(),
        credentials: credentials.into_boxed(),
    };
    let inserted = domain.run_workspaces.insert((task, token), PreparedWorkspace { workspace, claim_names });
    assert!(inserted.expect("one part per live task").is_none(), "one workspace per token");
    Some(items)
}

fn keep_plan_wait(domain: &mut Domain, context: Box<parts::Preparation>) {
    assert!(
        domain.waiting_workspaces.insert(context.task, context).expect("one plan per live task").is_none(),
        "one outstanding plan per task"
    );
}

pub(super) fn abandon_brief(domain: &mut Domain, task: u64) {
    drop(domain.waiting_workspaces.remove(&task));
}

/// Retry only after the forge changes: a taking, its confirmation or a drift release.
pub(super) fn resume_workspaces(domain: &mut Domain, env: &Env<Limits>) {
    let mut ready = List::with_capacity(env.limits.tasks.tasks);
    for (&task, preparation) in &domain.waiting_workspaces {
        if !waiting_for_goal_workspace(domain, preparation) {
            ready.push(task).expect("waiting workspaces bounded by live tasks");
        }
    }
    for task in &ready {
        let context = domain.waiting_workspaces.remove(task).expect("collected preparation wait");
        plan_brief(domain, env, context);
    }
}

pub(super) fn take_workspace(domain: &mut Domain, task: u64, workspace: &[parts::PartRef]) -> PreparedWorkspace {
    for item in workspace {
        if item.connector == domain.config.forge_connector {
            return domain.run_workspaces.remove(&(task, item.part)).expect("forge retains the prepared workspace");
        }
    }
    unreachable!("temper's forge always names its prepared workspace")
}

struct Prepared {
    task: u64,
    attempt: u64,
    conversation: u64,
    live: core::LiveAsk,
    charter: u32,
    run: Box<core::RunCharter>,
    messages: Box<[tasks::Word]>,
    saved: Box<[tasks::SavedResource]>,
    transcript: Box<[Box<[u8]>]>,
    parts: Box<[jig_domain_link::KeptPart]>,
    answered: Box<[core::CallKey]>,
    grants: Box<[Grant]>,
    brief: Box<[brief::GatherPlaced]>,
    workspace: Box<[parts::PartRef]>,
}

fn run_prepared(domain: &mut Domain, env: &Env<Limits>, prepared: Prepared) {
    let Prepared {
        task,
        attempt,
        conversation,
        live,
        charter,
        run,
        messages,
        saved,
        transcript,
        parts,
        answered,
        grants,
        brief,
        workspace: workspace_parts,
    } = prepared;
    for body in &transcript {
        domain.hold_bytes(skein_lib::len_u64(body.len()));
    }

    for part in &parts {
        domain.hold_bytes(skein_lib::len_u64(part.body.len()));
    }
    let PreparedWorkspace { workspace, claim_names } = take_workspace(domain, task, &workspace_parts);
    let mut records = List::with_capacity(domain.limits.call_records);
    for key in answered {
        let answer = super::call_answer(domain, key).expect("live call part has its connector answer");
        records
            .push(crate::CallRecord { key, answer, settled: domain.engine.core().call_settled.get(&key).cloned() })
            .expect("retained call bound");
    }
    let application_parts = crate::boundary::AssignmentParts {
        sections: take_sections(domain, task, brief),
        saved: forge_route::saved_tags(&saved, domain.config.forge_connector)
            .expect("task saved names were admitted by the root"),
        workspace: workspace.workspace.clone(),
        workstream: workspace.workstream,
        answered: records.into_boxed(),
    };
    domain.assignment_parts.insert(task, application_parts).expect("one temper assignment per task");
    let assignment = jig_domain_hub_link::Assignment {
        parts,
        task,
        attempt,
        conversation,
        live,
        charter,
        run,
        brief: Box::new([]),
        messages,
        transcript,
        answered: domain.engine.core().settled_calls(task, attempt),
        grants,
    };
    let budget = assignment.run.budget;
    domain.hub_link.keep_assignment(assignment);
    drop(claim_workspace(domain, env, task, &workspace, claim_names));
    domain.work.push(Work::Core(core::Event::ClaimPrepared { task, attempt, budget }));
}

pub(super) fn claim_workspace(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    workspace: &forge_route::RunWorkspace,
    claim_names: Box<[super::forge::Name]>,
) -> Box<[tasks::Name]> {
    if workspace.names.is_empty() && workspace.designs.is_empty() {
        return Box::new([]);
    }
    let hub_writes = workspace_holds(domain, env, workspace);
    domain.work.push(Work::Forge(super::forge::Event::Names { task, resources: claim_names }));
    for name in &workspace.own_holds {
        domain.work.push(Work::Forge(super::forge::Event::Hold { entry: 0, task, resource: name.clone(), from: None }));
    }
    hub_writes
}

fn workspace_holds(domain: &Domain, env: &Env<Limits>, workspace: &forge_route::RunWorkspace) -> Box<[tasks::Name]> {
    let mut hub_writes = List::with_capacity(env.limits.tasks.holdings);
    for name in &workspace.names {
        let resource = forge_route::hub_name(domain.config.forge_connector, name, &env.limits.tasks)
            .expect("admitted forge branch name fits the hub's bound");
        hub_writes.push(resource).expect("workspace write bound fits hub");
    }
    hub_writes.into_boxed()
}
