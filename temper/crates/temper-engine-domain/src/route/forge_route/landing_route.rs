//! Deployment-funded landing tasks and their authorized steps (domain/landing.md, 4.2, 11).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
//! Task-first admission and refused trains follow domain/landing-forming.md, 2 and 3.
use super::{Box, Domain, Env, Limits, List, Queue, Work, forge, landing, tasks};
use forge::LandingHeadTrailers as HeadTrailers;
use jig_domain_contract::procedures;
use skein_forge::api::Repository;

/// A saved task lifecycle can end a candidate's wait or release its parent
/// by delivering the parent's final gate result.
pub(super) fn cohort_saved(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: &tasks::TaskRecord,
    out: &mut Queue<forge::Request>,
) {
    landing_steps::cohort_saved(&mut domain.forge, env, task, out);
}

use temper_engine_domain_procedures::landing::{self as landing_steps, forming};
pub(super) fn wake_member(domain: &mut Domain, change: u64) {
    landing_steps::wake_member(&domain.forge, domain.config.forge_connector, &mut domain.work, change);
}

pub(super) fn lifecycle_saved(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: &tasks::TaskRecord,
    out: &mut Queue<forge::Request>,
) {
    if task.executor() == (tasks::Executor::Job { kind: forge::LAND_KIND })
        && let tasks::Party::Task(owner) = task.requester
        && let tasks::Phase::Held { why: tasks::Hold::Failures(class), .. } = task.phase
        && let Some(run) = task.run()
        && let Some(tasks::RetryNotice::Failed { reason: Some(why), .. }) = &run.retry_notice
        && let Some(spec) = &task.spec.job
        && let Some(request) = forge::jobs::land_request(&spec.bytes)
    {
        domain.forge.landing_push_failed(
            &super::super::environment_forge(env),
            owner,
            &request,
            class == tasks::Class::Lost,
            why,
            out,
        );
    }
    landing_steps::lifecycle_saved(
        &mut domain.landing,
        &domain.forge,
        domain.config.forge_connector,
        &mut domain.work,
        task,
    );
}

pub(super) fn release(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    gate: Option<(u64, skein_forge::api::Commit)>,
    out: &mut Queue<forge::Request>,
) {
    landing_steps::release(&mut domain.forge, env, task, gate, out);
}

/// Judge every derived train at quiescence, after readiness, ending, priority and
/// restart work has settled. One queued decision is committed before judging again
/// so neither a train nor the live-row bound can be reserved twice (domain/landing-turn.md, 2).
pub(crate) fn form_landings(domain: &mut Domain, env: &Env<Limits>) -> bool {
    let trains = domain.forge.waiting_trains();
    if let Some((repository, branch)) = domain.forge.empty_refused_train(&trains) {
        domain.work.push(Work::Forge(forge::Event::TrainRefusal { repository, branch, cause: None }));
        return true;
    }
    if !domain.forge.landing_held() {
        for (repository, branch) in &trains {
            if domain.forge.repository_fresh(*repository) && form_train(domain, env, *repository, branch, &trains) {
                return true;
            }
        }
    }
    domain.landing.judged(env.wall);
    false
}

#[cfg(test)]
pub(super) fn start_landing(domain: &mut Domain, env: &Env<Limits>, task: u64) {
    let Some(change) = domain.forge.change(task) else { return };
    let repository = change.repository;
    let branch = change.base.clone();
    let trains = domain.forge.waiting_trains();
    form_train(domain, env, repository, &branch, &trains);
}

fn form_train(
    domain: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    branch: &[u8],
    trains: &[(Repository, Box<[u8]>)],
) -> bool {
    match forming::select(&domain.forge, domain.config.forge_connector, env, repository, branch, trains) {
        Some(forming::Selected::Hold { task, words }) => {
            super::holds::hold(domain, task, &words);
            true
        }
        Some(forming::Selected::Make(form)) => {
            let project = form.project;
            let ask = match &form.mode {
                forming::Mode::Goal(owner) => procedures::SeedAsk::Delegate { project, owner: *owner },
                forming::Mode::Pull | forming::Mode::Hold(_) => procedures::SeedAsk::Procedure { project },
            };
            super::super::seeds::forge(domain, env, ask, super::SeedDraft::Landing(form))
        }
        Some(forming::Selected::TableFull { changes }) => refuse_table(domain, env, repository, branch, changes),
        None => false,
    }
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    form: forming::Form,
    seed: procedures::RepairSeed,
    delegation: Option<&procedures::DelegationContext>,
) -> bool {
    let Some(formed) = forming::seeded(
        &domain.forge,
        domain.config.forge_connector,
        env,
        form,
        seed,
        delegation,
        domain.deployment().budgets,
    ) else {
        return false;
    };
    let task = formed.row.landing.task;
    let project = formed.row.landing.project;
    domain.landing.begin(task);
    match formed.make {
        Ok(make) => {
            for name in &formed.names {
                super::report_resource(domain, env, project, name);
            }
            if let Some(name) = &formed.take
                && let Some((role, _)) = domain.forge.resource_facts(name)
            {
                super::route_resource(domain, env, project, name, role, forge::resources::BRANCH_HOLD);
            }
            crate::route::forge_procedure(domain, make);
        }
        Err(why) => domain.landing.refused(task, why),
    }
    let mut names = List::with_capacity(env.limits.forge.landing_members.saturating_add(1));
    for name in formed.names {
        names.push(name).expect("one held branch per member");
    }
    if let Some(take) = formed.take {
        names.push(take).expect("train's own hold");
    }
    domain.work.push(Work::LandingAdmission { row: formed.row, names: names.into_boxed() });
    true
}

/// Admission precedes activation, so the first step finds its row (landing-forming.md, 2).
pub(crate) fn admission(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    row: forge::LandingRow,
    names: &[forge::Name],
) {
    let number = row.landing.task;
    let (forming, why) = domain.landing.completed().expect("one forming awaits admission");
    assert_eq!(forming, number, "admission answers its make");
    let first = row.landing.members.first().expect("a landing has members");
    let repository = Repository { forge: first.repository.forge, repository: first.repository.repository };
    if why.is_none() && domain.forge.procedure_context(number).is_some() {
        super::super::forge_event(domain, env, decision, forge::Event::Landing { row });
        for name in names {
            super::super::forge_event(
                domain,
                env,
                decision,
                forge::Event::Hold { entry: 0, task: number, resource: name.clone(), from: None },
            );
        }
        return;
    }
    let (event, hold, fact) = forming::refused(&domain.forge, env, repository, row, why);
    super::super::forge_event(domain, env, decision, event);
    if let Some(hold) = hold {
        super::super::forge_event(domain, env, decision, hold);
    }
    if let Some(fact) = fact {
        super::super::diagnostics::emit(domain, fact);
    }
}

fn refuse_table(
    domain: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    branch: &[u8],
    changes: Box<[u64]>,
) -> bool {
    let Some((event, fact)) = forming::table_full(&domain.forge, env, repository, branch, changes) else {
        return false;
    };
    domain.work.push(Work::Forge(event));
    super::super::diagnostics::emit(domain, fact);
    true
}

/// Retry an idle train from its stored time, not from the current queue window.
pub(crate) fn refusal_deadline(domain: &Domain) -> Option<skein_lib::Wall> {
    landing_steps::refusal_deadline(&domain.landing, &domain.forge)
}

pub(crate) fn start_landing_step(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext) {
    if let Some(heard) = landing_steps::start_landing_step(&domain.forge, &mut domain.work, env, context) {
        super::entry_numbers::take(domain, env, super::entry_numbers::Take::Landing { task: context.task, heard });
    }
}

pub(super) fn landing_decision(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    choice: landing::Decision,
    head_trailers: &[HeadTrailers],
) {
    let job_kind =
        if let landing::Decision::Push { .. } = choice { domain.config.land_kind } else { domain.config.prepare_kind };
    landing_steps::landing_decision(
        &mut domain.forge,
        domain.config.forge_connector,
        job_kind,
        &mut domain.work,
        env,
        task,
        choice,
        head_trailers,
    );
}

/// Judge the same member evidence as a turn merge before creating the land job
/// (temper/docs/design/domain/forge/change/direct.md, 4).
pub(super) fn push(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    choice: landing::Decision,
    candidate: skein_forge::api::Commit,
    evidence: &[forge::LandingEvidence],
) {
    let project = domain.forge.landing(task).expect("landing with a turn").landing.project;
    let roster = super::project_roster(
        &mut domain.engine,
        env,
        jig_domain_contract::Connector(domain.config.forge_connector),
        project,
    );
    let verdict = if let Some(roster) = &roster {
        judge_push(domain, env, task, evidence, roster)
    } else {
        forge::JudgeVerdict::Refuse
    };
    match verdict {
        forge::JudgeVerdict::Met => landing_decision(domain, env, task, choice, &[]),
        forge::JudgeVerdict::Wait | forge::JudgeVerdict::Refuse => {
            if verdict == forge::JudgeVerdict::Refuse {
                let branch = &domain.forge.landing(task).expect("landing with a turn").landing.branch;
                let words = forge::push_words(candidate, branch, b"a member's landing requirements refused the push");
                super::holds::hold(domain, task, &words);
            } else if let Some(roster) = &roster {
                for member in evidence {
                    super::retain_review_wait(domain, env, member.change, &member.facts, roster);
                }
            }
            let wait = landing::Decision::Wait { until: None, on: landing::Awaited::Merge };
            landing_decision(domain, env, task, wait, &[]);
        }
    }
}

fn judge_push(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    evidence: &[forge::LandingEvidence],
    roster: &jig_domain_contract::settings::Roster,
) -> forge::JudgeVerdict {
    let mut verdict = forge::JudgeVerdict::Met;
    let mut signed = List::with_capacity(env.limits.forge.landing_members);
    for member in evidence {
        let Some(row) = domain.forge.change(member.change) else { return forge::JudgeVerdict::Refuse };
        let Some(reviews) = super::landing_reviewers(domain, env, row, &member.facts, roster) else {
            return forge::JudgeVerdict::Refuse;
        };
        let head = member.facts.head.expect("proved member prefix");
        let reviews = (reviews.reviewers.as_ref(), super::effect_routes::owner_sign_off(row, roster));
        for requirement in [5, 6] {
            match domain.forge.judge_landing(roster.scope, requirement, 0, task, head, &member.facts, reviews) {
                Some(forge::JudgeVerdict::Met) => {}
                Some(forge::JudgeVerdict::Wait) | None => verdict = forge::JudgeVerdict::Wait,
                Some(forge::JudgeVerdict::Refuse) => return forge::JudgeVerdict::Refuse,
            }
        }
        signed
            .push((member.change, domain.forge.landing_sign_offs(task, head, &member.facts, reviews)))
            .expect("one sign-off set per member");
    }
    if verdict == forge::JudgeVerdict::Met {
        for (task, signed) in signed.into_boxed() {
            domain.work.push(Work::Forge(forge::Event::Signed { task, signed }));
        }
    }
    verdict
}

// A landing ends for its train alone (domain/landing.md, 4.2, and domain/landing-turn.md, 2).
// Read the inbox, live children, and the round's kept answer, in that order;
// otherwise the prepare is absent (temper/docs/design/domain/landing-preparing.md, 2).
// An ended child's record counts only with an answer the current round keeps for its suffix
// (temper/docs/design/domain/landing-preparing.md, 2).
pub(super) fn tell(domain: &mut Domain, env: &Env<Limits>, task: u64, member: u16, step: forge::LandingNews) {
    landing_steps::tell(&domain.forge, domain.config.forge_connector, &mut domain.work, env, task, member, step);
}

pub(super) fn tell_change(domain: &mut Domain, env: &Env<Limits>, change: u64, words: &[u8]) {
    landing_steps::tell_change(&domain.forge, domain.config.forge_connector, &mut domain.work, env, change, words);
}
