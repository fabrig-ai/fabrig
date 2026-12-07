//! Load bounded live rows, refuse missing links, then rebuild derived state
//! (jig/docs/design/domain/engine/restart.md; jig/docs/design/domain/tasks/README.md, 7).
//! Retained rows stay in root storage. A fit refusal remains sticky.
use crate::domain::{Domain, Startup, Task, activate, publish, record, schedule_alarm, snapshot, task_mut};
use crate::{
    Active, Closing, Executor, Limits, Party, Phase, Problem, Refusal, Request, Stage, Stored, TaskRecord, Was,
};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue};

pub(crate) mod failure;
pub(crate) mod fit;
pub(crate) mod models;

pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>, stored: Stored, out: &mut Queue<Request>) {
    match domain.startup {
        Startup::Failed => return,
        Startup::Checked | Startup::Ready | Startup::Restoring => {}
    }
    assert!(domain.startup == Startup::Restoring, "restore row after load completed");
    let key = stored.key();
    if let Err(cause) = load(domain, &env.limits, stored) {
        failed(domain, crate::RestoreFailure { key, cause }, out);
    }
}

#[expect(clippy::too_many_lines, reason = "each durable row is classified for the live restore")]
fn load(domain: &mut Domain, limits: &Limits, stored: Stored) -> Result<(), crate::RestoreCause> {
    let key = stored.key();
    match stored {
        Stored::Work(row) => crate::recipes::restore(domain, limits, *row)?,
        Stored::PlacedHold(hold) => {
            assert!(!domain.placed.contains_key(&hold.number), "restore {key:?}: duplicate hold index");
            fit::placed(&hold, limits)?;
            fit::room(crate::RestoreBound::PlacedHolds, domain.placed.len(), domain.placed.capacity())?;
            domain.placed.insert(hold.number, *hold).expect("restored hold room");
        }
        Stored::PersonProposal(row) => {
            assert!(!domain.person_proposals.contains_key(&row.number), "restore {key:?}: duplicate proposal index");
            fit::person_proposal(&row, limits)?;
            fit::room(
                crate::RestoreBound::PersonProposals,
                domain.person_proposals.len(),
                domain.person_proposals.capacity(),
            )?;
            let inserted = domain.person_proposals.insert(row.number, *row);
            assert!(inserted == Ok(None), "restored person proposal admitted");
        }
        Stored::Live(mut task) => {
            let attempt = crate::attempts::names(&task.phase);
            if let Some(run) = task.run_mut()
                && run.open_attempt.is_none()
            {
                run.open_attempt = match attempt {
                    Some(attempt) => Some(crate::OpenAttempt {
                        attempt,
                        claimed: None,
                        started: None,
                        from: 0,
                        end: None,
                        sources: None,
                        guide_limit: 0,
                    }),
                    None => None,
                };
            }
            let number = task.number;
            assert!(!domain.names.contains_key(&number), "restore {key:?}: duplicate live index");
            fit::room(crate::RestoreBound::Tasks, domain.tasks.len(), domain.tasks.capacity())?;
            fit::task(limits, &task)?;
            fit::settings(domain, &task)?;
            domain.timer_subscriptions = fit::timers(domain, &task)?;
            let executor = task.executor();
            let wake_mark = task.wake_mark;
            let card = task.card;
            let observed_hold = match task.phase {
                Phase::Held { why, .. } => Some(why),
                Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => None,
            };
            match task.executor() {
                Executor::Agent { .. } => {
                    domain.live_agents = domain.live_agents.checked_add(1).expect("bounded restored agents");
                }
                Executor::Person(_) | Executor::Procedure { .. } | Executor::Job { .. } => {}
            }
            crate::settings::hold(domain, &task);
            crate::project_charters::hold(domain, &task);
            let mut restored = Task::new(*task);
            restored.observed_phase = Some(restored.record.phase.clone());
            restored.observed_hold = observed_hold;
            let id = domain.tasks.insert(restored).expect("restored task admitted");
            let indexed = domain.names.insert(number, id);
            assert!(indexed == Ok(None), "restored name admitted");
            if let Some(card) = card {
                crate::cards::index(domain, number, card);
            }
            crate::stuck::index_executor(domain, number, executor);
            crate::stuck::index_mark(domain, number, wake_mark);
            crate::questions::index(domain, number);
            let task = task_mut(domain, number).expect("indexed restored task");
            task.published = Some(Box::new(task.record.clone()));
            crate::waits::refresh(domain, number);
            crate::decision_holdings::restore_owner(domain, number);
        }
        Stored::Stub(stub) => {
            assert!(!domain.stubs.contains_key(&stub.task), "restore {key:?}: duplicate stub index");
            fit::room(crate::RestoreBound::Stubs, domain.stubs.len(), domain.stubs.capacity())?;
            domain.stubs.insert(stub.task, stub).expect("bounded restored stub");
        }
        Stored::Writer(slot) => crate::writers::restore(domain, limits, slot)?,
        Stored::Pool(row) => crate::holds::restore_pool(domain, limits, row)?,
        Stored::Ledger(record) => crate::funders::restore_funding(domain, record)?,
        Stored::Summary(_)
        | Stored::Retention(_)
        | Stored::LiveCold { .. }
        | Stored::Update(_)
        | Stored::EndedByParty(_)
        | Stored::EndedByProject(_)
        | Stored::EndedWorkByProject(_)
        | Stored::EndedTrackedByProject(_)
        | Stored::EndedDelegate(_)
        | Stored::Delegate(_)
        | Stored::Result(_)
        | Stored::DecidedProposal(_)
        | Stored::ClosedLedger(_)
        | Stored::Ended(_)
        | Stored::Attempt(_)
        | Stored::Timeline(_)
        | Stored::Hold(_)
        | Stored::History(_)
        | Stored::Activity(_) => {
            assert!(key.live(), "restore {key:?}: ended row in live load");
        }
    }
    Ok(())
}

fn failed(domain: &mut Domain, failure: crate::RestoreFailure, out: &mut Queue<Request>) {
    let task = match failure.key {
        crate::Key::Live(number) | crate::Key::Stub(number) | crate::Key::Work(number) => Some(number),
        crate::Key::Ledger(_)
        | crate::Key::Writer(_)
        | crate::Key::Pool(_)
        | crate::Key::PersonProposal(_)
        | crate::Key::PlacedHold(_) => None,
        crate::Key::Summary(_)
        | crate::Key::Retention { .. }
        | crate::Key::LiveCold(_)
        | crate::Key::Ended(_)
        | crate::Key::ClosedLedger(_)
        | crate::Key::DecidedProposal(_)
        | crate::Key::History { .. }
        | crate::Key::Attempt { .. }
        | crate::Key::Timeline { .. }
        | crate::Key::Hold { .. }
        | crate::Key::Activity { .. }
        | crate::Key::Update { .. }
        | crate::Key::Result { .. }
        | crate::Key::EndedByParty { .. }
        | crate::Key::EndedByProject { .. }
        | crate::Key::EndedWorkByProject { .. }
        | crate::Key::EndedTrackedByProject { .. }
        | crate::Key::EndedDelegate { .. }
        | crate::Key::Delegate { .. } => {
            assert!(failure.key.live(), "fit failures belong to live rows");
            None
        }
    };
    if domain.restore_failure.is_none() {
        domain.restore_failure = Some(failure);
    }
    domain.startup = Startup::Failed;
    out.push(Request::RestoreRefused {
        problem: Problem {
            task,
            why: Refusal::Restore,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        },
    });
}

fn live_link(domain: &Domain, target: u64) -> Result<(), crate::RestoreCause> {
    if record(domain, target).is_none() {
        return Err(crate::RestoreCause::Link { target: crate::Key::Live(target) });
    }
    Ok(())
}

fn retained_link(domain: &Domain, target: u64) -> Result<(), crate::RestoreCause> {
    if record(domain, target).is_none() && !domain.stubs.contains_key(&target) {
        return Err(crate::RestoreCause::Link { target: crate::Key::Stub(target) });
    }
    Ok(())
}

fn links(domain: &Domain, task: &TaskRecord) -> Result<(), crate::RestoreCause> {
    live_link(domain, task.root)?;
    match task.executor() {
        Executor::Agent { charter } => {
            for revision in [Some(task.settings.task), task.settings.run].into_iter().flatten() {
                if domain.charter_models(charter, revision).is_none() {
                    return Err(crate::RestoreCause::Charter { charter, revision });
                }
            }
        }
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => {}
    }
    match task.requester {
        Party::Task(parent) => live_link(domain, parent)?,
        Party::Person(_) | Party::Deployment { .. } => {}
    }
    for target in &task.delegates {
        live_link(domain, *target)?;
    }
    for target in &task.waiting_on {
        live_link(domain, *target)?;
    }
    for target in &task.references {
        retained_link(domain, *target)?;
    }
    // Completed dependencies and retained inputs are store-read identities;
    // only waiting_on consumes a live dependency here (domain/tasks/lifecycle-endings.md, 1).

    if let Some(proposal) = &task.proposal {
        match proposal.state {
            crate::ProposalState::Pending { holder, .. } => match holder {
                crate::ProposalHolder::Task(holder) => live_link(domain, holder)?,
                crate::ProposalHolder::Person(_) | crate::ProposalHolder::Policy { .. } => {}
            },
            crate::ProposalState::Accepted { .. }
            | crate::ProposalState::Rejected { .. }
            | crate::ProposalState::Withdrawn => {}
        }
        proposal_links(domain, &proposal.action)?;
    }
    match task.escalation {
        crate::Escalation::Waiting { holder, .. } => match holder {
            crate::EscalationHolder::Task(holder) => live_link(domain, holder)?,
            crate::EscalationHolder::Person(_) | crate::EscalationHolder::Role { .. } => {}
        },
        crate::Escalation::Unheld { .. } | crate::Escalation::Routing { .. } | crate::Escalation::Rejected { .. } => {}
    }
    Ok(())
}

fn batch_links(domain: &Domain, batch: &[crate::New]) -> Result<(), crate::RestoreCause> {
    for member in batch {
        for targets in [&*member.spec.inputs, &*member.dependencies] {
            for target in targets {
                let mut proposed = false;
                for other in batch {
                    proposed |= other.number == *target;
                }
                if !proposed {
                    retained_link(domain, *target)?;
                }
            }
        }
    }
    Ok(())
}

fn proposal_links(domain: &Domain, action: &crate::ProposalAction) -> Result<(), crate::RestoreCause> {
    match action {
        crate::ProposalAction::Batch(batch) => batch_links(domain, batch)?,
        crate::ProposalAction::Amend { task, .. }
        | crate::ProposalAction::Widen { task, .. }
        | crate::ProposalAction::Release { task }
        | crate::ProposalAction::ReleasePlaced { task, .. } => live_link(domain, *task)?,
        crate::ProposalAction::Settings { .. }
        | crate::ProposalAction::Effect { .. }
        | crate::ProposalAction::ProcedureEffect { .. } => {}
    }
    Ok(())
}

pub(crate) fn check(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    match domain.startup {
        Startup::Checked | Startup::Ready | Startup::Failed => return,
        Startup::Restoring => {}
    }
    for (number, _) in &domain.names {
        if let Err(cause) = links(domain, record(domain, *number).expect("name indexes task")) {
            return failed(domain, crate::RestoreFailure { key: crate::Key::Live(*number), cause }, out);
        }
    }
    for (number, row) in &domain.person_proposals {
        let key = crate::Key::PersonProposal(*number);
        let linked = match &row.action {
            crate::PersonAction::Batch(batch) => batch_links(domain, batch),
            crate::PersonAction::Amend { task, .. } => live_link(domain, *task),
            crate::PersonAction::Settings { .. } => Ok(()),
        };
        if let Err(cause) = linked {
            return failed(domain, crate::RestoreFailure { key, cause }, out);
        }
    }
    if let Err(failure) = crate::placed::link(domain) {
        return failed(domain, failure, out);
    }
    if let Err(failure) = crate::writers::link(domain) {
        return failed(domain, failure, out);
    }
    if let Err(failure) = crate::funders::link(domain) {
        return failed(domain, failure, out);
    }
    if let Err(failure) = crate::placed::fits(domain, &env.limits) {
        return failed(domain, failure, out);
    }
    if let Err(failure) = crate::funders::restore_fits(domain) {
        return failed(domain, failure, out);
    }
    let mut bindings = List::with_capacity(domain.names.len());
    for (&number, _) in &domain.names {
        let task = record(domain, number).expect("name indexes task");
        let checked = match linked_fit(domain, &env.limits, task) {
            Ok(()) => fit::choice(domain, task),
            Err(cause) => Err(cause),
        };
        match checked {
            Ok(Some(names)) => bindings.push((number, names)).expect("one binding per live task"),
            Ok(None) => {}
            Err(cause) => return failed(domain, crate::RestoreFailure { key: crate::Key::Live(number), cause }, out),
        }
    }
    for (&root, _) in &domain.works {
        if !crate::recipes::member_lives(domain, root, 0) {
            return failed(
                domain,
                crate::RestoreFailure { key: crate::Key::Work(root), cause: crate::RestoreCause::Accounting },
                out,
            );
        }
    }
    let mut migrated = List::with_capacity(bindings.len());
    for (number, names) in bindings.into_boxed() {
        let task = task_mut(domain, number).expect("linked live task");
        task.record.agent_mut().expect("only agents have choices").effort_names = Some(names);
        migrated.push(number).expect("one save candidate per binding");
    }
    restore_closer_marks(domain);
    crate::waits::restore(domain, env, out);
    for number in migrated.into_boxed() {
        save_migrated(domain, number, out);
    }
    domain.startup = Startup::Checked;
}

/// An older row may lack the marker, but the live requester still names its closer.
fn restore_closer_marks(domain: &mut Domain) {
    for (&parent, &id) in &domain.names {
        let row = &domain.tasks.get(id).expect("name indexes task").record;
        let Some(number) = row.closer else { continue };
        if !row.delegates.contains(&number) {
            continue;
        }
        let Some(id) = domain.names.get(&number) else { continue };
        let task = domain.tasks.get_mut(*id).expect("name indexes closer");
        if task.record.requester == Party::Task(parent) {
            // No save is needed solely for the marker: this link persists until settlement.
            task.record.purpose = crate::TaskPurpose::Closer;
        }
    }
}

fn save_migrated(domain: &mut Domain, number: u64, out: &mut Queue<Request>) {
    let task = task_mut(domain, number).expect("migrated live task");
    let published = task.published.as_mut().expect("restore caches the loaded row");
    if published.effort_names().is_some() {
        return; // A wait repair already saved the bound row.
    }
    published.agent_mut().expect("only agents have choices").effort_names =
        Some(Box::from(task.record.effort_names().expect("migration installed the binding")));
    // Binding does not change the task's revision or last-change clock.
    out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
}

fn linked_fit(domain: &Domain, limits: &Limits, task: &TaskRecord) -> Result<(), crate::RestoreCause> {
    if !crate::room::valid(domain, task) || !crate::recipes::linked(domain, limits, task) {
        return Err(crate::RestoreCause::Accounting);
    }
    if crate::batch::matches_job(task.executor()) {
        let parent = match task.requester {
            Party::Task(number) => record(domain, number),
            Party::Person(_) | Party::Deployment { .. } => None,
        };
        if !crate::batch::job_creator(parent) {
            return Err(crate::RestoreCause::Accounting);
        }
    }
    let mut tasks = 0_u64;
    let mut goals = 0_u64;
    for (other, _) in &domain.names {
        let other = record(domain, *other).expect("name indexes task");
        if other.project == task.project {
            tasks = tasks.checked_add(1).ok_or(crate::RestoreCause::Accounting)?;
            goals = goals.checked_add(u64::from(other.tracked.is_some())).ok_or(crate::RestoreCause::Accounting)?;
        }
    }
    fit::bound(crate::RestoreBound::ProjectTasks, tasks, u64::from(limits.project_tasks))?;
    fit::bound(crate::RestoreBound::ProjectGoals, goals, u64::from(limits.project_goals))?;
    fit::linked_inbox(domain, limits, task)
}

pub(crate) fn restored(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    match domain.startup {
        Startup::Ready | Startup::Failed => return,
        Startup::Restoring | Startup::Checked => {}
    }
    assert!(domain.startup == Startup::Checked, "restored completion before link");
    domain.startup = Startup::Ready;
    crate::holds::restore(domain, env);
    crate::subscriptions::restore(domain, env);
    crate::wake::restore(domain, env);
    let numbers = snapshot(domain, env.limits.tasks);
    for number in numbers.into_boxed() {
        crate::questions::holdings::escalation::recheck(domain, number, env.wall);
        crate::grace::schedule(domain, env, number);
        crate::cadence::arm(domain, env, number);
        crate::questions::holdings::pace::published(domain, number);
        let row = record(domain, number).expect("restored name exists");
        if crate::person::restore_clock(row) {
            out.push(Request::PersonStallRestored { task: number });
        }
        let phase = row.phase.clone();
        match phase {
            Phase::Active(Active::Due | Active::Preparing) => {
                let next = crate::run::ends::for_record(row).amended(row.executor(), Phase::Active(Active::Due));
                let row = &mut task_mut(domain, number).expect("restored name exists").record;
                let changed = row.phase != next;
                row.phase = next;
                let due = row.phase == Phase::Active(Active::Due);
                let person = match row.executor() {
                    Executor::Person(_) => true,
                    Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => false,
                };
                if changed || row.suspension().is_some() || (person && row.person_wait().is_none()) {
                    publish(domain, env, number, out);
                } else if person {
                    schedule_alarm(domain, env, number);
                }
                if due {
                    activate(domain, number, out);
                }
            }
            Phase::Active(Active::Claimed { attempt } | Active::Running { attempt }) => {
                out.push(Request::Adopt {
                    task: number,
                    attempt,
                    kept: record(domain, number).expect("restored live task").turn(),
                });
            }
            Phase::Active(Active::Idle) => {
                let forced = crate::wake::first_forced(row);
                publish(domain, env, number, out);
                if let Some(word) = forced {
                    crate::wake::after_message(domain, env, number, None, word, out);
                }
                // Judge the idle task's closer again, without a run between (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
                crate::closer::ask(domain, number, out);
            }
            Phase::Active(Active::BackingOff { .. }) => publish(domain, env, number, out),
            Phase::Closing(closing) => match closing.stage {
                Stage::Run { attempt } => {
                    out.push(Request::Adopt {
                        task: number,
                        attempt,
                        kept: record(domain, number).expect("restored live task").turn(),
                    });
                    out.push(Request::Stop { task: number, attempt });
                }
                Stage::Effects => out.push(Request::Close { task: number, ending: closing.ending }),
                Stage::Releases => out.push(Request::Release { task: number, ending: closing.ending }),
                Stage::Delegates | Stage::Settled => {}
            },
            Phase::Held { was, .. } => match was {
                Was::Active(Active::Claimed { attempt } | Active::Running { attempt })
                | Was::Closing(Closing { stage: Stage::Run { attempt }, .. }) => {
                    out.push(Request::Adopt {
                        task: number,
                        attempt,
                        kept: record(domain, number).expect("restored live task").turn(),
                    });
                    out.push(Request::Stop { task: number, attempt });
                }
                Was::Closing(Closing { stage: Stage::Effects, ending }) => {
                    out.push(Request::Close { task: number, ending });
                }
                Was::Waiting
                | Was::Active(Active::Idle | Active::Due | Active::Preparing | Active::BackingOff { .. })
                | Was::Closing(Closing { stage: Stage::Delegates | Stage::Releases | Stage::Settled, .. }) => {}
            },
            Phase::Waiting | Phase::Ended(_) => {}
        }
    }
}

/// Bounded durable amendment payload shared by both proposal origins.
pub(crate) fn valid_amendment(limits: &Limits, amendment: &crate::Amendment) -> bool {
    amendment.name.is_none()
        && (match amendment.addressed {
            Some(change) => crate::control::valid_address(change.address),
            None => true,
        })
        && match &amendment.instructions {
            Some(instructions) => instructions.len() <= skein_lib::length::usize_of(limits.message_bytes),
            None => true,
        }
        && amendment.reason.len() <= skein_lib::length::usize_of(limits.message_bytes)
        && match &amendment.spec {
            Some(spec) => crate::batch::valid_spec(limits, spec) && spec.inputs.is_empty(),
            None => true,
        }
        && match &amendment.authority {
            Some(authority) => crate::batch::valid_authority(limits, authority),
            None => true,
        }
        && match &amendment.dependencies {
            Some(dependencies) => dependencies.len() <= skein_lib::length::usize_of(limits.dependencies),
            None => true,
        }
        && match &amendment.wake {
            Some(wake) => crate::wake::valid(wake),
            None => true,
        }
}
