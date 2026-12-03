//! Deployment-funded landing tasks and their authorized steps (domain/landing.md, 4.2, 11).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
//! Task-first admission and refused trains follow domain/landing-forming.md, 2 and 3.
use super::{Box, Domain, Env, LANDING_CODE, Limits, List, Queue, Work, append, forge, landing, tasks};
use forge::LandingHeadTrailers as HeadTrailers;
use jig_domain_contract::procedures;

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

use temper_engine_domain_procedures::landing as landing_steps;
pub(super) fn wake_member(domain: &mut Domain, change: u64) {
    landing_steps::wake_member(&domain.forge, domain.config.forge_connector, &mut domain.work, change);
}

pub(super) fn lifecycle_saved(domain: &mut Domain, task: &tasks::TaskRecord) {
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
    repository: skein_forge::api::Repository,
    branch: &[u8],
    trains: &[(skein_forge::api::Repository, Box<[u8]>)],
) -> bool {
    // Selection is empty while the train is occupied. No dependency unit
    // can change that verdict, and admitting an empty selection does nothing.
    if !domain.forge.train_free(repository, branch)
        || !domain.forge.settling_changes(repository, branch, 1).is_empty()
        || domain.forge.probing_train(repository, branch)
    {
        return false;
    }
    if let Some((refusal, _)) = domain.forge.forming_refusal(repository, branch) {
        match refusal.cause {
            // A saturated retry cannot establish that its queue window has passed.
            forge::FormingRefusal::Jig { retry, .. } if env.wall < retry || retry.as_nanos() == u64::MAX => {
                return false;
            }
            forge::FormingRefusal::Jig { .. } | forge::FormingRefusal::Landings => {}
        }
    }
    let mut excluded = List::with_capacity(env.limits.forge.changes);
    let Some(repo) = domain.forge.repository(repository) else { return false };
    let project = repo.project;
    for (provider, base) in trains {
        for candidate in domain.forge.waiting_changes(*provider, base) {
            let Some(task) = domain.forge.procedure_context(candidate.task) else { continue };
            let held = match task.phase {
                tasks::Phase::Active(_) | tasks::Phase::Waiting => false,
                tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
            };
            if (held
                || temper_engine_domain_procedures::landing::kept(&domain.forge, env, candidate.task)
                || temper_engine_domain_procedures::delegates::change_delegate_live(
                    &domain.forge,
                    domain.config.forge_connector,
                    candidate.task,
                ))
                && !excluded.as_slice().contains(&candidate.task)
            {
                excluded.push(candidate.task).expect("bounded changes");
            }
        }
    }
    let graph = temper_engine_domain_procedures::landing::dependencies(&domain.forge, env, project);
    let units = domain.forge.waiting_units(repository, branch, excluded.as_slice(), &graph, env.wall);
    // The outer forming loop checked this train's repository. A dependency unit
    // can also judge other repositories, including a refusal to join them.
    for unit in &units {
        for task in &unit.changes {
            if let Some(row) = domain.forge.change(*task)
                && row.repository != repository
                && !domain.forge.repository_fresh(row.repository)
            {
                return false;
            }
        }
    }
    let selection = domain.forge.select_waiting(repository, branch, &units);
    // A hold is a committed decision too: judge the remaining train again afterwards.
    if let Some(index) = selection.hold.first() {
        let unit = units.get(skein_lib::usize_of(*index)).expect("selected unit");
        let words = domain.forge.unit_words(&unit.changes);
        let first = unit.changes.first().copied().unwrap_or(unit.task);
        super::holds::hold(domain, first, &words);
        return true;
    }
    let mut members = List::with_capacity(env.limits.forge.landing_members);
    let mut changes = List::with_capacity(env.limits.forge.landing_members);
    for (number, index) in selection.take.iter().enumerate() {
        let unit = units.get(skein_lib::usize_of(*index)).expect("selected unit");
        for task in &unit.changes {
            let Some(mut member) = domain.forge.forming_member(*task, env.limits.forge.gates) else { return false };
            member.unit = u16::try_from(number).expect("bounded units");
            members.push(member).expect("selected members");
            changes.push(*task).expect("selected members");
        }
    }
    match domain.forge.landing_admits(project, changes.as_slice()) {
        Ok(()) => create_landing(domain, env, members, project, branch),
        Err(forge::LandingRefusal::Landings) => refuse_table(domain, env, repository, branch, changes.into_boxed()),
        Err(
            forge::LandingRefusal::Way
            | forge::LandingRefusal::Members
            | forge::LandingRefusal::Repository
            | forge::LandingRefusal::Train,
        ) => false,
    }
}

fn create_landing(
    domain: &mut Domain,
    env: &Env<Limits>,
    members: List<landing::Member>,
    project: u32,
    branch: &[u8],
) -> bool {
    let Some(first) = members.as_slice().first() else { return false };
    let task = first.change;
    let change = domain.forge.change(task).expect("waiting change");
    let mut words = List::with_capacity(env.limits.tasks.spec_bytes.saturating_sub(32));
    append(&mut words, b"Land ");
    let room = skein_lib::usize_of(words.capacity().saturating_sub(words.len()));
    let title = temper_engine_domain_forge_issues::text::fit(&change.title, room, "…".as_bytes());
    append(&mut words, &title);
    super::super::seeds::forge(
        domain,
        env,
        procedures::SeedAsk::Procedure { project },
        super::SeedDraft::Landing { task, members, words, branch: Box::from(branch) },
    )
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut members: List<landing::Member>,
    words: List<u8>,
    branch: Box<[u8]>,
    seed: procedures::RepairSeed,
) -> bool {
    let project = seed.project;
    let number = seed.number();
    let provider = domain.forge.change(task).expect("member").repository;
    let Some(repository) = domain.forge.repository(provider) else { return false };
    let Some(own_branch) = super::tree_branch(repository, number, b'l', number, None, env.limits.forge.name_bytes)
    else {
        return false;
    };
    let mut holdings = List::with_capacity(env.limits.forge.landing_members);
    let mut names = List::with_capacity(env.limits.forge.landing_members);
    for (index, member) in members.iter_mut().enumerate() {
        let suffix =
            if index == 0 { None } else { Some(u64::try_from(index).expect("member index").saturating_add(1)) };
        let Some(branch) = super::tree_branch(repository, number, b'l', number, suffix, env.limits.forge.name_bytes)
        else {
            return false;
        };
        let Some(what) = super::branch_what(&branch, env.limits.forge.name_bytes) else { return false };
        member.branch = branch;
        let name = forge::Name { forge: provider.forge, repository: provider.repository, what };
        let Some(holding) = super::write_holding(domain.config.forge_connector, &name, &env.limits.tasks) else {
            return false;
        };
        holdings.push(holding).expect("one holding per member");
        names.push(name).expect("one branch per member");
    }
    for name in &names {
        super::report_resource(domain, env, project, name);
    }
    let row = forge::LandingRow {
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        step_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: landing::Landing {
            last_left: None,
            searched: None,
            round: landing::Round::new(own_branch.clone()),

            task: number,
            project,
            phase: landing::Phase::Waiting,
            preparation: 0,
            stale_proofs: 0,
            last_prepare: None,
            branch,
            members: members.into_boxed(),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    };
    domain.landing.begin(number);
    crate::route::forge_procedure(
        domain,
        procedures::Up::Repair(Box::new(procedures::Repair {
            seed,
            executor: tasks::Executor::Procedure { connector: domain.config.forge_connector, code: LANDING_CODE },
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: words.into_boxed(),
                parameters: Box::new([
                    tasks::Parameter::Number { name: 1, value: u64::from(project) },
                    tasks::Parameter::Number { name: 2, value: task },
                ]),
                inputs: Box::new([]),
            },
            contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
            holdings: holdings.into_boxed(),
        })),
    );
    domain.work.push(Work::LandingAdmission { row, names: names.into_boxed() });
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
    let repository =
        skein_forge::api::Repository { forge: first.repository.forge, repository: first.repository.repository };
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
    let words = temper_engine_domain_procedures::landing::refusal_words(why);
    let branch = row.landing.branch;
    let log = match domain.forge.forming_refusal(repository, &branch) {
        Some((previous, _)) => match &previous.cause {
            forge::FormingRefusal::Jig { why, .. } => why.as_ref() != words,
            forge::FormingRefusal::Landings => true,
        },
        None => true,
    };
    let retry =
        skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.forge.queue_window.as_nanos()));
    let cause = forge::FormingRefusal::Jig { number, why: Box::from(words), retry };
    super::super::forge_event(
        domain,
        env,
        decision,
        forge::Event::TrainRefusal { repository, branch: branch.clone(), cause: Some(cause) },
    );
    if log {
        let mut changes = List::with_capacity(env.limits.forge.landing_members);
        for member in &row.landing.members {
            changes.push(member.change).expect("bounded landing members");
        }
        super::super::diagnostics::emit(
            domain,
            crate::Fact::LandingRefused {
                task: number,
                repository,
                branch,
                why: Box::from(words),
                changes: changes.into_boxed(),
            },
        );
    }
}

fn refuse_table(
    domain: &mut Domain,
    env: &Env<Limits>,
    repository: skein_forge::api::Repository,
    branch: &[u8],
    changes: Box<[u64]>,
) -> bool {
    if let Some((refusal, _)) = domain.forge.forming_refusal(repository, branch)
        && refusal.cause == forge::FormingRefusal::Landings
    {
        return false;
    }
    let holders = domain.forge.landing_room_holders();
    domain.work.push(Work::Forge(forge::Event::TrainRefusal {
        repository,
        branch: Box::from(branch),
        cause: Some(forge::FormingRefusal::Landings),
    }));
    super::super::diagnostics::emit(
        domain,
        crate::Fact::LandingTableRefused {
            repository,
            branch: Box::from(branch),
            limit: env.limits.forge.landings,
            holders,
            changes,
        },
    );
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
    landing_steps::landing_decision(
        &mut domain.forge,
        domain.config.forge_connector,
        domain.config.prepare_kind,
        &mut domain.work,
        env,
        task,
        choice,
        head_trailers,
    );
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
