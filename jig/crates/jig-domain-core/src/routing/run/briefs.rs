//! Connector plans and completed briefs belong to the preparation, not a gathering slot
//! (jig/docs/design/domain/engine/briefs.md, 1.4).

use crate::engine::Request;
use crate::{
    Core, Limits, Output,
    routing::{Work, children::append_tasks},
};
use alloc::boxed::Box;
use jig_domain_brief as brief;
use jig_domain_contract::{Ask, effects, ops, parts, resources};
use skein_lib::{Env, List, Map, Queue, Token};

#[derive(Hash, Debug)]
pub(crate) enum Sections {
    Planning(Planning),
    Complete { order: Box<[brief::GatherPlaced]>, holding_offers: Box<[u64]> },
}

#[derive(Hash, Debug)]
pub(crate) struct Planning {
    core: Box<[brief::Planned]>,
    documents: Box<[u16]>,
    answers: Map<u16, Option<Plan>>,
    waiting: u32,
    job: bool,
}

#[derive(Hash, Debug)]
pub(crate) struct Plan {
    pub sections: Box<[parts::Section]>,
    pub workspace: parts::Workspace,
}

/// Parts kept at their connectors and the joined facts that admit their claim.
#[derive(Hash, Debug)]
pub(crate) struct Workspace {
    pub parts: Box<[parts::PartRef]>,
    pub writes: Box<[effects::Write]>,
    pub holds: Box<[resources::Name]>,
    pub optional: OptionalWrites,
    pub credentials: Option<Box<[u32]>>,
    pub guide_limit: u32,
    pub unprepared: bool,
}

#[derive(Hash, Debug)]
pub(crate) enum OptionalWrites {
    Planned(Box<[OptionalPart]>),
    Selected(Box<[OptionalSelection]>),
}

#[derive(Hash, Debug)]
pub(crate) struct OptionalPart {
    pub connector: u16,
    pub writes: Box<[parts::OptionalWrite]>,
}

#[derive(Hash, Debug)]
pub(crate) struct OptionalSelection {
    pub connector: u16,
    pub kept: Box<[bool]>,
}

impl OptionalWrites {
    pub(super) fn selected_for(&self, connector: u16) -> &[bool] {
        let Self::Selected(parts) = self else { unreachable!("admission precedes claim") };
        for part in parts {
            if part.connector == connector {
                return &part.kept;
            }
        }
        &[]
    }
}

pub(super) fn plan(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    wanted: List<brief::Planned>,
) -> Queue<Output> {
    let row = core.tasks.task(task).expect("preparing task");
    let run = core.contexts.get(&task).expect("planning owns its preparation context");
    let attempt = *core.preparation_attempts.get(&task).expect("preparation owns its attempt");
    let job = match run.executor {
        ops::Executor::Job { .. } => true,
        ops::Executor::Agent { .. } => false,
        ops::Executor::Procedure { .. } | ops::Executor::Person(_) => unreachable!("planning executor"),
    };
    let connectors = &core.connector_recipients.plans;
    let mut documents = List::with_capacity(env.limits.tasks.charter_documents.min(wanted.room()));
    let mut room = wanted.room();
    if !job {
        for document in &core.charter_of(task).documents {
            if room == 0 {
                break;
            }
            if connectors.contains(&document.connector) {
                documents.push(document.clone()).expect("bounded charter documents");
                room = room.checked_sub(1).expect("a remaining slot");
            }
        }
    }
    let mut claims = List::with_capacity(wanted.len());
    for section in &wanted {
        match section {
            brief::Planned::Core { .. } | brief::Planned::Holdings(_) => claims
                .push(parts::Claim {
                    size: section.size(),
                    limit: section.limit(),
                    priority: section.priority(),
                    required: section.required(),
                })
                .expect("one claim per core section"),
            brief::Planned::Connector { .. } => unreachable!("the engine plans its own text first"),
        }
    }
    let workspace_policy = if job {
        None
    } else {
        let policy = &core.charter_of(task).policy;
        Some(parts::WorkspacePolicy {
            tools: policy.tools,
            inspect: policy.inspect,
            modify: policy.modify,
            shell: policy.shell,
        })
    };
    let write_verdict = write_verdict(core, env, run, workspace_policy);
    let context = parts::Preparation {
        task,
        project: row.project,
        requester: row.requester,
        root: row.root,
        attempt,
        executor: run.executor,
        workspace_policy,
        write_verdict,
        spec: run.spec.clone(),
        saved: run.saved.clone(),
        documents: documents.into_boxed(),
        core: claims.into_boxed(),
        slots: room,
        budget: if job { 0 } else { env.limits.brief.brief_bytes },
    };
    let mut names = List::with_capacity(env.limits.tasks.charter_documents);
    for document in &context.documents {
        names.push(document.connector).expect("bounded charter documents");
    }
    let mut out = Queue::uncapped();
    let mut answers = Map::with_capacity(connectors.len());
    for &connector in connectors {
        answers.insert(connector, None).expect("one plan per connector");
        out.push(ask(connector, parts::Ask::Plan(Box::new(context.clone()))));
    }
    let waiting = answers.len();
    let planning = Planning { core: wanted.into_boxed(), documents: names.into_boxed(), answers, waiting, job };
    if waiting == 0 {
        return joined(core, env, work, task, planning, out);
    }
    assert!(
        core.brief_sections.insert(task, Sections::Planning(planning)).expect("one entry per live task").is_none(),
        "one brief per preparation"
    );
    out
}

/// Read just the workspace inputs of a surviving attempt, without planning another brief.
pub(crate) fn reattached(core: &Core, env: &Env<Limits>, task: u64, attempt: u64) -> Option<parts::Preparation> {
    let run = core.tasks.run_context(task)?;
    let workspace_policy = match run.executor {
        ops::Executor::Agent { .. } => {
            let policy = &core.charter_of(task).policy;
            Some(parts::WorkspacePolicy {
                tools: policy.tools,
                inspect: policy.inspect,
                modify: policy.modify,
                shell: policy.shell,
            })
        }
        ops::Executor::Job { .. } => None,
        ops::Executor::Procedure { .. } | ops::Executor::Person(_) => return None,
    };
    let write_verdict = write_verdict(core, env, &run, workspace_policy);
    Some(parts::Preparation {
        task,
        project: run.project,
        requester: run.requester,
        root: run.root,
        attempt,
        executor: run.executor,
        workspace_policy,
        write_verdict,
        spec: run.spec,
        saved: run.saved,
        documents: Box::new([]),
        core: Box::new([]),
        slots: 0,
        budget: 0,
    })
}

fn write_verdict(
    core: &Core,
    env: &Env<Limits>,
    run: &ops::RunContext,
    policy: Option<parts::WorkspacePolicy>,
) -> effects::Answer {
    match policy {
        Some(policy) if !policy.modify => effects::Answer::Refuse,
        Some(_) => core.run_write_preflight(run.task, None, env.wall, &mut Queue::uncapped()),
        None => match super::jobs::admission_at(core, run, (env.now, env.wall), Box::new([])) {
            Ok(()) => effects::Answer::Allow,
            Err(crate::RunAdmission::Wait(_)) => effects::Answer::Wait,
            Err(crate::RunAdmission::Hold(_)) => effects::Answer::Refuse,
            Err(crate::RunAdmission::Allow(_)) => unreachable!("job admission has no run allowance"),
        },
    }
}

pub(crate) fn planned(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    connector: u16,
    task: u64,
    mut offered: Plan,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if let Some(Sections::Planning(plan)) = core.brief_sections.get_mut(&task)
        && let Some(answer @ None) = plan.answers.get_mut(&connector)
    {
        let workspace_unique = match &offered.workspace {
            parts::Workspace::Items(items) => {
                let mut unique = true;
                for section in &offered.sections {
                    if section.token == items.token {
                        unique = false;
                    }
                }
                unique
            }
            parts::Workspace::None | parts::Workspace::Unprepared => true,
        };
        if !workspace_unique
            || !brief::valid_plan(connector, &offered.sections, &plan.documents, env.limits.brief.sections)
        {
            drop_plan(task, connector, &offered, &mut out);
            offered.sections = Box::new([]);
            if let parts::Workspace::Items(_) = offered.workspace {
                offered.workspace = parts::Workspace::Unprepared;
            }
        }
        *answer = Some(offered);
        plan.waiting = plan.waiting.checked_sub(1).expect("an outstanding plan");
        if plan.waiting != 0 {
            return out;
        }
    } else {
        drop_plan(task, connector, &offered, &mut out);
        return out;
    }
    let Some(Sections::Planning(plan)) = core.brief_sections.remove(&task) else {
        unreachable!("the last answer names a plan")
    };
    joined(core, env, work, task, plan, out)
}

fn joined(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    mut plan: Planning,
    mut out: Queue<Output>,
) -> Queue<Output> {
    let mut plans = List::with_capacity(plan.answers.len());
    let mut parts = List::with_capacity(plan.answers.len());
    let mut optional = List::with_capacity(plan.answers.len());
    let mut writes = List::with_capacity(core.authority.limits().writes);
    let mut holds = List::with_capacity(env.limits.tasks.holdings);
    let mut credentials = List::with_capacity(env.limits.accounts.credentials);
    let mut bytes = 0_u64;
    let mut guide_limit = 0_u32;
    let mut optional_count = 0_u64;
    let mut hold_count = 0_u64;
    let mut credential_count = 0_u64;
    let mut unprepared = false;
    for &connector in &core.connector_recipients.plans {
        let Plan { sections, workspace } =
            plan.answers.remove(&connector).expect("asked each connector").expect("every plan answered");
        match workspace {
            parts::Workspace::None => {}
            parts::Workspace::Unprepared => unprepared = true,
            parts::Workspace::Items(items) => {
                parts
                    .push(parts::PartRef { connector, part: items.token, size: items.size })
                    .expect("one part per plan");
                bytes = bytes.saturating_add(u64::from(items.size));
                guide_limit = guide_limit.saturating_add(items.guide_limit);
                for write in items.writes {
                    unprepared |= writes.push(write).is_err();
                }
                hold_count = hold_count.saturating_add(skein_lib::len_u64(items.holds.len()));
                optional_count = optional_count.saturating_add(skein_lib::len_u64(items.optional.len()));
                if optional_count > u64::from(writes.capacity()) {
                    unprepared = true;
                } else if !items.optional.is_empty() {
                    for choice in &items.optional {
                        hold_count = hold_count.saturating_add(u64::from(choice.hold.is_some()));
                    }
                    optional.push(OptionalPart { connector, writes: items.optional }).expect("one part per plan");
                }
                credential_count = credential_count.saturating_add(skein_lib::len_u64(items.credentials.len()));
                for hold in items.holds {
                    if !holds.as_slice().contains(&hold) {
                        unprepared |= holds.push(hold).is_err();
                    }
                }
                for credential in items.credentials {
                    if !credentials.as_slice().contains(&credential) {
                        unprepared |= credentials.push(credential).is_err();
                    }
                }
            }
        }
        if plan.job {
            drop_sections(task, connector, &sections, &mut out);
        } else {
            plans.push(brief::ConnectorPlan { connector, sections }).expect("one answer per connector");
        }
    }
    unprepared |= u64::from(writes.len()).saturating_add(optional_count) > u64::from(writes.capacity())
        || hold_count > u64::from(env.limits.tasks.holdings)
        || credential_count > u64::from(env.limits.accounts.credentials)
        || plan.job && bytes > u64::from(env.limits.run_bytes);
    let workspace = Workspace {
        parts: parts.into_boxed(),
        writes: writes.into_boxed(),
        holds: holds.into_boxed(),
        optional: OptionalWrites::Planned(optional.into_boxed()),
        credentials: Some(credentials.into_boxed()),
        guide_limit,
        unprepared,
    };
    assert!(
        core.brief_workspaces.insert(task, workspace).expect("one entry per live task").is_none(),
        "one joined workspace"
    );
    if plan.job {
        work.push(Work::WorkspaceReady { task });
        return out;
    }
    match brief::place(&plan.core, &plan.documents, plans.as_slice(), env.limits.brief.sections) {
        brief::Placing::Placed { sections, dropped } => {
            drop_actions(task, &dropped, &mut out);
            let mut gathered = gather(core, env, work, task, sections);
            for _ in 0..gathered.len() {
                out.push(gathered.pop().expect("gather output count"));
            }
        }
        brief::Placing::Failed { failure, dropped } => {
            drop_actions(task, &dropped, &mut out);
            fail(core, env, task, failure, &mut out);
        }
    }
    out
}

fn gather(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    sections: Box<[brief::Planned]>,
) -> Queue<Output> {
    step(
        core,
        env,
        work,
        brief::GatherEvent::Plan {
            brief: Token::new(task),
            budget: env.limits.brief.brief_bytes,
            deadline: env.now.saturating_add(env.limits.brief.gather),
            sections,
        },
    )
}

pub(crate) fn step(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    event: brief::GatherEvent,
) -> Queue<Output> {
    let mut child = Queue::uncapped();
    crate::routing::step::step_brief(core, env, event, &mut child);
    tag(core, env, work, child)
}

pub(crate) fn tag(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    mut child: Queue<brief::GatherRequest>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    for _ in 0..child.len() {
        match child.pop().expect("brief output count") {
            brief::GatherRequest::Gather { connector, brief, section, budget, deadline } => {
                out.push(ask(connector, parts::Ask::Gather { task: brief.raw(), section, budget, deadline }));
            }
            brief::GatherRequest::CutTo { connector, brief, section, size } => {
                out.push(ask(connector, parts::Ask::Cut { task: brief.raw(), section, size }));
            }
            brief::GatherRequest::Drop { connector, brief, section } => {
                out.push(ask(connector, parts::Ask::Drop { task: brief.raw(), part: section }));
            }
            brief::GatherRequest::Failed { brief, failure, .. } | brief::GatherRequest::Refused { brief, failure } => {
                fail(core, env, brief.raw(), failure, &mut out);
            }
            brief::GatherRequest::Complete { brief, order, holding_offers } => {
                completed(core, work, brief.raw(), order, holding_offers, &mut out);
            }
        }
    }
    out
}

fn completed(
    core: &mut Core,
    work: &mut Queue<Work>,
    task: u64,
    order: Box<[brief::GatherPlaced]>,
    holding_offers: Box<[u64]>,
    out: &mut Queue<Output>,
) {
    let Some(context) = core.contexts.get(&task) else {
        drop_complete(task, &order, out);
        return;
    };
    if !super::parts::preparation_current(core, context) {
        drop_complete(task, &order, out);
        return;
    }
    assert!(
        core.brief_sections
            .insert(task, Sections::Complete { order, holding_offers })
            .expect("one entry per live task")
            .is_none(),
        "a gathering brief completes only once"
    );
    work.push(Work::WorkspaceReady { task });
}

fn fail(core: &mut Core, env: &Env<Limits>, task: u64, failure: parts::Failure, out: &mut Queue<Output>) {
    super::preparation::clear_failed_preparation(core, task, out);
    let event = super::preparation::preparation_failure(task, failure, out);
    append_tasks(core, env, event, out);
}

pub(super) fn holding_offers(core: &Core, task: u64) -> &[u64] {
    match core.brief_sections.get(&task) {
        Some(Sections::Complete { holding_offers, .. }) => holding_offers,
        Some(Sections::Planning(_)) | None => &[],
    }
}

pub(super) fn take_complete(core: &mut Core, task: u64, resumed: bool) -> Box<[brief::GatherPlaced]> {
    let Some(Sections::Complete { order, .. }) = core.brief_sections.remove(&task) else {
        unreachable!("an agent workspace follows a completed brief")
    };
    if !resumed {
        return order;
    }
    let mut kept = List::with_capacity(u32::try_from(order.len()).expect("bounded sections"));
    for section in order {
        if let brief::GatherPlaced::Core { kind: brief::Core::Holdings, .. } = section {
            continue;
        }
        kept.push(section).expect("subset of gathered sections");
    }
    kept.into_boxed()
}

pub(crate) fn abandon(core: &mut Core, env: &Env<Limits>, task: u64, out: &mut Queue<Output>) {
    release(core, task, out);
    let mut work = Queue::uncapped();
    let mut abandoned = step(core, env, &mut work, brief::GatherEvent::Abandon { brief: Token::new(task) });
    assert!(work.is_empty(), "an abandoned brief cannot prepare a run");
    for _ in 0..abandoned.len() {
        out.push(abandoned.pop().expect("abandoned brief output count"));
    }
}

pub(crate) fn release(core: &mut Core, task: u64, out: &mut Queue<Output>) {
    let _attempt = core.preparation_attempts.remove(&task);
    if let Some(workspace) = core.brief_workspaces.remove(&task) {
        for part in workspace.parts {
            out.push(ask(part.connector, parts::Ask::Drop { task, part: part.part }));
        }
    }
    match core.brief_sections.remove(&task) {
        Some(Sections::Planning(plan)) => {
            for (&connector, answer) in &plan.answers {
                match answer {
                    Some(plan) => drop_plan(task, connector, plan, out),
                    None => out.push(ask(connector, parts::Ask::Abandon { task })),
                }
            }
        }
        Some(Sections::Complete { order, .. }) => drop_complete(task, &order, out),
        None => {}
    }
}

fn drop_actions(task: u64, dropped: &[brief::ConnectorAction], out: &mut Queue<Output>) {
    for action in dropped {
        match *action {
            brief::ConnectorAction::Drop { connector, token } => {
                out.push(ask(connector, parts::Ask::Drop { task, part: token }));
            }
            brief::ConnectorAction::CutTo { .. } => unreachable!("placement only drops sections"),
        }
    }
}

fn drop_plan(task: u64, connector: u16, plan: &Plan, out: &mut Queue<Output>) {
    drop_sections(task, connector, &plan.sections, out);
    if let parts::Workspace::Items(items) = &plan.workspace {
        out.push(ask(connector, parts::Ask::Drop { task, part: items.token }));
    }
}

fn drop_sections(task: u64, connector: u16, sections: &[parts::Section], out: &mut Queue<Output>) {
    for section in sections {
        out.push(ask(connector, parts::Ask::Drop { task, part: section.token }));
    }
}

fn drop_complete(task: u64, order: &[brief::GatherPlaced], out: &mut Queue<Output>) {
    for placed in order {
        match placed {
            brief::GatherPlaced::Connector { connector, token, .. } => {
                out.push(ask(*connector, parts::Ask::Drop { task, part: *token }));
            }
            brief::GatherPlaced::Core { .. }
            | brief::GatherPlaced::CoreMissing { .. }
            | brief::GatherPlaced::Missing { .. } => {}
        }
    }
}

fn ask(connector: u16, ask: parts::Ask) -> Output {
    Output::Port(Request::Ask(jig_domain_contract::Connector(connector), Ask::Parts(ask)))
}
