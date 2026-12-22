//! The root's assignment and answer parts beside the engine's hosts' port.
use crate::boundary::{Link, Parts, Work};
use crate::domain::Domain;
use alloc::boxed::Box;
use jig_domain_contract::Connector;
use jig_domain_core as core;
use jig_domain_core::engine::host as port;
use jig_domain_core_vocabulary::tasks;
use jig_domain_host as host;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Queue, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_procedures::worker_link;
use temper_engine_domain_translate::job_history;
pub use temper_engine_domain_translate::{inbox_sender, inbox_words, inbox_words_bounded};
pub(crate) use worker_link::AnswerPart;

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

/// Application facts wait for the fleet's admission of this channel.
#[derive(Hash, Debug)]
pub(crate) struct WarmHello {
    covers_kind: bool,
    bases: Box<[(Repository, Commit)]>,
}

pub(crate) fn keep_run(domain: &mut Domain, task: u64, run: Run) {
    drop(domain.claimed_runs.insert(task, run).expect("one proof per live task"));
}

pub(crate) fn drop_run(domain: &mut Domain, task: u64, attempt: u64) {
    drop(domain.reported_checks.remove(&(task, attempt)));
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
        (connector == self.config.forge_connector).then_some((connector, kind, worker_link::settled_resource(&heads)?))
    }

    /// Read the application's typed parts and default review end at arrival.
    /// A successful run's result codec supplies its end beside these readings.
    #[must_use]
    pub fn decode_answer(&self, run: Token, attempt: Token, answer: port::Answer, parts: Parts) -> Link {
        let requester = attempt_requester(self, run.raw(), attempt.raw());
        worker_link::decode_answer(
            &self.forge,
            &self.limits,
            self.config.forge_connector,
            requester,
            (run, attempt),
            answer,
            parts,
        )
    }
}

fn attempt_requester(domain: &Domain, task: u64, attempt: u64) -> Option<tasks::Party> {
    if let Some(run) = domain.claimed_run(task, attempt) { Some(run.requester) } else { None }
}

fn attempt_executor(domain: &Domain, task: u64, attempt: u64) -> Option<tasks::Executor> {
    if let Some(run) = domain.claimed_run(task, attempt) { Some(run.executor) } else { None }
}

#[cfg(test)]
fn current_review(domain: &Domain, task: u64, attempt: u64) -> bool {
    worker_link::current_review(&domain.forge, attempt_requester(domain, task, attempt), task)
}

pub(crate) fn receive(domain: &mut Domain, channel: Token, link: Link) -> core::Event {
    let up = match link {
        Link::Mismatch => port::In::Mismatch,
        Link::Hello { worker, hello } => hello_input(domain, channel, worker, hello, Box::new([])),
        Link::HelloWithBases { worker, hello, bases } => hello_input(domain, channel, worker, hello, bases),
        Link::Lost => {
            domain.worker_hellos.remove(&channel);
            if let Some(worker) = domain.worker_admissions.remove(&channel)
                && domain.worker_channel(worker.position).is_none()
            {
                domain.forge.warm_worker_lost(setting_number(worker.position));
            }
            port::In::Lost
        }
        Link::Up { up: host::LinkUp::Model { run, attempt, call, model }, .. } => {
            port::In::Model { run, attempt, call, model }
        }
        Link::Up { up: host::LinkUp::JobAnswer { run, attempt, answer }, parts }
            if domain.is_warm_job_attempt(run.raw(), attempt.raw()) =>
        {
            let link = domain.decode_answer(run, attempt, port::Answer::Job(Box::new(answer)), parts);
            let Link::Ended { ended, parts } = link else { unreachable!("decoded job answer") };
            ended_input(domain, ended, parts)
        }
        Link::Up { up, .. } => port::In::Up(up),
        Link::Decoded(input) => input,
        Link::Ended { ended, parts } => ended_input(domain, ended, parts),
    };
    core::Event::Host(port::Channel(channel), up)
}

fn hello_input(
    domain: &mut Domain,
    channel: Token,
    worker: u32,
    hello: jig_domain_link::Hello,
    bases: Box<[(Repository, Commit)]>,
) -> port::In {
    if !domain.worker_admissions.contains_key(&channel) && !domain.worker_hellos.contains_key(&channel) {
        let covers_kind = if let Some(bound) = domain.config.warm_kind {
            jig_domain_core_vocabulary::fleet::job_short(&hello.jobs, bound).is_none()
        } else {
            false
        };
        domain.worker_hellos.insert(channel, WarmHello { covers_kind, bases }).expect("one pending hello per channel");
    }
    port::In::Hello { worker, hello }
}

// Jig's Membership looks up a setting by its number minus one, including gaps.
fn setting_number(position: u32) -> u32 {
    position.checked_add(1).expect("admitted worker position")
}

fn admitted(domain: &mut Domain, channel: Token, position: u32) {
    let worker = setting_number(position);
    if let Some(hello) = domain.worker_hellos.remove(&channel)
        && domain.warm_jobs.configured(worker)
    {
        let mut out = Queue::uncapped();
        domain.forge.warm_worker_admitted(worker, hello.covers_kind, &hello.bases, &mut out);
        if !out.is_empty() {
            domain.work.push(Work::ForgeSettings(out));
        }
    }
}

fn ended_input(domain: &mut Domain, mut ended: Box<port::Ended>, parts: Parts) -> port::In {
    let part = domain.fresh_part();
    let (task, attempt) = (ended.run.raw(), ended.attempt.raw());
    let executor = attempt_executor(domain, task, attempt);
    let answer = AnswerPart::stage(task, attempt, executor, &ended.answer, parts);
    domain.answer_parts.insert(part, answer).expect("one part per answer");
    if domain.is_warm_job_attempt(task, attempt)
        && let port::Answer::Job(answer) = &mut ended.answer
    {
        warm_failure::redact(answer);
    }
    ended.part = Some((Connector(domain.config.forge_connector), part));
    port::In::Ended(ended)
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
        | port::Down::ModelGiven(_)
        | port::Down::TurnBusy { .. }
        | port::Down::OutputBusy { .. }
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

/// An answered job attempt's items go, as the link forgets its job at its answer.
fn forget_job_workspace(domain: &mut Domain, task: u64, attempt: u64) {
    if let Some(kept) = domain.job_workspaces.get(&task)
        && kept.attempt == attempt
    {
        drop(domain.job_workspaces.remove(&task));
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
            if assignment.run.ended_by == tasks::EndedBy::Standing {
                domain.work.push(Work::RoleTopics { task: assignment.task, attempt: assignment.attempt });
            }
            crate::route::forge_route::subscribe_documents(domain, env, &assignment);
            crate::route::forge_route::push_admission::keep(
                domain,
                assignment.task,
                assignment.attempt,
                &assignment.workspace,
                assignment.run.policy.resume,
            );
            crate::Delivery::Assigned { channel, assignment: Box::new(assignment) }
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
            let job = worker_link::job_assignment(*job);
            crate::Delivery::AssignedJob { channel, workspace, job }
        }
        port::Down::Message { run, attempt, word } => {
            crate::Delivery::Host(Box::new(crate::HostDelivery::Message { channel, run, attempt, word }))
        }
        port::Down::Relayed { run, attempt, call, answer, .. } => relayed(domain, channel, run, attempt, call, answer),
        port::Down::ModelGiven(given) => crate::Delivery::ModelGiven { channel, given },
        port::Down::Link(down, admission) => {
            if let Some(admission) = admission {
                let worker = Worker { position: admission.worker, reply_bound: admission.reply_bound };
                assert!(
                    domain.worker_admissions.insert(channel, worker).expect("worker admission room").is_none(),
                    "each channel is admitted once"
                );
                admitted(domain, channel, admission.worker);
            }
            crate::Delivery::Link { channel, down }
        }
        port::Down::TurnBusy { run, attempt, turn } => {
            crate::Delivery::TurnBusy { channel, task: run.raw(), attempt: attempt.raw(), turn }
        }
        port::Down::OutputBusy { run, attempt, output } => {
            crate::Delivery::OutputBusy { channel, task: run.raw(), attempt: attempt.raw(), output }
        }
        port::Down::PartBusy { run, attempt, part } => {
            crate::Delivery::PartBusy { channel, task: run.raw(), attempt: attempt.raw(), part }
        }
        port::Down::Refuse { hello } => {
            domain.worker_hellos.remove(&channel);
            crate::Delivery::Refuse { channel, hello }
        }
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
    match answer {
        None => crate::Delivery::Link {
            channel,
            down: host::LinkDown::Relayed { run, attempt, call, answer: host::Relayed::Busy },
        },
        Some(call_value) => crate::Delivery::Host(Box::new(crate::HostDelivery::Answer {
            channel,
            task: run.raw(),
            attempt: attempt.raw(),
            name: call,
            call: call_value,
        })),
    }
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
    let part = domain.answer_parts.remove(&part).expect("the fleet returns each answer part once");
    forget_job_workspace(domain, task, attempt);
    let executor = attempt_executor(domain, task, attempt);
    let worker_link::Evidence { copy, documents, preparation, pushed, job } =
        part.accept(&mut domain.run_diagnostics, task, attempt, executor);
    if let Some(outcome) = documents
        && let Some(name) = crate::route::forge_route::push_admission::documents_destination(domain, task, attempt)
    {
        if let forge::CopyLanding::Explained(_)
        | forge::CopyLanding::Moved
        | forge::CopyLanding::Failed
        | forge::CopyLanding::Refused = outcome.as_ref()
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
        if !work.unhanded.is_empty() || work.unhanded_more != 0 {
            crate::route::forge_route::subscribe_copy(domain, env, task);
        }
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
    let identity =
        jig_protocol_charter::run_identity(&domain.deployment().id, assignment.task, assignment.conversation);
    let model_routes = domain.charter_bindings().context_routes.select(&assignment.run, &assignment.grants);
    worker_link::assignment(assignment, parts, identity, model_routes)
}

#[cfg(test)]
mod tests;
mod warm_failure;
