//! Take outbox numbers at the point the forge needs them (jig/docs/design/domain/engine/peers.md, 5.1).

use super::{
    ChangeStep, Domain, Env, Limits, Token, Work, change_step, delegate_record, forge, forge_issues, holds, relay,
};
use alloc::boxed::Box;
use jig_domain_contract::{
    Ask, Connector, Up,
    effects::{self, EntryNumbers},
};
use jig_domain_core::engine;
use skein_forge::api::Repository;
use skein_lib::Queue;

pub(super) enum Candidate {
    Project { repository: Repository, view: forge_issues::GoalView },
    ProjectDesired { goal: u64 },
    Change { task: u64, repository: Repository, base: Box<[u8]>, mode: Change },
}

pub(super) enum Change {
    /// A due step may consume a release from a hold on questions.
    Due,
    Refresh,
    /// A held read is not a release.
    Held,
}

/// Request and resume inline, before any other work can reserve a number.
#[must_use]
pub(super) fn reserve(domain: &mut Domain, env: &Env<Limits>, resume: Candidate) -> bool {
    let request = next_request(domain);
    let Some(entry) = numbered(domain, env, request, EntryNumbers::Reserve { request }) else { return false };
    domain.entry_review_owed = true;
    let event = match resume {
        Candidate::Project { repository, view } => forge::Event::Project { entry, repository, view },
        Candidate::ProjectDesired { goal } => forge::Event::ProjectDesired { entry, goal },
        Candidate::Change { task, repository, base, mode } => {
            let held_read = match mode {
                Change::Due => {
                    release_questions(domain, task);
                    false
                }
                Change::Refresh => false,
                Change::Held => true,
            };
            change_step(domain, env, task, entry, repository, &base, held_read)
        }
    };
    domain.work.push(Work::Forge(event));
    true
}

fn release_questions(domain: &mut Domain, task: u64) {
    let Some(row) = domain.forge.change(task) else { return };
    let Some(record) = domain.engine.core().tasks.task(task) else { return };
    if !relay::questions_held(&row.change.state) || !delegate_record::release_reason(record.due_reason) {
        return;
    }
    let Some((_, _, step)) = domain.engine.core().tasks.procedure_due(task) else { return };
    domain
        .forge_delegating
        .insert(
            (task, step),
            ChangeStep { delegate: None, relayed: None, refusal: None, released: true, passing: None },
        )
        .expect("one released relay per change step");
    let record = domain.engine.core().tasks.task(task).expect("released change");
    let release = forge::TaskRelease {
        revision: record.revisions.hold,
        at: record.phase_since,
        measure: record.due_reason == jig_domain_tasks::Why::Measured,
    };
    domain.work.push(Work::Forge(forge::Event::ReleaseChange { task, release: Some(release) }));
}

pub(super) enum Take {
    GoalBranch { task: u64 },
    Release { task: u64 },
    Landing { task: u64, heard: forge::LandingHeard },
    Tier { task: u64, heard: forge::TierHeard },
}

pub(super) fn take(domain: &mut Domain, env: &Env<Limits>, resume: Take) {
    let request = next_request(domain);
    let entry = numbered(domain, env, request, EntryNumbers::Take { request });
    let event = match resume {
        Take::GoalBranch { task } => {
            let Some(entry) = entry else {
                holds::hold(domain, task, b"connector entry numbers exhausted while making a goal branch");
                return;
            };
            forge::Event::ContinueGoalBranch { task, entry }
        }
        Take::Release { task } => {
            let Some(entry) = entry else {
                holds::hold(domain, task, b"connector entry numbers exhausted while releasing resources");
                return;
            };
            forge::Event::ContinueRelease { task, entry }
        }
        Take::Landing { task, heard } => {
            let Some(entry) = entry else { return };
            domain.forge.offered_landing(task);
            forge::Event::StepLanding { task, entry, heard }
        }
        Take::Tier { task, heard } => {
            let Some(entry) = entry else { return };
            domain.forge.offered_tier(task);
            forge::Event::StepTier { task, entry, heard }
        }
    };
    domain.work.push(Work::Forge(event));
}

pub(super) fn keep(domain: &mut Domain, env: &Env<Limits>, entry: u64) {
    report(domain, env, EntryNumbers::Kept { entry });
}

pub(in crate::route) fn retain(domain: &mut Domain, env: &Env<Limits>) {
    // Only a successful reservation can leave a candidate above the allocated rows.
    if !domain.entry_review_owed {
        return;
    }
    let connector = Connector(domain.config.forge_connector);
    let mut out = step(domain, env, connector, EntryNumbers::Review);
    let through = match out.pop() {
        None => {
            domain.entry_review_owed = false;
            return;
        }
        Some(engine::Request::Ask(to, Ask::Effects(effects::Ask::EntryCandidateCeiling { through }))) => {
            assert_eq!(to, connector, "ceiling to the requesting connector");
            through
        }
        Some(_) => unreachable!("the review answers with the reserved ceiling"),
    };
    assert!(out.is_empty(), "the review gives only the reserved ceiling");
    let last = domain.forge.last_change_candidate(through);
    report(domain, env, EntryNumbers::Held { last });
    domain.entry_review_owed = last != 0;
}

fn next_request(domain: &mut Domain) -> Token {
    let request = Token::new(domain.next_entry_request);
    domain.next_entry_request = domain.next_entry_request.checked_add(1).expect("forge entry request token room");
    request
}

fn numbered(domain: &mut Domain, env: &Env<Limits>, request: Token, up: EntryNumbers) -> Option<u64> {
    let connector = Connector(domain.config.forge_connector);
    let mut out = step(domain, env, connector, up);
    let Some(engine::Request::Ask(to, Ask::Effects(effects::Ask::EntryNumbered { request: answered, entry }))) =
        out.pop()
    else {
        unreachable!("entry numbering answers inline");
    };
    assert_eq!(to, connector, "answer to the requesting connector");
    assert_eq!(answered, request, "answer to the forge's entry request");
    assert!(out.is_empty(), "entry numbering emits only its answer");
    entry
}

fn report(domain: &mut Domain, env: &Env<Limits>, up: EntryNumbers) {
    let connector = Connector(domain.config.forge_connector);
    let out = step(domain, env, connector, up);
    assert!(out.is_empty(), "reporting entry candidates emits nothing");
}

fn step(domain: &mut Domain, env: &Env<Limits>, connector: Connector, up: EntryNumbers) -> Queue<engine::Request> {
    crate::engine::step(
        &mut domain.engine,
        env,
        engine::Event::Connector(connector, Up::Effects(effects::Up::EntryNumbers(up))),
    )
}
