//! Run admission, briefs and workspace preparation across the task, brief,
//! notes and account children (`domain/engine/vocabulary.md`, section 1.4, and `domain/engine/executors-transcripts.md`, section 1).

use super::briefs::{OptionalSelection, OptionalWrites};
use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::{
    Assignment, CarriedModels, ClaimedRun, Core, Limits, Output, RunCharter, RunProof,
    engine::store,
    routing::{NoteRoute, Work},
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_brief as brief;
use jig_domain_contract as contract;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo};

pub(crate) fn begin(core: &mut Core, task: u64) -> Option<u64> {
    let attempt = crate::fresh(&mut core.counters, crate::Family::Run)?;
    core.preparation.begin_attempt(task, attempt);
    Some(attempt)
}

#[expect(
    clippy::too_many_lines,
    reason = "one fenced preparation builds the exact allowance, grants and claim together"
)]
pub(crate) fn workspace_ready(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let Some(context) = core.preparation.copy_context(task) else {
        super::briefs::release(core, task, &mut out);
        return out;
    };
    core.runs.discard_results(task);
    let Some(workspace) = core.preparation.workspace(task) else { return out };
    if workspace.unprepared {
        return hold_workspace(
            core,
            work,
            task,
            Box::from(b"The run's required workspace could not be prepared".as_slice()),
        );
    }
    let guide_limit = workspace.guide_limit;
    let attempt = core.preparation.attempt(task).expect("workspace owns a preparation attempt");
    core.preparation.discard_credentials(task);
    let Some(current) = super::parts::preparation_facts(core, &context) else {
        return wait_for_preparation(core, work, task);
    };
    let admitted = match admit_workspace(core, env, &current, attempt) {
        Ok(admitted) => admitted,
        Err(writes) => return hold_workspace(core, work, task, writes.words()),
    };
    let allowance = match admitted {
        WorkspaceAdmission::Agent(allowance) => allowance,
        WorkspaceAdmission::Job => return super::jobs::prepared(core, env, work, current, attempt),
        WorkspaceAdmission::Wait => return wait_for_readiness(core, work, current),
        WorkspaceAdmission::Hold(why) => return hold(core, work, task, why),
    };
    let transcript = core.runs.take_transcript(task).expect("rendered task owns loaded transcript");
    let mut grants = List::with_capacity(env.limits.fleet.grants);
    for binding in &allowance.choice.accounts {
        let fact = core.accounts.source(binding.source).expect("selected source");
        if fact.kind != jig_domain_accounts::Kind::None {
            let Some(grant) = core.accounts.source_grant(binding.source, env.now) else {
                return wait_for_readiness(core, work, current);
            };
            grants.push(grant).expect("provider grant room");
        }
    }
    for number in core.run_credentials(task) {
        let Some(grant) = core.accounts.credential_grant(*number, env.now) else {
            return wait_for_readiness(core, work, context);
        };
        let mut present = false;
        for kept in &grants {
            if kept.form.table() == grant.form.table() && kept.account == grant.account {
                present = true;
            }
        }
        if !present {
            grants.push(grant).expect("credential grant room");
        }
    }
    if !core.runs.claim_room(task) {
        return route_preparation_failed(
            core,
            work,
            task,
            brief::GatherFailure {
                fate: brief::GatherFate::Capacity,
                section: b"run",
                words: Box::from(b"no room for its proof".as_slice()),
            },
        );
    }
    // A task's earlier tries do not close this window (jig/docs/design/domain/engine/executors-transcripts.md, 1).
    let moved =
        transcript.moved || window_moved(core, task, &allowance.choice.accounts, &allowance.choice.policy.model);
    let mut resume = !moved
        && !transcript.closed
        && !transcript.cut
        && core.charter_of(task).policy.resume
        && transcript.bytes <= u64::from(core.settings.configured().resume_bytes);
    let charter = core.charter_of(task);
    let project_words = super::parts::project_words(core, task);
    let row = core.tasks.task(task).expect("live task");
    let standing = row.flags.ended_by == tasks::EndedBy::Standing;
    let own = row.instructions();
    let mut session_end = None;
    let mut reasons = context.reasons;
    if standing {
        if let Some(session) = row.session() {
            if context.session_wake {
                let model = &allowance.choice.policy.model;
                session_end = tasks::session_end(
                    session,
                    tasks::SessionWake {
                        talk: tasks::talk_state(row.talk(), row.session(), env.wall),
                        at: env.wall,
                        span: tasks::quiet_span(model.cache_life_ms),
                        bytes: transcript.bytes,
                        bound: tasks::context_bound(model.window),
                        kinds: context.session_kinds,
                        offered: super::parts::offered_kinds(
                            charter,
                            project_words,
                            own.is_some(),
                            session.reasons,
                            true,
                        ),
                        resumable: resume && transcript.last.is_some(),
                    },
                );
            }
            if session_end.is_none() {
                reasons = session.reasons;
            }
        }
        if row.session().is_none() || session_end.is_some() {
            resume = false;
        }
    }
    // Keep the verdict before replacing the proof and consuming its window (domain/engine/executors-transcripts.md, 1).
    let earlier_window = transcript.window.is_some()
        || match core.runs.proof(task) {
            Some(proof) => proof.window.is_some(),
            None => false,
        };
    let fresh = if resume || !charter.policy.resume || !earlier_window {
        None
    } else if moved {
        Some(tasks::Fresh::Moved)
    } else if transcript.closed {
        Some(tasks::Fresh::Closed)
    } else if transcript.cut {
        Some(tasks::Fresh::Cut)
    } else if transcript.bytes > u64::from(core.settings.configured().resume_bytes) {
        Some(tasks::Fresh::Limit)
    } else {
        Some(tasks::Fresh::Session)
    };
    let conversation = if resume && transcript.last.is_some() { transcript.from } else { attempt };
    let instructions = super::parts::run_instructions(charter, project_words, own, reasons, standing);
    let offered = super::parts::offered_kinds(charter, project_words, own.is_some(), reasons, standing);
    let messages = start_messages(context.inbox, env.limits.tasks.run_inbox, offered);
    let mut proof = start_proof(core, task, attempt, conversation, &messages);
    proof.charter = Some(charter.number);
    proof.host = allowance.choice.placement.kind;
    proof.placement = Some(allowance.choice.placement.channel);
    if proof.host == jig_domain_fleet::HostKind::Worker {
        proof.worker = match core.fleet.channel_worker(allowance.choice.placement.channel) {
            Some(position) => Some(position.checked_add(1).expect("worker setting number")),
            None => None,
        };
    }
    proof.accounts.clone_from(&allowance.choice.accounts);
    proof.window = if resume {
        match transcript.window {
            Some((attempt, turn)) => Some(crate::CurrentWindow { attempt, turn, closed: false }),
            None => None,
        }
    } else {
        None
    };
    proof.credentials = take_credentials(core, task);
    let parts = if resume && transcript.last.is_some() {
        core.calls.resumed_parts(task, attempt, transcript.bytes, core.settings.configured().resume_bytes)
    } else {
        Box::new([])
    };
    let turns = if resume { core.resumed_turns(transcript) } else { Box::new([]) };
    if turns.is_empty() {
        proof.holding_offers = Box::from(core.preparation.holding_offers(task));
    }
    let mut policy = allowance.choice.policy;
    let mut sources = List::with_capacity(tasks::MODELS.checked_add(1).expect("main source"));
    let mut models = List::with_capacity(tasks::MODELS.checked_add(1).expect("main model"));
    models.push(&mut policy.model).expect("main model");
    for model in &mut policy.alternatives {
        models.push(model).expect("retained alternatives");
    }
    for model in models.into_boxed() {
        let provider = core.provider(model).expect("selected model provider");
        let mut grant = None;
        for binding in &allowance.choice.accounts {
            if binding.provider == provider {
                let kind = core.model_on_source(model, binding.source).expect("checked model way");
                if kind != jig_domain_accounts::Kind::None {
                    grant = Some(binding.source);
                }
            }
        }
        sources.push(grant).expect("one grant per retained model");
    }
    proof.endpoint = Some(policy.model.endpoint);
    core.runs.claim(task, proof);
    policy.instructions = instructions;
    policy.resume = resume;
    let row = core.tasks.task(task).expect("prepared task");
    let carried_models = if core.fleet.channel_models(allowance.choice.placement.channel) {
        core.carried_models(task, &policy)
    } else {
        CarriedModels::All
    };
    let run = RunCharter {
        carried_models,
        revision: row.settings.run.expect("prepared revision"),
        ended_by: context.ended_by,
        conversation: row.flags.conversation,
        sources: sources.into_boxed(),
        accounts: allowance.choice.accounts,
        placement: allowance.choice.placement,
        policy,
        contract: context.contract,
        authority: context.authority,
        budget: allowance.spend,
    };
    let source = match core.project_charter_set(row.project, row.charters) {
        Some(set) => set.source.clone(),
        None => Box::new([]),
    };
    let claim_sources =
        tasks::ClaimSources { build: Box::from(core.config.build()), settings: run.revision, source, guide_limit };
    let assignment = Box::new(Assignment {
        live: crate::LiveAsk { text: run.conversation, reasoning: false, input: run.conversation },
        task,
        attempt,
        conversation,
        charter: core.charter_of(task).number,
        run: Box::new(run),
        messages,
        transcript: turns,
        parts,
        answered: Box::new([]),
        grants: grants.into_boxed(),
        brief: Box::new([]),
    });
    let version = core.charter_version(task).expect("agent charter version");
    let kinds = match allowance.choice.placement.kind {
        jig_domain_fleet::HostKind::Engine => jig_domain_fleet::Kinds::Engine,
        jig_domain_fleet::HostKind::Worker => jig_domain_fleet::Kinds::Workers,
    };
    let run = ClaimedRun::Agent {
        assignment,
        saved: context.saved,
        settled_parts: Box::new([]),
        unrendered: Box::new([]),
        kinds,
        version,
    };
    let pending =
        super::claim::Pending::new(task, attempt, offered, session_end, fresh, run).with_sources(claim_sources);
    super::claim::begin(core, env, work, pending)
}

pub(crate) fn start_messages(inbox: Box<[tasks::Word]>, most: u32, offered: tasks::Reasons) -> Box<[tasks::Word]> {
    // Reserve room for reminders and met entries. Offers of new holdings
    // fill the rest with ordinary messages, in message-number order.
    let mut holding_room = 0_u32;
    for word in &inbox {
        if holding_room == most {
            break;
        }
        if tasks::holding_entry(&word.kind) {
            holding_room = holding_room.checked_add(1).expect("bounded holding entries");
        }
    }
    let mut ordinary_room = most.checked_sub(holding_room).expect("holding room is bounded");
    let mut messages = List::with_capacity(most);
    for word in inbox {
        let room = if tasks::holding_entry(&word.kind) { &mut holding_room } else { &mut ordinary_room };
        if *room == 0 || !tasks::offered(&word, offered) {
            continue;
        }
        *room = room.checked_sub(1).expect("start inbox has room for word");
        messages.push(word).expect("start inbox bound");
    }
    messages.into_boxed()
}

pub(crate) fn start_proof(
    _core: &Core,
    task: u64,
    attempt: u64,
    conversation: u64,
    messages: &[tasks::Word],
) -> RunProof {
    let mut offered = None;
    let mut outstanding = List::with_capacity(u32::try_from(messages.len()).expect("bounded start inbox"));
    for word in messages {
        offered = Some(word.number);
        outstanding.push(word.number).expect("one id per assigned word");
    }
    let mut proof = RunProof::claimed(task, attempt, conversation, offered, jig_domain_fleet::HostKind::Worker);
    proof.outstanding = outstanding.into_boxed();
    proof
}

pub(super) enum WorkspaceAdmission {
    Agent(Box<crate::RunAllowance>),
    Job,
    Wait,
    Hold(tasks::Hold),
}

pub(super) fn admission(
    core: &Core,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    writes: Box<[authority::Write]>,
) -> WorkspaceAdmission {
    match context.executor {
        tasks::Executor::Agent { .. } => match core.run_admission(context, env.wall, writes) {
            crate::RunAdmission::Allow(allowance) => WorkspaceAdmission::Agent(allowance),
            crate::RunAdmission::Wait(_) => WorkspaceAdmission::Wait,
            crate::RunAdmission::Hold(why) => WorkspaceAdmission::Hold(why),
        },
        tasks::Executor::Job { .. } => match super::jobs::admission(core, context, env.wall, writes) {
            Ok(()) => WorkspaceAdmission::Job,
            Err(crate::RunAdmission::Wait(_)) => WorkspaceAdmission::Wait,
            Err(crate::RunAdmission::Hold(why)) => WorkspaceAdmission::Hold(why),
            Err(crate::RunAdmission::Allow(_)) => unreachable!("job admission has no run allowance"),
        },
        tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => unreachable!("workspace executor"),
    }
}

fn admit_workspace(
    core: &mut Core,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    attempt: u64,
) -> Result<WorkspaceAdmission, tasks::InvalidWrites> {
    let task = context.task;
    let workspace = core.preparation.workspace(task).expect("joined workspace");
    match core.tasks.check_run_writers(&env.limits.tasks, task, attempt, &workspace.holds) {
        Err(tasks::ClaimRefusal::Invalid(writes)) => return Err(writes),
        // Temporary contention takes the normal route through the claim.
        Ok(()) | Err(tasks::ClaimRefusal::Waiting(_) | tasks::ClaimRefusal::Full(_)) => {}
    }
    let mut admitted = admission(core, env, context, workspace.writes.clone());
    if let WorkspaceAdmission::Wait | WorkspaceAdmission::Hold(_) = admitted {
        return Ok(admitted);
    }
    let OptionalWrites::Planned(parts) = &workspace.optional else { unreachable!("workspace judged once") };
    if parts.is_empty() {
        core.preparation.workspace_mut(task).expect("joined workspace").optional =
            OptionalWrites::Selected(Box::new([]));
        return Ok(admitted);
    }
    let mut writes = List::from_boxed(workspace.writes.clone());
    writes.raise(core.authority.limits().writes);
    let mut holds = List::from_boxed(workspace.holds.clone());
    holds.raise(env.limits.tasks.holdings);
    let mut selected = List::with_capacity(u32::try_from(parts.len()).expect("bounded workspace connectors"));
    for part in parts {
        let mut kept = List::with_capacity(u32::try_from(part.writes.len()).expect("bounded optional writes"));
        for choice in &part.writes {
            let earlier_holds = holds.len();
            let earlier_writes = writes.len();
            if let Some(hold) = &choice.hold
                && !holds.as_slice().contains(hold)
            {
                holds.push(hold.clone()).expect("planned holds fit");
            }
            // A connector's verdict on the write does not reserve the tasks child's slot.
            if choice.hold.is_some()
                && core.tasks.check_run_writers(&env.limits.tasks, task, attempt, holds.as_slice()).is_err()
            {
                holds.truncate(earlier_holds);
                kept.push(false).expect("one decision per optional write");
                continue;
            }
            writes.push(choice.write.clone()).expect("planned writes fit");
            let candidate = admission(core, env, context, writes.to_boxed());
            let keep = if let WorkspaceAdmission::Agent(_) | WorkspaceAdmission::Job = candidate {
                admitted = candidate;
                true
            } else {
                holds.truncate(earlier_holds);
                writes.truncate(earlier_writes);
                false
            };
            kept.push(keep).expect("one decision per optional write");
        }
        selected
            .push(OptionalSelection { connector: part.connector, kept: kept.into_boxed() })
            .expect("one decision per part");
    }
    let workspace = core.preparation.workspace_mut(task).expect("joined workspace");
    workspace.writes = writes.into_boxed();
    workspace.holds = holds.into_boxed();
    workspace.optional = OptionalWrites::Selected(selected.into_boxed());
    Ok(admitted)
}

pub(super) fn take_credentials(core: &mut Core, task: u64) -> Box<[u32]> {
    core.preparation
        .workspace_mut(task)
        .expect("prepared workspace")
        .credentials
        .take()
        .expect("workspace credentials moved once")
}

fn hold_workspace(core: &mut Core, work: &mut Queue<Work>, task: u64, words: Box<[u8]>) -> Queue<Output> {
    let mut out = Queue::uncapped();
    clear_failed_preparation(core, task, &mut out);
    work.push(Work::Tasks(effects_hold(task, words)));
    out
}

pub(crate) fn effects_hold(task: u64, words: Box<[u8]>) -> tasks::Event {
    tasks::Event::HoldFrom {
        task,
        why: tasks::Hold::Effects,
        source: Box::new(tasks::HoldSource::Preparation { words }),
    }
}

pub(super) fn hold(core: &mut Core, work: &mut Queue<Work>, task: u64, why: tasks::Hold) -> Queue<Output> {
    let mut out = Queue::uncapped();
    clear_failed_preparation(core, task, &mut out);
    work.push(Work::Tasks(tasks::Event::HoldTask { task, why }));
    out
}

pub(super) fn wait_for_readiness(
    core: &mut Core,
    work: &mut Queue<Work>,
    context: Box<tasks::RunContext>,
) -> Queue<Output> {
    let task = context.task;
    let credentials = take_credentials(core, task);
    drop(core.preparation.keep_credentials(task, credentials));
    wait_for_preparation(core, work, task)
}

pub(super) fn wait_for_preparation(core: &mut Core, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    let mut out = Queue::uncapped();
    clear_failed_preparation(core, task, &mut out);
    work.push(Work::Tasks(tasks::Event::PreparationWaiting { task }));
    out
}

pub(crate) fn start_brief(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    if let Some(transcript) = core.runs.transcript_mut(task) {
        transcript.loaded = true;
    }
    let out = Queue::uncapped();
    let Some(context) = core.preparation.context(task) else {
        return out;
    };
    if core.tasks.task(task).is_none() {
        return out;
    }
    if !super::parts::preparation_current(core, context) {
        return out;
    }
    if core.runs.results(task).is_none()
        && let Some(ids) = core.preparation_ids(task)
        && !ids.is_empty()
    {
        return super::results::begin(core, work, task, ids);
    }
    if core.notes.busy() {
        crate::routing::effect::note::wait_for_notes(core, work, task, crate::runs::preparation::NoteBrief::Operation);
        return out;
    }
    if super::preferences::gather(core, env, work, task) || super::now::gather(core, work, task) {
        return out;
    }
    let context = core.preparation.context(task).expect("current preparation context");
    let current = core.tasks.task(task).expect("current preparation task");
    let mut scopes = List::with_capacity(env.limits.notes.scopes);
    if let Some(goal) = core.note_goal(current) {
        scopes.push(notes::Scope::Goal { project: context.project, goal }).expect("goal scope room");
    }
    scopes.push(notes::Scope::Project { project: context.project }).expect("project scope room");
    scopes.push(notes::Scope::Deployment).expect("deployment scope room");
    for resource in &context.authority.note_resources {
        let last = match &resource.pattern.last {
            tasks::Last::Exact(value) => notes::Last::Exact(value.clone()),
            tasks::Last::Open(value) => notes::Last::Open(value.clone()),
        };
        scopes
            .push(notes::Scope::Resources {
                project: context.project,
                connector: resource.connector,
                pattern: notes::Pattern { segments: resource.pattern.segments.clone(), last },
            })
            .expect("admitted note resource scope room");
    }
    let owner = core.begin_note_route(NoteRoute::Brief { task });
    work.push(Work::Notes(notes::Event::Index { owner, scopes, most: env.limits.notes.lines }));
    out
}

#[expect(clippy::too_many_lines, reason = "one ordered plan builds the core's sections")]
pub(crate) fn plan_brief(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    lines: List<notes::Line>,
    more: u32,
) -> Queue<Output> {
    let out = Queue::uncapped();
    let Some(context) = core.preparation.context(task) else {
        return out;
    };
    if !super::parts::preparation_current(core, context) {
        return out;
    }
    let text_limits = crate::BriefTextLimits {
        parts: env.limits.brief_parts,
        read_bytes: env.limits.brief.read_bytes,
        brief_bytes: env.limits.brief.brief_bytes,
    };
    let mut wanted = List::with_capacity(env.limits.brief.sections);
    let Some(task_text) = crate::read_brief_part(core, text_limits, task, crate::BriefPart::Spec) else {
        work.push(Work::PreparationFailed {
            task,
            failure: brief::GatherFailure {
                fate: brief::GatherFate::Permanent,
                section: b"task",
                words: Box::from(b"could not be read within its bounds".as_slice()),
            },
        });
        return out;
    };
    wanted
        .push(brief::Planned::Core {
            kind: brief::Core::Task,
            text: task_text,
            limit: env.limits.brief_core_budgets.task,
            priority: 0,
            required: true,
        })
        .expect("task brief room");
    let row = core.tasks.task(task).expect("current preparation task");
    if let Some(section) =
        crate::runs::holdings::section(row.connector_holdings(), env.limits.brief_core_budgets.holdings)
        && wanted.push(brief::Planned::Holdings(section)).is_err()
    {
        work.push(Work::PreparationFailed {
            task,
            failure: brief::GatherFailure {
                fate: brief::GatherFate::Permanent,
                section: b"holdings",
                words: Box::from(b"does not fit the brief's slots".as_slice()),
            },
        });
        return out;
    }
    if wanted.room() > 0
        && let Some(text) = crate::read_brief_part(
            core,
            text_limits,
            task,
            crate::BriefPart::Waiting { carried: env.limits.tasks.run_inbox },
        )
        && !text.is_empty()
    {
        wanted
            .push(brief::Planned::Core {
                kind: brief::Core::Waiting,
                text,
                limit: env.limits.brief.read_bytes,
                priority: 0,
                required: false,
            })
            .expect("waiting follows the required task section");
    }
    if !super::now::plan(core, &env.limits, work, task, &mut wanted) {
        return out;
    }
    if !context.dependencies.is_empty() || !context.spec.inputs.is_empty() {
        let Some(text) = crate::read_brief_part(core, text_limits, task, crate::BriefPart::Dependencies) else {
            work.push(Work::PreparationFailed {
                task,
                failure: brief::GatherFailure {
                    fate: brief::GatherFate::Permanent,
                    section: b"results",
                    words: Box::from(b"could not be read within its bounds".as_slice()),
                },
            });
            return out;
        };
        wanted
            .push(brief::Planned::Core {
                kind: brief::Core::Results,
                text,
                limit: env.limits.brief_core_budgets.dependencies,
                priority: 1,
                required: true,
            })
            .expect("dependency result section room");
    }
    if tail_wanted(core, task, context.tries.transient != 0) {
        let Some(text) = crate::read_brief_part(core, text_limits, task, crate::BriefPart::TranscriptTail) else {
            work.push(Work::PreparationFailed {
                task,
                failure: brief::GatherFailure {
                    fate: brief::GatherFate::Permanent,
                    section: b"transcript",
                    words: Box::from(b"could not be read within its bounds".as_slice()),
                },
            });
            return out;
        };
        wanted
            .push(brief::Planned::Core {
                kind: brief::Core::TranscriptTail,
                text,
                limit: env.limits.brief_core_budgets.tail,
                priority: 2,
                required: true,
            })
            .expect("tail brief room");
    }
    if !super::preferences::plan(core, &env.limits, work, task, &mut wanted) {
        return out;
    }
    plan_note_index(&mut wanted, &env.limits, &lines, more);
    if !context.delegates.is_empty()
        && wanted.room() > 0
        && let Some(text) = crate::read_brief_part(core, text_limits, task, crate::BriefPart::Delegates)
    {
        wanted
            .push(brief::Planned::Core {
                kind: brief::Core::Plan,
                text,
                limit: env.limits.brief_core_budgets.plan,
                priority: 3,
                required: false,
            })
            .expect("delegate section room");
    }
    if context.tries != tasks::Tries::NONE
        && wanted.room() > 0
        && let Some(text) = crate::read_brief_part(core, text_limits, task, crate::BriefPart::Attempts)
    {
        wanted
            .push(brief::Planned::Core {
                kind: brief::Core::Attempts,
                text,
                limit: env.limits.brief_core_budgets.attempts,
                priority: 4,
                required: false,
            })
            .expect("attempt brief room");
    }
    super::briefs::plan(core, env, work, task, wanted)
}

/// A saved window resumes only on its main model's endpoint (jig/docs/design/domain/engine/executors-transcripts.md, 1).
fn window_moved(core: &Core, task: u64, accounts: &[authority::AccountBinding], main: &crate::Model) -> bool {
    let Some(proof) = core.runs.proof(task) else { return false };
    if proof.window.is_none() {
        return false;
    }
    let mut kind = None;
    for binding in accounts {
        if binding.provider == main.provider {
            kind = Some(core.accounts.source(binding.source).expect("selected main source").kind);
        }
    }
    let kind = kind.expect("selected main binding");
    match proof.endpoint {
        Some(endpoint) => {
            endpoint != core.settings.configured().model_endpoint(main, kind).expect("checked main model way")
        }
        None => {
            for binding in &proof.accounts {
                if binding.provider == main.provider {
                    return match core.accounts.source(binding.source) {
                        Some(source) => {
                            (source.kind == jig_domain_accounts::Kind::Program)
                                != (kind == jig_domain_accounts::Kind::Program)
                        }
                        None => true,
                    };
                }
            }
            true
        }
    }
}

fn tail_wanted(core: &Core, task: u64, transient: bool) -> bool {
    let context = core.preparation.context(task).expect("brief owns a preparation context");
    let standing = context.ended_by == tasks::EndedBy::Standing;
    if standing && core.tasks.task(task).expect("preparing task").retry_notice().is_none() {
        return false;
    }
    let transcript = core.runs.transcript(task).expect("brief owns a loaded transcript");
    if transcript.closed || transcript.moved {
        return transcript.last.is_some();
    }
    standing || core.transcript_oversized(task) || transient || !core.charter_of(task).policy.resume
}

pub(crate) fn plan_note_index(
    wanted: &mut List<brief::Planned>,
    limits: &Limits,
    lines: &List<notes::Line>,
    more: u32,
) {
    if wanted.room() > 0 {
        wanted
            .push(brief::Planned::Core {
                kind: brief::Core::NotesIndex,
                text: crate::note_index_text(lines, more, limits.brief.read_bytes.min(limits.brief_core_budgets.notes)),
                limit: limits.brief_core_budgets.notes,
                priority: 4,
                required: false,
            })
            .expect("note index section room");
    }
}

pub(super) fn mark_preparing(core: &mut Core, work: &mut Queue<Work>, task: u64) {
    work.push(Work::Tasks(tasks::Event::Prepare {
        reply_to: ReplyTo::new(core.flights.internal(crate::routing::flight::Internal::Acknowledge)),
        task,
    }));
}

fn prepare_agent(core: &mut Core, work: &mut Queue<Work>, task: u64, moved: bool) {
    mark_preparing(core, work, task);
    if begin(core, task).is_some() {
        super::results::clear(core, task);
        work.push(Work::PlanPreparation { task, moved });
    } else {
        work.push(Work::PreparationFailed {
            task,
            failure: brief::GatherFailure {
                fate: brief::GatherFate::Permanent,
                section: b"run",
                words: Box::from(b"no attempt number is left".as_slice()),
            },
        });
    }
}

pub(crate) fn plan_preparation(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    moved: bool,
) -> Queue<Output> {
    // The snapshot already includes Prepare's own lifecycle changes; the claim
    // can then fence changes made while the preparation was in flight.
    let context = match core.tasks.run_context(task) {
        Some(context) if context.phase == tasks::Phase::Active(tasks::Active::Preparing) => context,
        Some(_) | None => {
            core.preparation.discard_attempt(task);
            return Queue::uncapped();
        }
    };
    let executor = context.executor;
    let previous_attempt = context.previous_attempt;
    core.preparation.keep_context(task, context);
    match executor {
        tasks::Executor::Job { .. } => super::briefs::plan(core, env, work, task, List::with_capacity(0)),
        tasks::Executor::Agent { .. } => {
            let from = core.runs.window_from(task);
            core.begin_transcript(task, previous_attempt, from);
            core.runs.transcript_mut(task).expect("begun transcript").moved = moved;
            if let Some(from) = from {
                let mut out = Queue::uncapped();
                out.push(core.loads.window(task, from));
                out
            } else {
                start_brief(core, env, work, task)
            }
        }
        tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => unreachable!("preparing executor"),
    }
}

pub(crate) fn route_activate(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    mut context: Box<tasks::RunContext>,
) -> Queue<Output> {
    let number = context.task;
    let mut out = Queue::uncapped();
    match context.executor {
        tasks::Executor::Person(_) => unreachable!("people do not activate runs"),
        tasks::Executor::Job { kind } => {
            match super::jobs::admission_at(core, &context, (env.now, env.wall), Box::new([])) {
                Ok(()) => {
                    assert!(core.job_available(number, kind), "a due job has room");
                    super::jobs::activate(core, work, number);
                }
                Err(crate::RunAdmission::Wait(_)) => unreachable!("a due job has passed admission"),
                Err(crate::RunAdmission::Hold(why)) => {
                    work.push(Work::Tasks(tasks::Event::HoldTask { task: number, why }));
                }
                Err(crate::RunAdmission::Allow(_)) => unreachable!("job admission has no run allowance"),
            }
        }
        tasks::Executor::Procedure { connector, .. } => {
            if let Some(step) = context.previous_attempt.checked_add(1) {
                core.tasks.offer_procedure(&context);
                context.procedure_offered = core.tasks.procedure_offered(number);
                context.procedure_pending = true;
                let chat = core.tasks.served_chat(number);
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Procedures(contract::procedures::Ask::Start { context, step, chat }),
                )));
            } else {
                work.push(Work::Tasks(tasks::Event::HoldTask { task: number, why: tasks::Hold::Effects }));
            }
        }
        tasks::Executor::Agent { .. } => match core.run_admission(&context, env.wall, Box::new([])) {
            crate::RunAdmission::Allow(allowance) => {
                assert!(core.window_room(number, &env.limits), "a due agent has load room");
                let moved = window_moved(core, number, &allowance.choice.accounts, &allowance.choice.policy.model);
                prepare_agent(core, work, number, moved);
            }
            crate::RunAdmission::Wait(_) => unreachable!("a due agent has passed admission"),
            crate::RunAdmission::Hold(why) => {
                work.push(Work::Tasks(tasks::Event::HoldTask { task: number, why }));
            }
        },
    }
    out
}

pub(crate) fn route_preparation_failed(
    core: &mut Core,
    work: &mut Queue<Work>,
    task: u64,
    failure: brief::GatherFailure,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    clear_failed_preparation(core, task, &mut out);
    let event = preparation_failure(task, failure, &mut out);
    work.push(Work::Tasks(event));
    out
}

pub(crate) fn clear_failed_preparation(core: &mut Core, task: u64, out: &mut Queue<Output>) {
    super::briefs::release(core, task, out);
    super::results::clear(core, task);
    core.preparation.discard_context(task);
    core.runs.discard_results(task);
    core.discard_transcript(task);
}

/// One classification and log route for every brief failure (domain/engine/briefs.md, 1.1).
pub(crate) fn preparation_failure(task: u64, failure: brief::GatherFailure, out: &mut Queue<Output>) -> tasks::Event {
    let reason = failure.reason();
    let fate = failure.fate;
    out.push(Output::Port(Request::Now(Peer::Application(application::Out::BriefFailed { task, failure }))));
    match fate {
        brief::GatherFate::Capacity => tasks::Event::PreparationPaused { task, reason },
        brief::GatherFate::Transient => {
            tasks::Event::PreparationCounted { task, class: tasks::Class::Transient, reason }
        }
        brief::GatherFate::Infrastructure => {
            tasks::Event::PreparationCounted { task, class: tasks::Class::Infrastructure, reason }
        }
        brief::GatherFate::Permanent => {
            tasks::Event::PreparationCounted { task, class: tasks::Class::Permanent, reason }
        }
    }
}

pub(crate) fn transcript_loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    answer: store::Answer,
) -> Queue<Output> {
    match answer {
        store::Answer::Failed(store::Failure::Unread) => return transcript_unread(core, work, task),
        store::Answer::Rows(
            store::Rows::Timeline(_)
            | store::Rows::Records { .. }
            | store::Rows::Read { .. }
            | store::Rows::ReadStart
            | store::Rows::Start { .. },
        )
        | store::Answer::Output(_)
        | store::Answer::Failed(
            store::Failure::Busy
            | store::Failure::Gone
            | store::Failure::TooLinked { .. }
            | store::Failure::TurnProblem { .. }
            | store::Failure::Failed,
        ) => return transcript_failed(core, work, task),
        store::Answer::Cut { turn, bytes, more } => {
            if !turn.transcript.is_empty() || !core.append_cut_transcript(task, turn, bytes) {
                return transcript_failed(core, work, task);
            }
            if more {
                return Queue::uncapped();
            }
        }
        store::Answer::Rows(store::Rows::Turns { turns, more }) => {
            for (row, text) in turns {
                if !core.append_transcript(task, row, text) {
                    return transcript_failed(core, work, task);
                }
            }
            if more {
                return Queue::uncapped();
            }
            if !core.runs.transcript_readable(task) {
                return transcript_unread(core, work, task);
            }
        }
    }
    start_brief(core, env, work, task)
}

fn transcript_failed(core: &mut Core, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    route_preparation_failed(
        core,
        work,
        task,
        brief::GatherFailure {
            fate: brief::GatherFate::Transient,
            section: b"transcript",
            words: Box::from(b"its window could not be loaded".as_slice()),
        },
    )
}

fn transcript_unread(core: &mut Core, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    if let Some(transcript) = core.runs.transcript(task)
        && transcript.closed
    {
        let previous_attempt = transcript.previous_attempt;
        core.discard_transcript(task);
        core.begin_transcript(task, previous_attempt, None);
        work.push(Work::StartBrief { task });
    } else if core.runs.take_transcript(task).is_some() {
        // An unread open window counts once and closes in that decision (domain/engine/executors-transcripts.md, 1).
        core.runs.close_window(task);
        let mut out = route_preparation_failed(
            core,
            work,
            task,
            brief::GatherFailure {
                fate: brief::GatherFate::Transient,
                section: b"transcript",
                words: Box::from(b"its window could not be read".as_slice()),
            },
        );
        if let Some(proof) = core.runs.proof(task) {
            out.push(Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(
                crate::CoreRecord::RunProof(proof.clone()),
            )))));
        }
        return out;
    }
    Queue::uncapped()
}
