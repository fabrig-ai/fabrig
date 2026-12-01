//! The root's assignment and answer parts beside the engine's hosts' port
//! (temper/docs/design/domain/root-translation.md, 2; jig/docs/design/domain/engine/vocabulary.md, 2.7).
use crate::boundary::{Link, Parts, Work};
use crate::domain::Domain;
use crate::route::forge_route::job_history;
use alloc::boxed::Box;
use jig_domain_contract::Connector;
use jig_domain_core as core;
use jig_domain_core::engine::host as port;
use jig_domain_core_vocabulary::tasks;
use jig_domain_host as host;
use skein_lib::Token;
use temper_engine_domain_forge as forge;
pub(crate) use temper_engine_domain_translate::CHANGE_RESULT_ENVELOPE_BYTES;
use temper_engine_domain_translate::message;
pub use temper_engine_domain_translate::{inbox_sender, inbox_words};

/// A worker's answer part, inert until the fleet hands the answer on.
#[derive(Hash, Debug)]
pub(crate) struct AnswerPart {
    copy: Option<Box<forge::CopyWork>>,
    documents: Option<Box<forge::CopyLanding>>,
    pushed: Box<[forge::Pushed]>,
    preparation: Option<crate::Preparation>,
    diagnostic: Option<Diagnostic>,
    job: Option<job_history::Answer>,
}

#[derive(Hash, Debug)]
enum Diagnostic {
    RunFailed(crate::RunDiagnostic),
    RunRefused(crate::RunRefusalDiagnostic),
    Job { kind: Option<u32>, ending: crate::JobDiagnosticEnding },
}

/// Facts the engine gives with a claim or restores with its proof.
#[derive(Hash, Debug)]
pub(crate) struct Run {
    pub attempt: u64,
    pub channel: Option<Token>,
    pub project: u32,
    pub requester: tasks::Party,
    pub executor: tasks::Executor,
    pub contract: tasks::Contract,
}

#[derive(Hash, Debug)]
pub(crate) struct Worker {
    pub position: u32,
    pub reply_bound: Option<u32>,
}

pub(crate) fn keep_run(domain: &mut Domain, task: u64, run: Run) {
    drop(domain.claimed_runs.insert(task, run).expect("one proof per live task"));
}

pub(crate) fn drop_run(domain: &mut Domain, task: u64, attempt: u64) {
    if domain.claimed_run(task, attempt).is_some() {
        drop(domain.claimed_runs.remove(&task));
    }
}

impl Domain {
    /// The unique resource pushed under the answer's writer claim.
    #[must_use]
    pub fn change_resource(&self, task: u64, attempt: u64, parts: &Parts) -> Option<(u16, u16, u64)> {
        let tasks::Contract::Change { connector, kind, .. } = self.claimed_run(task, attempt)?.contract else {
            return None;
        };
        let heads = self.forge.reported_heads(&self.limits.forge, task, attempt, &parts.pushed);
        (connector == self.config.forge_connector).then_some((connector, kind, settled_resource(&heads)?))
    }

    /// Read the application's typed parts and default review end at arrival.
    /// A successful run's result codec supplies its end beside these readings.
    #[must_use]
    pub fn decode_answer(&self, run: Token, attempt: Token, answer: port::Answer, parts: Parts) -> Link {
        let invalid = !parts.within(self.limits.tasks.saved_resources, self.limits.forge.resources_per_task);
        let parts = if invalid { Parts::none() } else { parts };
        let (saved, invalid_saved) = match &parts.saved {
            Some(tags) => match crate::route::forge_route::saved_resources(self.config.forge_connector, tags) {
                Some(resources) => (Some(resources), false),
                None => (None, true),
            },
            None => (None, false),
        };
        let end = if invalid { None } else { fail_review(self, run.raw(), attempt.raw(), &answer) };
        Link::Ended {
            ended: Box::new(port::Ended { run, attempt, answer, end, saved, invalid_saved, invalid, part: None }),
            parts,
        }
    }
}

pub(crate) fn settled_resource(heads: &[(forge::Name, skein_forge::api::Commit, bool)]) -> Option<u64> {
    let [(name, _, _)] = heads else { return None };
    Some(u64::from(name.repository))
}

pub(crate) fn receive(domain: &mut Domain, channel: Token, link: Link) -> core::Event {
    let up = match link {
        Link::Mismatch => port::In::Mismatch,
        Link::Hello { worker, hello } => port::In::Hello { worker, hello },
        Link::Lost => {
            let _retired = domain.worker_admissions.remove(&channel);
            port::In::Lost
        }
        Link::Up { up, .. } => port::In::Up(up),
        Link::Decoded(input) => input,
        Link::Ended { mut ended, parts } => {
            let part = domain.fresh_part();
            let (task, attempt) = (ended.run.raw(), ended.attempt.raw());
            let diagnostic = diagnostic(domain, task, attempt, &ended.answer);
            let job = job_history::answer(task, attempt, &ended.answer);
            let Parts { copy, documents, pushed, preparation, .. } = parts;
            domain
                .answer_parts
                .insert(part, AnswerPart { copy, documents, pushed, preparation, diagnostic, job })
                .expect("one part per answer");
            ended.part = Some((Connector(domain.config.forge_connector), part));
            port::In::Ended(ended)
        }
    };
    core::Event::Host(port::Channel(channel), up)
}

pub(crate) fn now(domain: &mut Domain, env: &skein_lib::Env<crate::Limits>, channel: port::Channel, down: port::Down) {
    match down {
        // A call waiting at the watermark may reach the engine only after
        // its run's terminal. The worker no longer expects a reply then.
        port::Down::Relayed { source: port::RelaySource::Unowned, .. } => {}
        down @ (port::Down::Link(..)
        | port::Down::Assign(_)
        | port::Down::AssignJob(_)
        | port::Down::Message { .. }
        | port::Down::Relayed { .. }
        | port::Down::TurnBusy { .. }
        | port::Down::PartBusy { .. }
        | port::Down::Refuse { .. }) => {
            let delivery = delivery(domain, env, channel, down);
            assert!(
                crate::domain::now(domain, crate::boundary::delivery_output(delivery)),
                "host delivery door reserved"
            );
        }
    }
}

fn diagnostic(domain: &Domain, task: u64, attempt: u64, answer: &port::Answer) -> Option<Diagnostic> {
    match answer {
        port::Answer::Run(answer) => match &answer.ending {
            host::Ending::Failed { failure, detail, .. } => Some(Diagnostic::RunFailed(crate::RunDiagnostic {
                task,
                run: task,
                attempt,
                failure: *failure,
                detail: detail.clone(),
            })),
            host::Ending::Refused(reason) => Some(Diagnostic::RunRefused(crate::RunRefusalDiagnostic {
                task,
                run: task,
                attempt,
                reason: reason.clone(),
            })),
            host::Ending::Ended { .. } | host::Ending::Parked { .. } => None,
        },
        port::Answer::Job(ending) => {
            let ending = match ending.as_ref() {
                host::JobEnding::Failed { failure, detail, .. } => {
                    crate::JobDiagnosticEnding::Failed { failure: *failure, detail: detail.clone() }
                }
                host::JobEnding::Refused(reason) => crate::JobDiagnosticEnding::Refused(reason.clone()),
                host::JobEnding::Finished { .. } => return None,
            };
            Some(Diagnostic::Job { kind: job_kind(domain, task, attempt), ending })
        }
    }
}

fn job_kind(domain: &Domain, task: u64, attempt: u64) -> Option<u32> {
    let tasks::Executor::Job { kind } = domain.claimed_run(task, attempt)?.executor else { return None };
    Some(kind)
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
fn fail_review(domain: &Domain, task: u64, attempt: u64, answer: &port::Answer) -> Option<tasks::End> {
    let port::Answer::Run(answer) = answer else { return None };
    let host::Ending::Failed { failure: host::Failure::Run(failure), model, .. } = &answer.ending else { return None };
    if !current_review(domain, task, attempt) {
        return None;
    }
    if *failure == host::RunFailure::Model
        && let Some(model) = model
        && model.outage()
    {
        return None;
    }
    Some(tasks::End::Finished {
        result: tasks::TaskResult::Failure { reason: review_failure(failure)?.into() },
        cancel_delegates: false,
    })
}

fn current_review(domain: &Domain, task: u64, attempt: u64) -> bool {
    let Some(task_row) = domain.claimed_run(task, attempt) else { return false };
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
    env: &skein_lib::Env<crate::Limits>,
    port::Channel(channel): port::Channel,
    down: port::Down,
) -> crate::Delivery {
    match down {
        port::Down::Assign(value) => {
            let assignment = assignment(domain, *value);
            if let Some(run) = domain.claimed_runs.get_mut(&assignment.task)
                && run.attempt == assignment.attempt
            {
                run.channel = Some(channel);
            }
            crate::route::forge_route::subscribe_documents(domain, env, &assignment);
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
        port::Down::Relayed { run, attempt, call, answer, .. } => relayed(domain, channel, run, attempt, call, answer),
        port::Down::Link(down, admission) => {
            if let Some(admission) = admission {
                let worker = Worker { position: admission.worker, reply_bound: admission.reply_bound };
                assert!(
                    domain.worker_admissions.insert(channel, worker).expect("worker admission room").is_none(),
                    "each channel is admitted once"
                );
            }
            crate::Delivery::Link { channel, down }
        }
        port::Down::TurnBusy { run, attempt, turn } => {
            crate::Delivery::TurnBusy { channel, task: run.raw(), attempt: attempt.raw(), turn }
        }
        port::Down::PartBusy { run, attempt, part } => {
            crate::Delivery::PartBusy { channel, task: run.raw(), attempt: attempt.raw(), part }
        }
        port::Down::Refuse { hello } => crate::Delivery::Refuse { channel, hello },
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

pub(crate) fn forget(domain: &mut Domain, part: Token) {
    drop(domain.answer_parts.remove(&part).expect("the fleet returns each answer part once"));
}

pub(crate) fn left(
    domain: &mut Domain,
    env: &skein_lib::Env<crate::Limits>,
    task: u64,
    attempt: u64,
    part: Token,
) -> Option<job_history::Answer> {
    let AnswerPart { copy, documents, pushed, preparation, diagnostic, job } =
        domain.answer_parts.remove(&part).expect("the fleet returns each answer part once");
    forget_job_workspace(domain, task, attempt);
    match diagnostic {
        Some(Diagnostic::RunFailed(row)) => domain.run_diagnostics.failed.push(row),
        Some(Diagnostic::RunRefused(row)) => domain.run_diagnostics.refused.push(row),
        Some(Diagnostic::Job { kind, ending }) => {
            if let Some(kind) = kind.or(job_kind(domain, task, attempt)) {
                domain.run_diagnostics.jobs.push(crate::JobDiagnostic { task, run: task, attempt, kind, ending });
            }
        }
        None => {}
    }
    if let Some(outcome) = documents
        && let Some(name) = crate::route::forge_route::push_admission::documents_destination(domain, task, attempt)
    {
        if let forge::CopyLanding::Explained(_) | forge::CopyLanding::Moved | forge::CopyLanding::Failed =
            outcome.as_ref()
        {
            // Reuse the copy's kept-news slot; a goal needs it only once a save fails.
            crate::route::forge_route::subscribe_copy(domain, env, task);
        }
        let event = forge::Event::DocumentsAnswered { name, task, attempt, outcome: *outcome };
        domain.work.push(Work::DocumentsAnswered(Box::new(event)));
    }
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
    job
}

pub(crate) fn assignment(domain: &mut Domain, assignment: core::Assignment) -> crate::Assignment {
    let parts = domain.assignment_parts.remove(&assignment.task).expect("prepared temper assignment parts");
    crate::Assignment {
        check_timeout: parts.check_timeout,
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
