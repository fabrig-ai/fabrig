//! A check's goal-local snapshot and report (temper/docs/design/domain/forge/reds.md, 5.1, 5.7 and 5.8).
use super::super::findings;
use super::{Domain, forge, tasks};
use alloc::boxed::Box;
use skein_lib::{Env, Map, Queue, Set};
use temper_engine_domain_reporting::reds;

pub use temper_engine_domain_boundary::wire::RunRed;

/// Read only the reds applying to this live, fenced attempt.
#[must_use]
pub fn reds_for_run(domain: &Domain, run: &tasks::RunContext) -> Box<[RunRed]> {
    reds::reds_for_run(&domain.forge, domain.limits.forge.branch_reds, domain.limits.forge.name_bytes, run)
}

/// Read whether this run started from a dependency that has landed
/// (temper/docs/design/domain/forge/change/questions.md, 1, A running producer catches up).
pub(crate) fn landed_for_run(domain: &Domain, run: &tasks::RunContext, head: &[u8; 32]) -> bool {
    reds::landed_for_run(&domain.forge, run, head)
}

fn goal_for_change(domain: &Domain, change: &forge::ChangeRow) -> Option<u64> {
    reds::goal_for_change(&domain.forge, domain.limits.forge.name_bytes, change)
}

fn change_for_run<'a>(domain: &'a Domain, run: &tasks::RunContext) -> Option<&'a forge::ChangeRow> {
    reds::change_for_run(&domain.forge, run)
}

/// Report decisions belong to domain/forge/reds.md, 5.7 and 5.8.
pub(crate) fn check_results(
    domain: &mut Domain,
    env: &Env<crate::Limits>,
    decision: &mut crate::Decision,
    run: &tasks::RunContext,
    attempt: u64,
    results: crate::wire::CheckResults,
) {
    let task = run.task;
    if !checking(run) {
        return;
    }
    let project = run.project;
    let Some(repository) = domain.forge.repository_tag(project, results.tag) else { return };
    if !first_report(domain, task, attempt, results.tag, results.check) {
        return;
    }
    let mut out = Queue::uncapped();
    match results.verdict {
        crate::wire::Verdict::Passed => {
            if let Some(change) = change_for_run(domain, run)
                && change.repository == repository.provider
                && let Some(goal) = goal_for_change(domain, change)
            {
                domain.forge.observe_reds(change.task, goal, &results.passed, &results.failed, &mut out);
            }
        }
        crate::wire::Verdict::Refused => {}
    }
    super::outputs(domain, env, decision, &mut out);
    let can_flake = domain.forge.project_checks_can_flake(project);
    let mut flakes = Set::with_capacity(u32::try_from(results.flakes.len()).expect("bounded check flakes"));
    if can_flake {
        for flake in &results.flakes {
            flakes.insert(flake.key.clone()).expect("bounded check flakes");
        }
    }
    let observations = observations(&results, &flakes);
    domain.forge.observe_check_rates(&env.limits.forge, project, repository.provider, &observations, &mut out);
    super::outputs(domain, env, decision, &mut out);
    for flake in &results.flakes {
        if !flakes.remove(&flake.key) {
            continue;
        }
        let signature = forge::FindingSignature {
            repository: repository.provider,
            source: b"check".as_slice().into(),
            ids: Box::new([flake.key.clone()]),
            first: Box::default(),
            many: false,
        };
        let title = skein_lib::bytes::concat(&[b"Flake in a delivery's check: ", &flake.key]);
        let title = title.get(..character_start(&title, 200)).expect("title prefix").into();
        let body = flake_body(&repository, task, attempt, &results, flake);
        match domain.forge.prepare_check_flake(
            &env.limits.forge,
            env.wall,
            forge::Filer::Task(task),
            project,
            signature,
            title,
            body,
        ) {
            Ok(forge::CheckFlake::Filed(write)) => {
                drop(findings::commit(domain, env, decision, write, findings::Notice::Finding));
            }
            Ok(forge::CheckFlake::Counted(write)) => {
                domain.forge.commit_finding(&env.limits.forge, write, &mut out);
                super::outputs(domain, env, decision, &mut out);
            }
            Err(_) => {}
        }
    }
}

/// The fleet fences the attempt. Its worker sends reports in check order for
/// each repository, so one watermark per tag suffices until the proof ends.
fn first_report(domain: &mut Domain, task: u64, attempt: u64, tag: u64, check: u64) -> bool {
    if check == 0 {
        return false;
    }
    let key = (task, attempt);
    if !domain.reported_checks.contains_key(&key) {
        domain.reported_checks.insert(key, Map::uncapped()).expect("one report table per live proof");
    }
    let reports = domain.reported_checks.get_mut(&key).expect("report table for live attempt");
    if let Some(last) = reports.get_mut(&tag) {
        if check <= *last {
            return false;
        }
        *last = check;
    } else {
        reports.insert(tag, check).expect("repository admitted for this project");
    }
    true
}

fn observations(results: &crate::wire::CheckResults, flakes: &Set<Box<[u8]>>) -> Map<Box<[u8]>, bool> {
    let mut keys = Map::uncapped();
    for key in &results.passed {
        if !flakes.contains(key) {
            keys.insert(key.clone(), false).expect("admitted report keys");
        }
    }
    for key in &results.failed {
        if !flakes.contains(key) {
            keys.insert(key.clone(), true).expect("admitted report keys");
        }
    }
    keys
}

pub(crate) fn checking(run: &tasks::RunContext) -> bool {
    match run.phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    }
}

fn flake_body(
    repository: &forge::Repository,
    task: u64,
    attempt: u64,
    results: &crate::wire::CheckResults,
    flake: &crate::wire::Flake,
) -> Box<[u8]> {
    reds::flake_body(repository, task, attempt, results, flake)
}

fn character_start(words: &[u8], limit: usize) -> usize {
    reds::character_start(words, limit)
}
