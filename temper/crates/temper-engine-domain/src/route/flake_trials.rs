//! Route flake-proof decisions through the engine and forge in decision order.
use super::{Decision, Domain, Env, Limits, forge, forge_route, tasks};
use jig_domain_contract::procedures;
use skein_forge::api::Repository;
use skein_lib::Queue;
use temper_engine_domain_procedures::flake_trials::{self as trials, CODE, Driver, Order, Phase, Procedure, Subject};
pub(crate) use trials::Flights;

pub(super) fn kept(domain: &mut Domain, record: &forge::Stored) {
    if domain.config.trial_kind.is_some() {
        trials::kept(&mut domain.flake_trials, record);
    }
}

pub(super) fn catch_up(domain: &mut Domain) {
    if domain.config.trial_kind.is_some() {
        trials::catch_up(&mut domain.flake_trials, &domain.forge);
    }
}

pub(super) fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) -> bool {
    if domain.stopping || domain.engine_settling || !domain.flake_trials.has_changed() {
        return false;
    }
    let mut changed = trials::take_changed(&mut domain.flake_trials);
    while let Some(repository) = changed.pop_first() {
        refresh(domain, env, decision, repository);
    }
    true
}

fn refresh(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, repository: Repository) {
    let drivers = trials::drivers_at(&domain.flake_trials, repository);
    let mut busy = false;
    for &(task, driver) in &drivers {
        match driver.phase {
            Phase::Idle => {
                if trials::current(&domain.forge, driver.subject).is_none() {
                    wake(domain, task);
                }
            }
            Phase::Running(child)
                if trials::current(&domain.forge, driver.subject).is_none() && !offered(domain, child) =>
            {
                busy = true;
                drain(domain, task, driver.subject.project, child);
            }
            Phase::Lost(child) => {
                busy = true;
                drain(domain, task, driver.subject.project, child);
            }
            Phase::Running(_) | Phase::Selected | Phase::Draining(_) => busy = true,
        }
    }
    let Some((project, rows)) = trials::claims_at(&domain.forge, repository) else { return };
    let mut oldest = None;
    for (number, claim) in rows.into_boxed() {
        let subject = Subject { project, number, claim, repository };
        let mut existing = None;
        for &(task, driver) in &drivers {
            if driver.subject == subject {
                existing = Some((task, driver));
                break;
            }
        }
        let Some((task, order)) = ready(domain, env, decision, subject, existing) else { continue };
        let candidate = (order, task);
        if let Some(previous) = oldest
            && previous <= candidate
        {
            continue;
        }
        oldest = Some(candidate);
    }
    if !busy && let Some((_, task)) = oldest {
        domain.flake_trials.select(task);
        wake(domain, task);
    }
}

fn ready(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    subject: Subject,
    existing: Option<(u64, Driver)>,
) -> Option<(u64, Order)> {
    let candidate = trials::candidate(&domain.forge, subject, existing)?;
    if let Some(row) = candidate.update {
        let mut out = Queue::uncapped();
        trials::keep(&mut domain.forge, &env.limits.forge, row, &mut out);
        forge_route::outputs(domain, env, decision, &mut out);
    }
    let task = match candidate.procedure {
        Procedure::Existing(task) => task,
        Procedure::New(driver) => {
            let seed =
                super::seeds::forge_reply(domain, env, procedures::SeedAsk::Procedure { project: subject.project })?;
            let task = seed.number();
            let up = trials::make(
                &mut domain.flake_trials,
                domain.config.forge_connector,
                driver,
                *seed,
                env.limits.tasks.result_bytes,
            );
            super::forge_procedure(domain, up);
            task
        }
    };
    Some((task, candidate.order))
}

pub(super) fn restored(domain: &mut Domain, context: &tasks::RunContext) {
    trials::restored(&mut domain.flake_trials, domain.config.forge_connector, context);
}

fn offered(domain: &Domain, child: u64) -> bool {
    if let Some(workspace) = domain.job_workspaces.get(&child) { workspace.offered } else { false }
}

fn wake(domain: &mut Domain, task: u64) {
    super::forge_procedure(domain, procedures::Up::Wake { task });
}

fn drain(domain: &mut Domain, task: u64, project: u32, child: u64) {
    let up = trials::drain(&mut domain.flake_trials, task, project, child);
    super::forge_procedure(domain, up);
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &tasks::RunContext,
    step: u64,
) {
    let (next, cannot_make) =
        trials::start(&domain.flake_trials, &domain.forge, &env.limits.forge, domain.config.trial_kind, context);
    if cannot_make {
        unrunnable(domain, env, decision, context.task, b"its trial job cannot be made");
    }
    domain.work.push(super::procedure_step(domain.config.forge_connector, context.task, step, CODE, next));
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, child: u64) {
    let mut out = Queue::uncapped();
    trials::made(&mut domain.flake_trials, &mut domain.forge, &env.limits.forge, task, child, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(super) fn refused(domain: &mut Domain, task: u64) {
    trials::refused(&mut domain.flake_trials, task);
}

pub(super) fn unrunnable(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, words: &[u8]) {
    let mut out = Queue::uncapped();
    if let Some(repository) =
        trials::unrunnable(&mut domain.flake_trials, &mut domain.forge, env, task, words, &mut out)
    {
        forge_route::outputs(domain, env, decision, &mut out);
        trials::due(&mut domain.flake_trials, repository);
    }
}

pub(super) fn ended(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: &tasks::TaskRecord) {
    let mut out = Queue::uncapped();
    trials::ended(&mut domain.flake_trials, &mut domain.forge, env, domain.config.forge_connector, task, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(super) fn backed_off(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: &tasks::TaskRecord) {
    if let Some((cancel, unrun)) = trials::backed_off(&mut domain.flake_trials, &domain.forge, task) {
        super::forge_procedure(domain, cancel);
        if let Some((row, words)) = unrun {
            let mut out = Queue::uncapped();
            trials::unrun(&mut domain.forge, env, row, words, &mut out);
            forge_route::outputs(domain, env, decision, &mut out);
        }
    }
}

pub(super) fn workspace(
    domain: &Domain,
    env: &Env<Limits>,
    context: &jig_domain_contract::parts::Preparation,
) -> Option<forge_route::WorkspacePlan> {
    trials::workspace(&domain.flake_trials, &domain.forge, env, context)
}
