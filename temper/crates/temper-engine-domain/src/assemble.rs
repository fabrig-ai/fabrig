//! The forge arm's brief bindings and the assignment handoff.
use crate::boundary::{BriefSection, FittedCharter, Work};
use crate::domain::Domain;
use crate::limits::Limits;
use crate::route::{forge_route, forge_up};
use alloc::boxed::Box;
use jig_domain_contract::{Up, parts};
use jig_domain_core as core;
use jig_domain_core::engine::host::{Assembled, Job};
use jig_domain_core_vocabulary::brief::GatherPlaced;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, Token};
use temper_engine_domain_forge as forge;
pub(crate) use temper_engine_domain_reporting::briefs::forge_brief_name;
use temper_engine_domain_reporting::briefs::planning::{self, AgentSections, Planning};

pub(crate) fn assemble(domain: &mut Domain, claimed: core::Claimed) -> Assembled {
    let core::Claimed { task, attempt, project, workspace, requester, run, in_work } = claimed;
    let (workspace, workstream, dropped_design) = take_workspace(domain, task, &workspace);
    match run {
        core::ClaimedRun::Agent { mut assignment, saved, settled_parts, unrendered, kinds, version } => {
            let in_work = in_work && domain.forge.copy(task).is_none(); // A chat's copy is not work by a recipe.
            let style = crate::charter::Style { charter: assignment.charter, requester, in_work };
            let brief = ::core::mem::replace(&mut assignment.brief, Box::new([]));
            let sections = take_sections(domain, task, brief, dropped_design);
            let gathered_text_bytes = crate::budget::gathered_text_bytes(&sections);
            let bindings = domain.charter_bindings();
            let routes = bindings.context_routes.select(&assignment.run, &assignment.grants);
            let charter =
                crate::charter::build(style, &assignment.run, &workspace, sections, !assignment.transcript.is_empty());
            let charter =
                match crate::charter_fit::fit(charter, &routes, bindings, domain.limits.assignment.charter_bytes) {
                    Ok(charter) => charter,
                    Err(refusal) => {
                        return Assembled::Refused {
                            task,
                            attempt,
                            reason: refusal.words(domain.limits.tasks.result_bytes),
                        };
                    }
                };
            let fitted = Box::new(FittedCharter { charter, routes, gathered_text_bytes });
            crate::link::keep_run(
                domain,
                task,
                crate::link::Run {
                    channel: None,
                    attempt,
                    project,
                    requester,
                    executor: tasks::Executor::Agent { charter: assignment.charter },
                    contract: assignment.run.contract.clone(),
                },
            );
            let transcript_bytes = crate::budget::transcript_bytes(&assignment.transcript, &assignment.parts);
            let held = transcript_bytes.checked_add(fitted.owned_bytes()).expect("prepared assignment fits u64");
            domain.hold_bytes(held);
            let answered = temper_engine_domain_procedures::worker_link::call_records(
                &domain.forge,
                domain.limits.call_records,
                &assignment.answered,
                settled_parts,
                unrendered,
            );
            let application_parts = crate::boundary::AssignmentParts {
                requester,
                in_work,
                confined: project != 0 && domain.forge.run_confinement().contains(&project),
                fitted,
                saved: forge_route::saved_tags(&saved, domain.config.forge_connector)
                    .expect("task saved names were admitted by the root"),
                workspace,
                workstream,
                answered,
                transcript_bytes,
            };
            domain.assignment_parts.insert(task, application_parts).expect("one temper assignment per task");
            Assembled::Run { assignment, kinds, version, workstream }
        }
        core::ClaimedRun::Job { kind, spec, deadline, result, grants } => {
            crate::link::keep_run(
                domain,
                task,
                crate::link::Run {
                    channel: None,
                    attempt,
                    project,
                    requester,
                    executor: tasks::Executor::Job { kind: kind.0 },
                    contract: tasks::Contract::Job { bytes: result },
                },
            );
            forge_route::job_history::claimed(domain, task, attempt, requester, kind.0);
            let workspace = if workspace.repositories.is_empty() {
                None
            } else {
                let kept = crate::boundary::JobWorkspace { attempt, workspace, offered: false };
                assert!(domain.job_workspaces.insert(task, kept).is_ok(), "one job assignment per task");
                Some(Box::from(task.to_le_bytes().as_slice()))
            };
            Assembled::Job(Box::new(Job { task, attempt, workstream, kind, spec, deadline, result, grants, workspace }))
        }
    }
}

fn take_workspace(domain: &mut Domain, task: u64, workspace: &[parts::PartRef]) -> (crate::ForgeWorkspace, u64, bool) {
    match workspace {
        [] => (crate::ForgeWorkspace::default(), task, false),
        [part] => {
            assert_eq!(part.connector, domain.config.forge_connector, "only the forge plans a workspace");
            let kept = domain.run_workspaces.remove(&(task, part.part)).expect("forge retains the claimed workspace");
            (kept.run.workspace, kept.run.workstream, kept.dropped_design)
        }
        [_, _, ..] => unreachable!("one workspace from the forge"),
    }
}

pub(crate) fn gather(
    domain: &mut Domain,
    limits: &Limits,
    task: u64,
    section: Token,
    budget: u32,
    deadline: skein_lib::Time,
) {
    if let Some(work) = planning::gather(
        &domain.brief_connectors,
        domain.config.forge_connector,
        limits,
        task,
        section,
        budget,
        deadline,
    ) {
        domain.work.push(work);
    }
}

pub(crate) fn cut(domain: &mut Domain, task: u64, section: Token, size: u32) {
    if let Some(work) = planning::cut(&domain.brief_connectors, task, section, size) {
        domain.work.push(work);
    }
}

pub(crate) fn drop_section(domain: &mut Domain, task: u64, section: Token) {
    planning::retire(&mut domain.brief_connectors, task, section);
    domain.work.push(Work::Forge(forge::Event::DropBrief { section }));
}

pub(crate) fn take_sections(
    domain: &mut Domain,
    task: u64,
    brief: Box<[GatherPlaced]>,
    dropped_design: bool,
) -> Box<[BriefSection]> {
    planning::take_sections(
        &mut domain.forge,
        domain.config.forge_connector,
        &mut domain.brief_connectors,
        &mut domain.brief_document_titles,
        task,
        brief,
        dropped_design,
    )
}

pub(crate) fn finish_brief_plan(
    domain: &mut Domain,
    env: &Env<Limits>,
    context: &parts::Preparation,
    workspace: parts::Workspace,
    design: Option<forge::DotGoal>,
    documents: Option<forge::BriefSource>,
    agent: AgentSections,
) {
    let sections = Planning {
        connector: domain.config.forge_connector,
        limits: &domain.limits,
        name_limits: &env.limits,
        budgets: domain.deployment().budgets,
        forge: &domain.forge,
        bindings: &mut domain.brief_connectors,
        titles: &mut domain.brief_document_titles,
        names: &mut domain.parts_names,
        work: &mut domain.work,
    }
    .plan(context, design, documents, agent);
    forge_up(domain, Up::Parts(parts::Up::Planned { task: context.task, sections, workspace }));
}
