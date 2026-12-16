//! The core's immediate outputs: payload reads, preparation and the door
//! (jig's `domain/root.md`, 4; `testing/jig-test-domain/src/routes.rs`).
use super::{Decision, Domain, Env, Limits, List, Request, forge, forge_route};
use crate::assemble::finish_brief_plan;
use alloc::boxed::Box;
use jig_domain_contract::parts;
use jig_domain_core::{
    engine::{
        application::{Facts, Read},
        party,
    },
    tasks,
};
use temper_engine_domain_procedures::workspace::preparation;
use temper_engine_domain_reporting::briefs::planning::AgentSections;
use temper_engine_domain_translate::copy_decisions;
use temper_protocol_reaches::Classes;

pub(super) fn plan_brief(domain: &mut Domain, env: &Env<Limits>, context: Box<parts::Preparation>) {
    if preparation::waiting_for_goal_workspace(&domain.forge, &context) {
        keep_plan_wait(domain, context);
        return;
    }
    let workspace = forge_route::run_workspace(domain, env, &context);
    if workspace.is_none() && preparation::workspace_facts_waiting(&domain.forge, &context) {
        keep_plan_wait(domain, context);
        return;
    }
    let design = preparation::design(&domain.forge, context.project, workspace.as_ref());
    let (workspace, documents) = match workspace {
        Some(workspace) => {
            let brief = preparation::brief(&domain.forge, &context, &workspace.run.workspace);
            match keep_workspace(domain, env, context.task, workspace) {
                Some(items) => (parts::Workspace::Items(items), brief),
                None => (parts::Workspace::Unprepared, None),
            }
        }
        None => (parts::Workspace::Unprepared, None),
    };
    let agent = agent_briefs(domain, env, &context);
    finish_brief_plan(domain, env, &context, workspace, design, documents, agent);
}

fn agent_briefs(domain: &mut Domain, env: &Env<Limits>, plan: &parts::Preparation) -> AgentSections {
    let empty = AgentSections { start: None, decided: None };
    let Some(policy) = plan.workspace_policy else { return empty };
    let tasks::Executor::Agent { charter } = plan.executor else { return empty };
    let families = jig_domain_core::ToolFamilies::JIG;
    let start = policy.tools.0 & families.delegate.0 != 0;
    let has_copy = domain.forge.copy(plan.task).is_some();
    let copy_chat = has_copy && charter == crate::room::COPY_CHAT_CHARTER;
    let decided =
        charter != forge_route::STATUS_CHARTER && plan.slots != 0 && plan.budget != 0 && (!has_copy || copy_chat);
    if !start && (!decided || !crate::room::offers_decided(policy.tools, policy.tools, copy_chat)) {
        return empty;
    }
    let Facts::TaskContext(Some(task)) = super::application::facts(domain, env, Read::TaskContext { task: plan.task })
    else {
        return empty;
    };
    let start = if start {
        temper_engine_domain_procedures::work_tools::start_brief(&task, policy.tools, domain.config.forge_connector)
    } else {
        None
    };
    let decided = if !decided || !crate::room::offers_decided(policy.tools, task.authority.tools, copy_chat) {
        None
    } else if copy_chat {
        copy_decided_brief(domain, env, &task)
    } else {
        forge::Domain::decided_brief(&brief_classes(&domain.forge, task.project, &task))
    };
    AgentSections { start, decided }
}

/// Snapshot the same open questions and asker tables that `answers` would judge.
fn copy_decided_brief(domain: &mut Domain, env: &Env<Limits>, chat: &tasks::RunContext) -> Option<forge::BriefSource> {
    let Facts::OpenQuestions(open) = super::application::facts(domain, env, Read::OpenQuestions { task: chat.task })
    else {
        unreachable!("questions read answers with open questions");
    };
    let mut questions = List::with_capacity(u32::try_from(open.len()).expect("bounded open questions"));
    for question in open {
        let Facts::TaskContext(asker) =
            super::application::facts(domain, env, Read::TaskContext { task: question.asker })
        else {
            unreachable!("task context read answers with task context");
        };
        if let Ok((_, asker)) =
            copy_decisions::answerable_chat_question(&domain.forge, chat, question.number, asker.as_deref())
        {
            questions
                .push((question.number, brief_classes(&domain.forge, chat.project, asker)))
                .expect("subset of open questions");
        }
    }
    forge::Domain::copy_decided_brief(questions.into_boxed())
}

fn brief_classes(forge: &forge::Domain, project: u32, task: &tasks::RunContext) -> Classes {
    // The brief falls back silently; only a live call emits the unreadable-work diagnostic.
    let work = super::decided::work_classes(task).unwrap_or_default();
    forge.decision_classes(project, work)
}

fn keep_workspace(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut plan: forge_route::WorkspacePlan,
) -> Option<parts::Items> {
    let items = preparation::prepare(&mut plan, &env.limits, domain.config.forge_connector, &mut domain.parts_names)?;
    let token = items.token;
    let inserted = domain.run_workspaces.insert((task, token), plan);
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
        if !preparation::waiting_for_goal_workspace(&domain.forge, preparation) {
            ready.push(task).expect("waiting workspaces bounded by live tasks");
        }
    }
    for task in &ready {
        let context = domain.waiting_workspaces.remove(task).expect("collected preparation wait");
        plan_brief(domain, env, context);
    }
}

pub(crate) fn party_now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, output: party::Out) {
    match output {
        party::Out::SignInRefused { to } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::SignInRefused { to }));
        }
        party::Out::WatchRefused { watcher, why } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::WatchRefused { watcher, why }));
        }
        party::Out::RunText { watcher, turn, from, to, text, cut, call, writing, .. } => {
            let call = match call {
                Some(call) => Some(Box::new(call)),
                None => None,
            };
            let request =
                Request::Party(crate::PartyRequest::RunText { watcher, turn, from, to, text, cut, call, writing });
            let _sent = super::now(domain, request);
        }
        party::Out::CharterRoom { to, at, setting, failure } => {
            let reply = jig_domain_core_vocabulary::people::Reply::Refused(
                jig_domain_core_vocabulary::people::Refusal::Judged {
                    at,
                    setting,
                    why: crate::room::engine_words(failure),
                },
            );
            party_refused(domain, env, decision, to, reply);
        }
        party::Out::Reply { to, reply: reply @ jig_domain_core_vocabulary::people::Reply::Refused(_) } => {
            party_refused(domain, env, decision, to, reply);
        }
        party::Out::Reply { .. }
        | party::Out::Read { .. }
        | party::Out::Delivery { .. }
        | party::Out::WatchEnded { .. }
        | party::Out::Result { .. }
        | party::Out::NeedArrived { .. }
        | party::Out::CarriedUnused { .. }
        | party::Out::SourceSignedOut { .. }
        | party::Out::PublicRead { .. }
        | party::Out::ApplicationDelivery { .. }
        | party::Out::ApplicationWatchEnded { .. }
        | party::Out::Applied { .. } => unreachable!("held party output must not be immediate"),
    }
}

fn party_refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: skein_lib::ReplyTo,
    reply: jig_domain_core_vocabulary::people::Reply,
) {
    let token = to.into_token();
    if domain.playground_calls.awaiting(&token) {
        super::playground::reply(domain, env, decision, token, reply);
    } else {
        let to = skein_lib::ReplyTo::new(token);
        let request = Request::Party(crate::PartyRequest::Deliver(super::Delivery::WebReply { to, reply }));
        assert!(super::now(domain, request), "party refusal door reserved");
    }
}
