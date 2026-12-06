//! Route a job's durable claim and inbox transitions (domain/landing-history.md, 2.2, 3.2).
use super::{Domain, tasks};
use temper_engine_domain_procedures::job_history;
use temper_engine_domain_translate::job_history::Answer;

pub(crate) fn claimed(domain: &mut Domain, task: u64, attempt: u64, requester: tasks::Party, kind: u32) {
    job_history::claimed(&domain.forge, &mut domain.work, task, attempt, requester, kind);
}

pub(crate) fn saved(domain: &mut Domain, record: &jig_domain_core::Record, answer: Option<Answer>) {
    if let jig_domain_core::Record::Tasks(tasks::Stored::Attempt(row)) = record
        && row.ended.is_some()
        && let Some(child) = domain.claimed_run(row.task, row.attempt)
    {
        let (requester, executor) = (child.requester, child.executor);
        job_history::attempt_ended(&domain.forge, &mut domain.work, row, answer, requester, executor);
    }
    job_history::saved(&domain.forge, &mut domain.work, record, answer);
}
