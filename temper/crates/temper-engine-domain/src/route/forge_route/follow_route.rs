//! Standing follow decisions (temper/docs/design/domain/forge/follows.md, 4–5).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use super::{Box, Decision, Domain, Env, Limits, List, Work, append, forge, tasks};
use crate::route::work::{
    Refusal,
    following::{self, FollowWay},
};
use forge::follows::FollowRefusal;
use jig_domain_contract::ops::Why;
use jig_domain_contract::procedures;
use skein_forge::api::Commit;
use temper_engine_domain_procedures::follow;
impl Domain {
    pub fn follow_start(&mut self, project: u32, follow: u32, after: Commit) -> Result<(), FollowRefusal> {
        let row = self.forge.follow_start(project, follow, after)?;
        self.work.push(Work::Forge(forge::Event::Follow { row }));
        Ok(())
    }
}
pub(super) fn start(domain: &mut Domain, env: &Env<Limits>, project: u32, follow: u32) {
    let Some(row) = domain.forge.follow_row(project, follow).cloned() else { return };
    if row.task.is_some() || row.stopped.is_some() {
        return;
    }
    let Some(setting) = domain.forge.follow(project, follow) else { return };
    let Some(source) = domain.forge.repository(setting.source.repository) else { return };
    let Some(target) = domain.forge.repository(setting.target.repository) else { return };
    let mut words = List::uncapped();
    append(&mut words, b"Follow ");
    append(&mut words, &super::decimal(u64::from(follow)));
    append(&mut words, b" of project ");
    append(&mut words, &super::decimal(u64::from(project)));
    append(&mut words, b": ");
    append(&mut words, &super::repository_name(source));
    append(&mut words, b" ");
    append(&mut words, follow::branch(&setting.source.branch, source));
    append(&mut words, b" into ");
    append(&mut words, &super::repository_name(target));
    append(&mut words, b" ");
    append(&mut words, follow::branch(&setting.target.branch, target));
    let owner = setting.owner;
    super::super::seeds::forge(
        domain,
        env,
        match owner {
            forge::settings::FollowOwner::Task(owner) => procedures::SeedAsk::Delegate { project, owner },
            forge::settings::FollowOwner::Person(_) => procedures::SeedAsk::RepairOrProcedure { project },
        },
        super::SeedDraft::Follow { row, owner, words },
    );
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut row: forge::FollowRow,
    owner: forge::settings::FollowOwner,
    words: List<u8>,
    seed: procedures::RepairSeed,
    delegation: Option<&procedures::DelegationContext>,
) -> bool {
    let executor = tasks::Executor::Procedure { connector: domain.config.forge_connector, code: super::FOLLOW_CODE };
    let spec = tasks::Spec {
        job: None,
        asks: false,
        words: words.into_boxed(),
        parameters: Box::new([]),
        inputs: Box::new([]),
    };
    let contract = tasks::Contract::Report { words: env.limits.tasks.result_bytes };
    row.task = Some(seed.number());
    match owner {
        forge::settings::FollowOwner::Person(_) => {
            crate::route::forge_procedure(
                domain,
                procedures::Up::Repair(Box::new(procedures::Repair {
                    seed,
                    executor,
                    spec,
                    contract,
                    holdings: Box::new([]),
                })),
            );
            domain.work.push(Work::Forge(forge::Event::Follow { row }));
            true
        }
        forge::settings::FollowOwner::Task(owner) => {
            let Some(context) = delegation else {
                stop(domain, row, owner, b"lifetime task capacity or unavailable owner");
                return false;
            };
            let budgets = domain.deployment().budgets;
            match seed.delegate(
                owner,
                context,
                domain.config.forge_connector,
                super::FOLLOW_CODE,
                spec,
                contract,
                budgets,
            ) {
                Ok(make) => {
                    domain.work.push(Work::Forge(forge::Event::Follow { row }));
                    crate::route::forge_procedure(domain, make);
                    true
                }
                Err(why) => {
                    stop(domain, row, owner, refusal(why));
                    false
                }
            }
        }
    }
}
fn stop(domain: &mut Domain, mut row: forge::FollowRow, owner: u64, why: &[u8]) {
    let mut words = List::uncapped();
    append(&mut words, b"its owner, task ");
    append(&mut words, &super::decimal(owner));
    append(&mut words, b", could not make its task: ");
    append(&mut words, why);
    row.stopped = Some(words.into_boxed());
    domain.work.push(Work::Forge(forge::Event::Follow { row }));
}
fn refusal(why: tasks::Refusal) -> &'static [u8] {
    if why == tasks::Refusal::Funding {
        b"insufficient spend"
    } else if why == tasks::Refusal::Depth {
        b"delegation depth"
    } else if why == tasks::Refusal::Tree {
        b"lifetime task capacity"
    } else {
        b"task admission refused"
    }
}
pub(crate) fn make_refused(domain: &mut Domain, task: u64, why: tasks::Refusal) -> bool {
    if domain.forge.procedure_context(task).is_some() {
        return false;
    }
    let Some(row) = domain.forge.follow_task(task).cloned() else { return false };
    let Some(setting) = domain.forge.follow(row.project, row.follow) else { return false };
    let forge::settings::FollowOwner::Task(owner) = setting.owner else { return false };
    stop(domain, row, owner, refusal(why));
    true
}
pub(crate) fn step(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, context: &tasks::RunContext) {
    let task = context.task;
    let Some(row) = domain.forge.follow_task(task) else { return };
    let (project, number) = (row.project, row.follow);
    let Some(setting) = domain.forge.follow(project, number) else { return };
    let person = match setting.owner {
        forge::settings::FollowOwner::Person(person) => Some(person),
        forge::settings::FollowOwner::Task(owner) => {
            let mut person = None;
            for ancestor in &context.lineage {
                if ancestor.task == owner
                    && let tasks::Party::Person(requester) = ancestor.requester
                {
                    person = Some(requester);
                }
            }
            person
        }
    };
    let Some(person) = person else {
        super::holds::hold(domain, task, b"the follow's owner has no person requester");
        return;
    };
    let way = setting.way.clone();
    let roster = crate::route::findings::roster(domain, env, project);
    let resolved = following::resolve(
        domain,
        env,
        decision,
        FollowWay { project, person, name: way.as_deref(), roster: roster.as_ref() },
    );
    let resolved = match resolved {
        Ok(resolved) => resolved,
        Err(Refusal::Unread) => {
            if let Some((connector, code, step)) = domain.forge.offered_step(task) {
                domain.work.push(super::super::procedure_step(
                    connector,
                    task,
                    step,
                    code,
                    procedures::ProcedureStep::new(procedures::StepEnd::Wait),
                ));
            }
            return;
        }
        Err(why) => {
            let words = following::refusal_words(domain, project, why);
            let words =
                skein_lib::bytes::concat(&[b"follow ", &super::decimal(u64::from(number)), b"'s way: ", &words]);
            super::holds::hold(domain, task, &words);
            return;
        }
    };
    let plan = match follow::plan(
        &domain.forge,
        domain.config.forge_connector,
        env,
        context,
        &resolved,
        domain.deployment().budgets,
    ) {
        Ok(Some(plan)) => plan,
        Ok(None) => return,
        Err(words) => {
            super::holds::hold(domain, task, &words);
            return;
        }
    };
    domain.follow_steps.keep(task, plan.step, plan.pending);
    domain.work.push(super::super::procedure_step(plan.connector, task, plan.step, plan.code, plan.decision));
}
pub(super) fn ways_read(domain: &mut Domain, project: u32) {
    let connector = jig_domain_contract::Connector(domain.config.forge_connector);
    for (&(scope, _), row) in domain.forge.follow_rows() {
        if scope == project
            && let Some(task) = row.task
        {
            let wake = jig_domain_contract::Up::Procedures(procedures::Up::Wake { task });
            domain.work.push(Work::Connector(connector, wake));
        }
    }
}

pub(crate) fn made(
    domain: &mut Domain,
    task: u64,
    step: u64,
    children: &[u64],
    credits: &[jig_domain_contract::ops::QuestionContext],
) {
    follow::made(
        &mut domain.follow_steps,
        &domain.forge,
        domain.config.forge_connector,
        &mut domain.work,
        task,
        step,
        children,
        credits,
    );
}
pub(crate) fn refused(domain: &mut Domain, task: u64, step: u64, why: &Why) -> bool {
    let Some(words) = follow::refused(&mut domain.follow_steps, task, step, why) else { return false };
    super::holds::hold(domain, task, &words);
    true
}
/// A made or amended change is told with its admitted specification.
pub(in crate::route) fn spec_changed(domain: &mut Domain, context: &tasks::RunContext) {
    follow::spec_changed(&domain.forge, &mut domain.work, context);
}

/// A member's hold or release is told after the task write; refresh from the new context.
pub(in crate::route) fn member_changed(domain: &mut Domain, requester: tasks::Party) {
    follow::member_changed(&domain.follow_steps, &domain.forge, &mut domain.work, requester);
}

/// Refresh the role's pending end notice while the member closes.
pub(in crate::route) fn member_closing(domain: &mut Domain, requester: tasks::Party) {
    if let tasks::Party::Task(follow) = requester
        && let Some(row) = domain.forge.follow_task(follow)
        && let Some(setting) = domain.forge.follow(row.project, row.follow)
        && let forge::settings::FollowOwner::Task(_) = setting.owner
    {
        member_changed(domain, requester);
    }
}

pub(crate) fn saved(domain: &mut Domain, record: &jig_domain_core::Record) {
    follow::saved(&domain.follow_steps, &domain.forge, &mut domain.work, record);
}

pub(in crate::route) fn held_wait(forge: &mut forge::Domain, task: u64, why: tasks::Hold) {
    if why == tasks::Hold::Stalled {
        forge.stall_follow_wait(task);
    } else {
        forge.hold_follow_wait(task);
    }
}

#[cfg(test)]
mod tests;
