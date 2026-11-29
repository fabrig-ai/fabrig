//! The root's assignment and answer parts beside the engine's hosts' port
//! (temper/docs/design/domain/root-translation.md, 2; jig/docs/design/domain/engine/vocabulary.md, 2.7).
use crate::boundary::{Link, Parts, Request, Work, WorkerRequest};
use crate::domain::Domain;
use crate::route::forge_route::job_history;
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{In, host as port};
use jig_domain_host as host;
use jig_domain_tasks as tasks;
use skein_lib::Token;
use temper_engine_domain_forge as forge;
pub(crate) use temper_engine_domain_translate::CHANGE_RESULT_ENVELOPE_BYTES;
use temper_engine_domain_translate::message;
pub use temper_engine_domain_translate::{inbox_sender, inbox_words};

/// A fenced answer while the protocol reads its finished outcome.
#[derive(Hash, Debug)]
pub(crate) struct Reading {
    pub(crate) channel: port::Channel,
    pub(crate) payload: Token,
    pub(crate) task: u64,
    pub(crate) attempt: u64,
    pub(crate) parts: Parts,
}

impl Domain {
    /// The unique resource pushed under this fenced answer's authentic writer claim.
    #[must_use]
    pub fn change_resource(&self, read: Token) -> Option<(u16, u16, u64)> {
        let reading = self.result_reads.get(&read)?;
        let Reading { task, attempt, parts, .. } = reading;
        if !self.engine.core().current_proof(*task, *attempt) {
            return None;
        }
        let tasks::Contract::Change { connector, kind, .. } = self.engine.core().tasks.task(*task)?.contract else {
            return None;
        };
        let heads = self.forge.reported_heads(&self.limits.forge, *task, *attempt, &parts.pushed);
        (connector == self.config.forge_connector).then_some((connector, kind, settled_resource(&heads)?))
    }
}

pub(crate) fn settled_resource(heads: &[(forge::Name, skein_forge::api::Commit, bool)]) -> Option<u64> {
    let [(name, _, _)] = heads else { return None };
    Some(u64::from(name.repository))
}

pub(crate) fn receive(domain: &mut Domain, channel: Token, link: Link) -> In {
    let receipt = domain.fresh_part();
    let (up, parts) =
        link.into_host(receipt, domain.limits.tasks.saved_resources, domain.limits.forge.resources_per_task);
    if let Some(parts) = parts {
        domain.answer_parts.insert(receipt, parts).expect("a fresh receipt for each answer");
    }
    In::Host(port::Channel(channel), up)
}

pub(crate) fn now(domain: &mut Domain, channel: port::Channel, down: port::Down) {
    match down {
        port::Down::Answer { payload, receipt, run, attempt, ending, end } => {
            let parts = match receipt {
                Some(receipt) => domain.answer_parts.remove(&receipt).expect("the fenced answer's receipt"),
                None => Parts::none(),
            };
            let reading = Reading { channel, payload, task: run.raw(), attempt: attempt.raw(), parts };
            answer(domain, reading, ending, end);
        }
        port::Down::Dropped { receipt } => {
            drop(domain.answer_parts.remove(&receipt).expect("the discarded answer's receipt"));
        }
        // A call waiting at the watermark may reach the engine only after
        // its run's terminal. The worker no longer expects a reply then.
        port::Down::Relayed { run, attempt, .. } if !domain.worker_fleet().owns_attempt(channel.0, run, attempt) => {}
        down @ (port::Down::Link(_)
        | port::Down::Assign(_)
        | port::Down::AssignJob(_)
        | port::Down::Message { .. }
        | port::Down::Relayed { .. }
        | port::Down::TurnBusy { .. }
        | port::Down::PartBusy { .. }
        | port::Down::Refuse { .. }) => {
            let delivery = delivery(domain, channel, down);
            assert!(
                crate::domain::now(domain, crate::boundary::delivery_output(delivery)),
                "host delivery door reserved"
            );
        }
    }
}

fn answer(domain: &mut Domain, mut reading: Reading, ending: port::Ending, end: Option<tasks::End>) {
    let (task, attempt) = (reading.task, reading.attempt);
    forget_job_workspace(domain, task, attempt);
    diagnostics(domain, task, attempt, &ending);
    if !reading.parts.within(domain.limits.tasks.saved_resources, domain.limits.forge.resources_per_task) {
        reading.parts = Parts::none();
        finish(domain, reading, tasks::End::Failed(tasks::Class::Invalid), job_history::answer(task, attempt, &ending));
        return;
    }
    match end {
        Some(mut end) => {
            if end != tasks::End::Failed(tasks::Class::Invalid) {
                fail_review(domain, task, attempt, &ending, &mut end);
            }
            finish(domain, reading, end, job_history::answer(task, attempt, &ending));
        }
        None => {
            let port::Ending::Run(ending) = ending else { unreachable!("only a finished run needs a result read") };
            let host::Ending::Ended { outcome, .. } = *ending else { unreachable!("finished outcome") };
            let read = domain.fresh_part();
            domain.result_reads.insert(read, reading).expect("one continuation per result read");
            let request = Request::Worker(WorkerRequest::ReadResult { payload: read, outcome });
            assert!(crate::domain::now(domain, request), "result read door reserved");
        }
    }
}

fn diagnostics(domain: &mut Domain, task: u64, attempt: u64, ending: &port::Ending) {
    match ending {
        port::Ending::Run(ending) => {
            match ending.as_ref() {
                host::Ending::Failed { failure, detail, .. } => domain
                    .run_diagnostics
                    .failed
                    .push(crate::RunDiagnostic { task, run: task, attempt, failure: *failure, detail: detail.clone() }),
                host::Ending::Refused(reason) => domain.run_diagnostics.refused.push(crate::RunRefusalDiagnostic {
                    task,
                    run: task,
                    attempt,
                    reason: reason.clone(),
                }),
                host::Ending::Ended { .. } | host::Ending::Parked { .. } => {}
            }
        }
        port::Ending::Job(ending) => {
            let ending = match ending.as_ref() {
                host::JobEnding::Failed { failure, detail, .. } => {
                    Some(crate::JobDiagnosticEnding::Failed { failure: *failure, detail: detail.clone() })
                }
                host::JobEnding::Refused(reason) => Some(crate::JobDiagnosticEnding::Refused(reason.clone())),
                host::JobEnding::Finished { .. } => None,
            };
            if let Some(ending) = ending
                && let Some(tasks::Executor::Job { kind }) = domain.engine.core().tasks.executor(task)
            {
                domain.run_diagnostics.jobs.push(crate::JobDiagnostic { task, run: task, attempt, kind, ending });
            }
        }
    }
}

/// An answered job attempt's items go, as the link forgets its job at its answer.
fn forget_job_workspace(domain: &mut Domain, task: u64, attempt: u64) {
    if let Some(kept) = domain.job_workspaces.get(&task)
        && kept.attempt == attempt
    {
        drop(domain.job_workspaces.remove(&task));
    }
}

// A run that cannot judge supplies no verdict (temper/docs/design/domain/forge/change/gates.md, 1).
fn fail_review(domain: &Domain, task: u64, attempt: u64, ending: &port::Ending, end: &mut tasks::End) {
    let port::Ending::Run(ending) = ending else { return };
    let host::Ending::Failed { failure: host::Failure::Run(failure), model, .. } = ending.as_ref() else { return };
    if !domain.engine.core().current_proof(task, attempt) || !current_review(domain, task) {
        return;
    }
    if *failure == host::RunFailure::Model
        && let Some(model) = model
        && model.outage()
    {
        return;
    }
    let Some(reason) = review_failure(failure) else { return };
    *end =
        tasks::End::Finished { result: tasks::TaskResult::Failure { reason: reason.into() }, cancel_delegates: false };
}

fn current_review(domain: &Domain, task: u64) -> bool {
    let Some(task_row) = domain.engine.core().tasks.task(task) else { return false };
    let tasks::Party::Task(parent) = task_row.requester else { return false };
    let Some(row) = domain.forge.change(parent) else { return false };
    let Some((child, temper_engine_domain_forge_change::Delegate::Gate { number, head })) = row.delegate else {
        return false;
    };
    let expected = if let temper_engine_domain_forge_change::State::Judging { target, .. } = &row.change.state {
        Some(target.prefix)
    } else {
        row.change.last_head
    };
    if child != task
        || expected != Some(head)
        || row.change.state == (temper_engine_domain_forge_change::State::CancellingGates { head })
    {
        return false;
    }
    for gate in &row.change.gates {
        if gate.number == number && gate.kind == temper_engine_domain_forge_change::GateKind::Agent {
            return true;
        }
    }
    false
}

fn review_failure(failure: &host::RunFailure) -> Option<&'static [u8]> {
    match failure {
        host::RunFailure::Model => Some(b"Review model call failed before giving a verdict"),
        host::RunFailure::Policy => Some(b"Review ended without a verdict"),
        host::RunFailure::Budget => Some(b"Review exhausted its run budget without a verdict"),
        host::RunFailure::Exceeded(_) => Some(b"Review exceeded a model call bound without a verdict"),
        host::RunFailure::Untooled
        | host::RunFailure::Transcript
        | host::RunFailure::Cancelled
        | host::RunFailure::Stale
        | host::RunFailure::Limited { .. }
        | host::RunFailure::Refused { .. } => None,
    }
}

/// Translate the engine's deliveries through temper's workspace and tool rendering.
pub(crate) fn delivery(
    domain: &mut Domain,
    port::Channel(channel): port::Channel,
    down: port::Down,
) -> crate::Delivery {
    match down {
        port::Down::Assign(value) => {
            let assignment = assignment(domain, *value);
            crate::route::forge_route::push_admission::keep(
                domain,
                assignment.task,
                assignment.attempt,
                &assignment.workspace,
                assignment.run.policy.resume,
            );
            crate::Delivery::Assigned { channel, assignment }
        }
        port::Down::AssignJob(job) => {
            // A busy offer leaves the workspace for the next host of the same attempt.
            let workspace = match domain.job_workspaces.get_mut(&job.task) {
                Some(kept) => {
                    assert_eq!(kept.attempt, job.attempt, "the offered attempt's job items");
                    kept.offered = true;
                    Some(kept.workspace.clone())
                }
                None => None,
            };
            assert_eq!(workspace.is_some(), job.workspace.is_some(), "prepared job items");
            if let Some(workspace) = &workspace {
                crate::route::forge_route::push_admission::keep(domain, job.task, job.attempt, workspace, false);
            }
            let job = job_assignment(*job);
            crate::Delivery::AssignedJob { channel, workspace, job }
        }
        port::Down::Message { run, attempt, word } => {
            crate::Delivery::Link { channel, down: message(run, attempt, &word) }
        }
        port::Down::Relayed { run, attempt, call, answer } => relayed(domain, channel, run, attempt, call, answer),
        port::Down::Link(down) => crate::Delivery::Link { channel, down },
        port::Down::TurnBusy { run, attempt, turn } => {
            crate::Delivery::TurnBusy { channel, task: run.raw(), attempt: attempt.raw(), turn }
        }
        port::Down::PartBusy { run, attempt, part } => {
            crate::Delivery::PartBusy { channel, task: run.raw(), attempt: attempt.raw(), part }
        }
        port::Down::Refuse { hello } => crate::Delivery::Refuse { channel, hello },
        port::Down::Answer { .. } | port::Down::Dropped { .. } => {
            unreachable!("answer receipts are routed in their decision")
        }
    }
}

fn job_assignment(job: port::Job) -> host::JobAssignment {
    host::JobAssignment {
        run: Token::new(job.task),
        attempt: Token::new(job.attempt),
        kind: job.kind,
        spec: job.spec,
        deadline: job.deadline,
        workspace: if job.workspace.is_some() {
            Some(host::Workspace { workstream: job.workstream, items: Token::new(job.task) })
        } else {
            None
        },
        grants: job.grants,
    }
}

fn relayed(
    domain: &Domain,
    channel: Token,
    run: Token,
    attempt: Token,
    call: Box<[u8]>,
    answer: Option<core::SettledCall>,
) -> crate::Delivery {
    let answer = if domain.settling.active() { None } else { answer };
    let answer = match answer {
        None => host::Relayed::Busy,
        Some(value) => match value.answer {
            core::SettledAnswer::Host { error, body } => host::Relayed::Answer { error, text: body },
            core::SettledAnswer::Delivery { .. } => {
                return crate::Delivery::Host(Box::new(crate::HostDelivery::Answer {
                    channel,
                    task: run.raw(),
                    attempt: attempt.raw(),
                    name: call,
                    call: value,
                }));
            }
        },
    };
    crate::Delivery::Link { channel, down: host::LinkDown::Relayed { run, attempt, call, answer } }
}

pub(crate) fn result_read(domain: &mut Domain, read: Token, end: tasks::End) {
    if let Some(reading) = domain.result_reads.remove(&read) {
        finish(domain, reading, end, None);
    }
}

fn finish(domain: &mut Domain, reading: Reading, end: tasks::End, job: Option<job_history::Answer>) {
    let Reading { channel, payload, task, attempt, parts } = reading;
    let Parts { saved, pushed, preparation, copy } = parts;
    if domain.forge.copy(task).is_some()
        && let Some(work) = copy
    {
        domain.work.push(Work::Forge(forge::Event::CopyAnswered { task, attempt, work }));
    }
    if let Some(crate::Preparation::Conflicted { tag, head }) = &preparation {
        domain.work.push(Work::Forge(temper_engine_domain_forge::Event::StartConflicted {
            child: task,
            tag: *tag,
            head: *head,
        }));
    }
    if let Some(preparation) = preparation
        && domain.facts.try_push(crate::Fact::PreparationFailed { task, attempt, preparation }).is_err()
    {
        domain.facts_lost = domain.facts_lost.saturating_add(1);
    }
    drop(domain.forge_left.insert((task, attempt), pushed));
    let (saved, invalid_saved) = match saved {
        Some(tags) => match crate::route::forge_route::saved_resources(domain.config.forge_connector, &tags) {
            Some(resources) => (Some(resources), false),
            None => (None, true),
        },
        None => (None, false),
    };
    domain.work.push(Work::Engine(In::Host(channel, port::In::Answer { payload, end, saved, invalid_saved }), job));
}

pub(crate) fn assignment(domain: &mut Domain, assignment: core::Assignment) -> crate::Assignment {
    let parts = domain.assignment_parts.remove(&assignment.task).expect("prepared temper assignment parts");
    crate::Assignment {
        check_timeout: crate::route::forge_route::check_timeout(domain, assignment.task),
        task: assignment.task,
        attempt: assignment.attempt,
        conversation: assignment.conversation,
        live: host::LiveAsk {
            text: assignment.live.text,
            reasoning: assignment.live.reasoning,
            input: assignment.live.input,
        },
        charter: assignment.charter,
        run: assignment.run,
        sections: parts.sections,
        messages: assignment.messages,
        saved: parts.saved,
        workstream: parts.workstream,
        workspace: parts.workspace,
        transcript: assignment.transcript,
        answered: parts.answered,
        parts: assignment.parts,
        settled: assignment.answered,
        grants: assignment.grants,
    }
}

#[cfg(test)]
mod tests;
