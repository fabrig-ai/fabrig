//! Worker answers and assignments at the engine's typed boundary (temper/docs/design/domain/root-translation.md, 2).
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::host as port;
use jig_domain_core_vocabulary::tasks;
use jig_domain_link as host;
use skein_lib::{List, Map, Queue, Token};
use temper_engine_domain_boundary::{
    Assignment, BriefSection, JobDiagnostic, JobDiagnosticEnding, Link, Parts, Preparation, RunDiagnostic,
    RunRefusalDiagnostic,
};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_store::{CallAnswer, CallKey, CallRecord};
use temper_engine_domain_translate::{calls::named_call, job_history, review, saved_resources};

/// A worker's answer part, inert until the fleet hands the answer on.
#[derive(Hash, Debug)]
pub struct AnswerPart {
    evidence: Evidence,
    diagnostic: Option<Diagnostic>,
}

#[derive(Hash, Debug)]
pub struct Evidence {
    pub copy: Option<Box<forge::CopyWork>>,
    pub documents: Option<Box<forge::CopyLanding>>,
    pub pushed: Box<[forge::Pushed]>,
    pub preparation: Option<Preparation>,
    pub job: Option<job_history::Answer>,
}

#[derive(Hash, Debug)]
enum Diagnostic {
    RunFailed(RunDiagnostic),
    RunRefused(RunRefusalDiagnostic),
    Job { kind: Option<u32>, ending: JobDiagnosticEnding },
}

impl AnswerPart {
    #[must_use]
    pub fn stage(
        task: u64,
        attempt: u64,
        executor: Option<tasks::Executor>,
        answer: &port::Answer,
        parts: Parts,
    ) -> Self {
        let diagnostic = diagnostic(task, attempt, executor, answer);
        let job = job_history::answer(task, attempt, answer);
        let Parts { copy, documents, pushed, preparation, .. } = parts;
        Self { evidence: Evidence { copy, documents, pushed, preparation, job }, diagnostic }
    }

    pub fn accept(
        self,
        to: &mut RunDiagnostics,
        task: u64,
        attempt: u64,
        executor: Option<tasks::Executor>,
    ) -> Evidence {
        match self.diagnostic {
            Some(Diagnostic::RunFailed(row)) => to.failed.push(row),
            Some(Diagnostic::RunRefused(row)) => to.refused.push(row),
            Some(Diagnostic::Job { kind, ending }) => {
                if let Some(kind) = kind.or(job_kind(executor)) {
                    to.jobs.push(JobDiagnostic { task, run: task, attempt, kind, ending });
                }
            }
            None => {}
        }
        self.evidence
    }
}

/// Volatile operator queues (temper/docs/design/domain/worker/hosted-runs.md, 1.3).
#[derive(Hash, Debug)]
pub struct RunDiagnostics {
    /// Accepted failed answers awaiting the operator sink.
    pub failed: Queue<RunDiagnostic>,
    pub jobs: Queue<JobDiagnostic>,
    /// Accepted refused assignments awaiting the operator sink.
    pub refused: Queue<RunRefusalDiagnostic>,
}

impl Default for RunDiagnostics {
    fn default() -> Self {
        Self { failed: Queue::uncapped(), refused: Queue::uncapped(), jobs: Queue::uncapped() }
    }
}

fn diagnostic(task: u64, attempt: u64, executor: Option<tasks::Executor>, answer: &port::Answer) -> Option<Diagnostic> {
    match answer {
        port::Answer::Run(answer) => match &answer.ending {
            host::Ending::Failed { failure, detail, .. } => Some(Diagnostic::RunFailed(RunDiagnostic {
                task,
                run: task,
                attempt,
                failure: *failure,
                detail: detail.clone(),
            })),
            host::Ending::Refused(reason) => {
                Some(Diagnostic::RunRefused(RunRefusalDiagnostic { task, run: task, attempt, reason: reason.clone() }))
            }
            host::Ending::Ended { .. } | host::Ending::Parked { .. } => None,
        },
        port::Answer::Job(ending) => {
            let ending = match ending.as_ref() {
                host::JobEnding::Failed { failure, detail, .. } => {
                    JobDiagnosticEnding::Failed { failure: *failure, detail: detail.clone() }
                }
                host::JobEnding::Refused(reason) => JobDiagnosticEnding::Refused(reason.clone()),
                host::JobEnding::Finished { .. } => return None,
            };
            Some(Diagnostic::Job { kind: job_kind(executor), ending })
        }
    }
}

fn job_kind(executor: Option<tasks::Executor>) -> Option<u32> {
    let Some(tasks::Executor::Job { kind }) = executor else { return None };
    Some(kind)
}

/// Read the application's typed parts and default review end at arrival.
/// A successful run's result codec supplies its end beside these readings.
#[must_use]
pub fn decode_answer(
    forge: &forge::Domain,
    limits: &Limits,
    connector: u16,
    requester: Option<tasks::Party>,
    (run, attempt): (Token, Token),
    mut answer: port::Answer,
    parts: Parts,
) -> Link {
    let stopped = match &mut answer {
        port::Answer::Run(answer) => {
            match tasks::RunStop::new(answer.bound.take(), ::core::mem::replace(&mut answer.cut, Box::new([]))) {
                Some(stopped) => stopped,
                None => tasks::RunStop::empty(),
            }
        }
        port::Answer::Job(_) => tasks::RunStop::empty(),
    };
    let invalid = !parts.within(limits.tasks.saved_resources, limits.forge.resources_per_task);
    let parts = if invalid { Parts::none() } else { parts };
    let (saved, invalid_saved) = match &parts.saved {
        Some(tags) => match saved_resources(connector, tags) {
            Some(resources) => (Some(resources), false),
            None => (None, true),
        },
        None => (None, false),
    };
    let end = if invalid { None } else { fail_review(forge, requester, run.raw(), &answer) };
    Link::Ended {
        ended: Box::new(port::Ended { run, attempt, answer, end, saved, invalid_saved, invalid, part: None, stopped }),
        parts,
    }
}
// A run that cannot judge supplies no verdict (temper/docs/design/domain/forge/change/gates.md, 1).
fn fail_review(
    forge: &forge::Domain,
    requester: Option<tasks::Party>,
    task: u64,
    answer: &port::Answer,
) -> Option<tasks::End> {
    let port::Answer::Run(answer) = answer else { return None };
    let host::Ending::Failed { failure: host::Failure::Run(failure), model, .. } = &answer.ending else { return None };
    if !current_review(forge, requester, task) {
        return None;
    }
    review::failed_end(failure, model.as_ref())
}

#[must_use]
pub fn current_review(forge: &forge::Domain, requester: Option<tasks::Party>, task: u64) -> bool {
    let Some(tasks::Party::Task(parent)) = requester else { return false };
    let Some(row) = forge.change(parent) else { return false };
    review::is_current(row, task)
}

#[must_use]
pub fn settled_resource(heads: &[(forge::Name, skein_forge::api::Commit, bool)]) -> Option<u64> {
    let [(name, _, _)] = heads else { return None };
    Some(u64::from(name.repository))
}

/// Temper's connector parts beside the link's prepared assignment
/// (temper/docs/design/domain/root-translation.md, 2.1).
#[derive(Hash, Debug)]
pub struct AssignmentParts {
    pub requester: tasks::Party,
    pub in_work: bool,
    pub confined: bool,
    pub sections: Box<[BriefSection]>,
    pub saved: Box<[u64]>,
    pub workstream: u64,
    pub workspace: temper_engine_domain_boundary::ForgeWorkspace,
    pub answered: Box<[CallRecord]>,
    pub transcript_bytes: u64,
}

#[must_use]
pub fn assignment(assignment: core::Assignment, parts: AssignmentParts) -> Assignment {
    Assignment {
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
        requester: parts.requester,
        in_work: parts.in_work,
        sections: parts.sections,
        messages: assignment.messages,
        saved: parts.saved,
        workstream: parts.workstream,
        workspace: parts.workspace,
        confined: parts.confined,
        transcript: assignment.transcript,
        answered: parts.answered,
        parts: assignment.parts,
        settled: assignment.answered,
        grants: assignment.grants,
    }
}

#[must_use]
pub fn job_assignment(job: port::Job) -> host::JobAssignment {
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

#[must_use]
pub fn call_records(
    forge: &forge::Domain,
    capacity: u32,
    settled: &[core::Settled],
    settled_parts: Box<[(CallKey, core::CallPart)]>,
    unrendered: Box<[(CallKey, core::CallPart)]>,
) -> Box<[CallRecord]> {
    // Opaque answers stay in settlement order on the core assignment. Temper's
    // call records instead travel in key order, regardless of rendering.
    let mut by_key = Map::with_capacity(capacity);
    assert_eq!(settled.len(), settled_parts.len(), "one typed part per settled answer");
    for (core::Settled { key, call }, (part_key, part)) in settled.iter().zip(settled_parts) {
        assert_eq!(*key, part_key, "settled part names the assignment's answer");
        let answer = effect_answer(forge, *key, &part);
        let record = CallRecord { key: *key, answer, settled: Some(call.clone()) };
        assert!(by_key.insert(*key, record) == Ok(None), "one retained answer per call key");
    }
    for (key, part) in unrendered {
        let answer = effect_answer(forge, key, &part);
        let record = CallRecord { key, answer, settled: None };
        assert!(by_key.insert(key, record) == Ok(None), "unrendered calls have no settled answer");
    }
    let mut records = List::with_capacity(by_key.len());
    for _ in 0..by_key.len() {
        let (&key, _) = by_key.first().expect("one key per call record");
        let record = by_key.remove(&key).expect("the first key belongs to the map");
        records.push(record).expect("one record per retained key");
    }
    records.into_boxed()
}

/// Assemble connector evidence without replacing the core's status decision.
#[must_use]
pub fn effect_answer(forge: &forge::Domain, key: CallKey, part: &jig_domain_core::CallPart) -> CallAnswer {
    // The question's core part records the message; its complementary payload is the call's reply.
    if let Some(forge::CallPayload::Decided { took, reach, feedback }) = forge.named_answer(named_call(key)) {
        return CallAnswer::Decided { took, reach, feedback };
    }
    super::effects::effect_answer(forge, key, part)
}

#[cfg(test)]
mod tests {
    use super::settled_resource;
    use alloc::boxed::Box;
    use skein_forge::api::Commit;
    use temper_engine_domain_forge::{Name, What};

    fn settled_head(repository: u32) -> (Name, Commit, bool) {
        (
            Name { forge: 1, repository, what: What::Branch(Box::new([b"temper/change".as_slice().into()])) },
            [7; 32],
            true,
        )
    }

    #[test]
    fn no_settled_head_leaves_the_change_resource_missing() {
        assert_eq!(settled_resource(&[]), None);
    }

    #[test]
    fn one_settled_head_names_the_change_resource() {
        assert_eq!(settled_resource(&[settled_head(42)]), Some(42));
    }

    #[test]
    fn more_than_one_settled_head_is_refused_as_ambiguous() {
        assert_eq!(settled_resource(&[settled_head(42), settled_head(73)]), None);
    }
}
