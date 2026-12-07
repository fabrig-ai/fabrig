//! A goal's mechanical close, landing and report (temper/docs/design/domain/forge/branches-closer.md, 1).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use super::{Box, Decision, Domain, Env, Limits, ProcedureStep, StepEnd, Work, forge, tasks};
use jig_domain_contract::ops::Why;
use jig_domain_contract::{Connector, Up, procedures, resources};
use jig_domain_core::engine::application::{Facts, Read};
use temper_engine_domain_forge_closer as c;
use temper_engine_domain_procedures::closer::Replacement;
use temper_engine_domain_views::closer::{self as view};
#[cfg(test)]
mod catch_up {
    pub(super) use temper_engine_domain_views::closer::catch_up::lack;
}
pub(crate) mod goal_report;
use temper_engine_domain_procedures::closer as closer_steps;
pub(crate) fn resume_closer_step(domain: &mut Domain, env: &Env<Limits>, journal: &mut Decision, task: u64) {
    if let Some(context) = domain.forge.procedure_context(task).cloned() {
        start_closer_step(domain, env, journal, &context);
    }
}

/// Release only the acceptance hold observed at the write, not a later hold or a party's stop.
pub(crate) fn recheck_acceptance(
    domain: &mut Domain,
    env: &Env<Limits>,
    journal: &mut Decision,
    task: u64,
    project: u32,
    revision: u64,
) {
    let Some(row) = domain.forge.closer(task) else { return };
    if row.done || row.closer.acceptance.stands != c::AcceptanceStands::Held {
        return;
    }
    let Facts::TaskContext(Some(context)) = super::super::application::facts(domain, env, Read::TaskContext { task })
    else {
        return;
    };
    let connector = domain.config.forge_connector;
    let tasks::Phase::Held { why: tasks::Hold::Procedure, source: Some(source), .. } = &context.phase else { return };
    let tasks::HoldSource::Account { connector: owner, entry: None, words } = source.as_ref() else { return };
    if context.project != project
        || context.placed.is_some()
        || context.revisions.hold != revision
        || *owner != connector
    {
        return;
    }
    let row = domain.forge.closer(task).expect("the task context read advances no work");
    // The row says which check was held; the account distinguishes it from later procedure holds.
    if *words != view::acceptance_hold_words(project, &row.closer) {
        return;
    }
    let judged = domain.forge.goal_acceptance(project, row.goal, Some(&row.closer.acceptance.set));
    if !judged.left.is_empty() {
        return;
    }
    let mut row = row.clone();
    row.closer.acceptance.stands = c::AcceptanceStands::Passed;
    row.closer.acceptance.left = judged.left;
    super::super::forge_event(domain, env, journal, forge::Event::Closer { row });
    let control = procedures::Up::Control {
        reply: super::super::internal(u64::MAX),
        by: tasks::Party::Deployment { project },
        control: procedures::Control::Release(procedures::Release {
            task,
            revision: Some(revision),
            again: None,
            message: None,
        }),
    };
    let input = jig_domain_core::Event::Connector(Connector(connector), Up::Procedures(control));
    let requests = super::step_engine(domain, env, input);
    super::super::route_engine_requests(domain, env, journal, requests);
}

fn hold_relay_stall(domain: &mut Domain, task: u64) -> bool {
    if !domain.forge.closer_relay_stalled(task) {
        return false;
    }
    let words = domain.forge.closer_stall_words(task).expect("expired relay has an account");
    let words = forge::text::fit(words, skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), b"...");
    let source = super::holds::source(domain, None, words);
    // A timer hold does not take an offered inbox or send a held answer.
    super::super::forge_up(
        domain,
        Up::Resources(resources::Up::Hold {
            task,
            fence: None,
            why: tasks::Hold::Procedure,
            source: Some(Box::new(source)),
        }),
    );
    true
}

#[expect(clippy::too_many_lines, reason = "the procedure gathers its goal and submits one exhaustive step decision")]
pub(crate) fn start_closer_step(
    domain: &mut Domain,
    env: &Env<Limits>,
    journal: &mut Decision,
    context: &tasks::RunContext,
) {
    if domain.engine_settling {
        return;
    }
    let task = context.task;
    let Some((_, _, procedure_step)) = domain.forge.offered_step(task) else { return };
    if hold_relay_stall(domain, task) {
        return;
    }
    let goal = match context.requester {
        tasks::Party::Task(goal) => goal,
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => {
            super::holds::hold(domain, task, b"the goal closer requires its goal as requester");
            return;
        }
    };
    let Some(goal_record) = context.lineage.first() else { return };
    let bound = match goal_record.contract {
        tasks::Contract::Report { words } => words,
        tasks::Contract::Job { .. }
        | tasks::Contract::Approval { .. }
        | tasks::Contract::Verdict { .. }
        | tasks::Contract::Change { .. } => {
            super::holds::hold(domain, task, b"the goal closer requires its goal's report contract");
            return;
        }
    };
    let Some(repository) = closer_repository(domain, context.project, goal) else {
        super::holds::hold(domain, task, b"the goal closer requires the project's adopted home");
        return;
    };
    domain.forge.bind_closer_project(task, context.project);
    let mut row = domain.forge.closer(task).cloned().unwrap_or(forge::CloserRow {
        task,
        goal,
        closer: c::Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        relay: c::relay::Relay::new(),
        done: false,
    });
    row.done = false;
    // Its admission answer owns the pending change. A wake before that answer
    // must not delegate the same close or landing step again.
    if domain.closer_steps.pending(task, procedure_step) {
        return;
    }
    if row.making.is_some() {
        submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), None);
        return;
    }
    // A release takes effect even when the next check has to wait on a read or a branch writer.
    if context.due_reason == jig_domain_contract::ops::DueReason::Released
        && row.closer.acceptance.stands == c::AcceptanceStands::Held
    {
        row.closer.acceptance.stands = c::AcceptanceStands::Released;
        crate::route::forge_event(domain, env, journal, forge::Event::Closer { row: row.clone() });
    }
    if let Some(words) = domain.forge.closer_stall_words(task) {
        let words = forge::text::fit(words, skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), b"...");
        let decision = ProcedureStep::new(StepEnd::HoldFrom {
            why: tasks::Hold::Procedure,
            source: Box::new(super::holds::source(domain, None, words)),
        });
        submit(domain, env, row, decision, None);
        return;
    }
    let mut close_job =
        if domain.config.close_kind.is_some() { c::CloseJob::Declared } else { c::CloseJob::Undeclared };
    let branch =
        match temper_engine_domain_procedures::closer::goal_branch(&domain.forge, env, goal, context.root, &repository)
        {
            Some((branch, name)) => {
                if domain.forge.goal_branch_waiting(&name) {
                    let wait = if view::live_closer_delegate(&domain.forge, &row) {
                        forge::CloserPark::DelegateOrHeld
                    } else {
                        forge::CloserPark::Making(name)
                    };
                    submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), Some(wait));
                    return;
                }
                if close_job == c::CloseJob::Declared
                    && row.close_changes.is_empty()
                    && row.closer.running.is_none()
                    && row.closer.landing.is_none()
                    && let Some(head) = domain.forge.unchanged_repair_head(context.project, goal, &name)
                {
                    close_job = c::CloseJob::InspectRepair { head };
                }
                Some(branch)
            }
            None => None,
        };
    let Some(goal_context) = &context.goal else { return };
    let goal_words = goal_context.words.clone();
    let landing_check = match domain.forge.closer_checked(task, procedure_step) {
        Some(Ok(landing)) => Some(landing.clone()),
        Some(Err(_)) => {
            submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), None);
            return;
        }
        None => None,
    };
    let dependencies = context.dependencies.len();
    let at = goal_report::At { step: procedure_step, dependencies };
    let observation = if tasks::gathering::executor(goal_record.executor) {
        c::ReportRead::Read(c::ReportFields::empty())
    } else {
        let Some(observation) = goal_report::observed(domain, env, task, at) else { return };
        observation
    };
    let facts = view::facts(
        context,
        &domain.forge,
        &row,
        branch.as_deref(),
        landing_check,
        observation,
        view::Options {
            close_job,
            merge_job: domain.config.merge_kind.is_some(),
            default_attempts: crate::LANDING_ATTEMPTS,
        },
    );
    let budgets = domain.deployment().budgets;
    let input = closer_steps::StepInputs {
        budgets,
        forge: &mut domain.forge,
        connector: domain.config.forge_connector,
        minimum: domain.work_settings.rules().minimum_run_spend,
        default_attempts: crate::LANDING_ATTEMPTS,
        merge_job: domain.config.merge_kind.is_some(),
    };
    match closer_steps::decide(
        input,
        &mut domain.work,
        env,
        context,
        row,
        &repository,
        &goal_words,
        branch,
        facts,
        procedure_step,
        bound,
    ) {
        closer_steps::Next::None => {}
        closer_steps::Next::Report => {
            let scope = jig_domain_core_vocabulary::notes::Scope::Goal { project: context.project, goal };
            goal_report::start(domain, env, journal, task, scope, at);
        }
        closer_steps::Next::Submit { row, decision, wait, replacement } => {
            submit_replacing(domain, env, row, decision, wait, replacement);
        }
    }
}

fn submit(
    domain: &mut Domain,
    env: &Env<Limits>,
    row: forge::CloserRow,
    decision: ProcedureStep,
    wait: Option<forge::CloserPark>,
) {
    submit_replacing(domain, env, row, decision, wait, None);
}

fn submit_replacing(
    domain: &mut Domain,
    env: &Env<Limits>,
    row: forge::CloserRow,
    decision: ProcedureStep,
    wait: Option<forge::CloserPark>,
    replacement: Option<Replacement>,
) {
    if domain.forge.offered_step(row.task).is_some() {
        goal_report::submitted(domain, row.task);
    }
    closer_steps::submit_replacing(
        &mut domain.closer_steps,
        &domain.forge,
        &mut domain.work,
        env,
        row,
        decision,
        wait,
        replacement,
    );
}

#[cfg(test)]
mod tests;

pub(crate) fn made(
    domain: &mut Domain,
    task: u64,
    step: u64,
    child: Option<u64>,
    credits: &[jig_domain_contract::ops::QuestionContext],
) {
    closer_steps::made(
        &mut domain.closer_steps,
        &domain.forge,
        domain.config.forge_connector,
        &mut domain.work,
        task,
        step,
        child,
        credits,
    );
}

pub(crate) fn refused(domain: &mut Domain, task: u64, step: u64, why: &Why) -> bool {
    let Some((connector, code, _)) = domain.forge.offered_step(task) else { return false };
    if connector != domain.config.forge_connector || code != super::GOAL_CLOSER_CODE {
        return false;
    }
    domain.closer_steps.retire(task, step);
    match why {
        Why::Moved { .. } => false,
        Why::Denied { .. }
        | Why::Problem(_)
        | Why::Refusal(_)
        | Why::Note(_)
        | Why::HoldOwner { .. }
        | Why::Again { .. }
        | Why::Unavailable => {
            if let Some(mut row) = domain.forge.closer(task).cloned() {
                if row.making == Some(c::Step::Close) {
                    row.closer.closed = None;
                } else if row.making == Some(c::Step::CatchUp)
                    && temper_engine_domain_procedures::closer::running_catch_up(&row.closer)
                {
                    row.closer.retry = Some(c::Step::CatchUp);
                }
                row.making = None;
                row.done = false;
                domain.work.push(Work::Forge(forge::Event::Closer { row }));
            }
            if let Some(record) = domain.forge.procedure_context(task)
                && !record.pending.is_empty()
            {
                let Some((connector, code, step)) = domain.forge.offered_step(task) else { return true };
                domain.work.push(super::super::procedure_step(
                    connector,
                    task,
                    step,
                    code,
                    ProcedureStep::new(StepEnd::Wait),
                ));
                return true;
            }
            let reason = b"the goal closer's next change was refused";
            if let Why::Problem(problem) = why {
                let words = problem.why.words();
                let detail = words.strip_prefix(b"Refused: ").unwrap_or(&words);
                super::holds::hold(domain, task, &skein_lib::bytes::concat(&[reason, b": ", detail]));
            } else {
                super::holds::hold(domain, task, reason);
            }
            true
        }
    }
}

/// Close in the repository of the goal's held start, or its ordinary home.
fn closer_repository(domain: &Domain, project: u32, goal: u64) -> Option<forge::Repository> {
    if let Some(holder) = domain.forge.holding_context(goal)
        && let Some(work) = &holder.recipes
        && let Some(tag) = temper_engine_domain_ways::work::branch::repository(&work.parameters)
    {
        return domain.forge.repository_tag(project, tag);
    }
    domain.forge.home(project).cloned()
}
