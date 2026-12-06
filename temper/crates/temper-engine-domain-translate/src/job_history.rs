//! Job answers in the landing history's vocabulary (temper/docs/design/domain/landing-history.md, 2.2).
use jig_domain_core::engine::host as port;
use jig_domain_host as host;
use temper_engine_domain_forge::history::{JobFailure, JobOutcome};

/// The worker's cause joined to the core's accepted attempt end in one step.
#[derive(Clone, Copy, Hash, Debug)]
pub struct Answer {
    task: u64,
    attempt: u64,
    outcome: JobOutcome,
}

#[must_use]
pub fn answer(task: u64, attempt: u64, ending: &port::Answer) -> Option<Answer> {
    let port::Answer::Job(ending) = ending else { return None };
    let host::JobEnding::Failed { failure, .. } = ending.as_ref() else { return None };
    let outcome = match failure {
        host::JobFailure::Unprepared(_) => JobOutcome::Failed { class: JobFailure::Unprepared },
        host::JobFailure::Failed => JobOutcome::Failed { class: JobFailure::Run },
        host::JobFailure::Deadline => JobOutcome::Timeout,
        host::JobFailure::Result => JobOutcome::Failed { class: JobFailure::Result },
        host::JobFailure::Unstarted => JobOutcome::Failed { class: JobFailure::Unstarted },
        host::JobFailure::Undelivered(_) => JobOutcome::Failed { class: JobFailure::Undelivered },
        host::JobFailure::Cancelled(host::Reason::Engine) => JobOutcome::Cancelled,
        host::JobFailure::Cancelled(host::Reason::Contact | host::Reason::Shutdown) => JobOutcome::Lost,
    };
    Some(Answer { task, attempt, outcome })
}

#[must_use]
pub fn answered(answer: Option<Answer>, task: u64, attempt: u64) -> Option<JobOutcome> {
    let answer = answer?;
    (answer.task == task && answer.attempt == attempt).then_some(answer.outcome)
}

/// Whether a completed merge left paths in conflict.
#[must_use]
pub fn has_left(bytes: &[u8]) -> bool {
    let Ok(length) = u32::try_from(bytes.len()) else { return false };
    let limits = skein_json::tokenizer::Limits { depth: 8, string: length, number: 20, chunk: 256, length };
    let Ok(document) =
        skein_json::parse(bytes, &limits, &skein_json::document::Limits { tokens: length, text: length })
    else {
        return false;
    };
    let Some(left) = document.member(0, b"left") else { return false };
    let Some(end) = document.value_end(left) else { return false };
    end.saturating_sub(left) > 2
}

#[cfg(test)]
mod tests {
    use super::has_left;

    #[test]
    fn a_first_pre_merge_member_does_not_hide_left_paths() {
        assert!(has_left(br#"{"pre-merge":"settled no maps","settled":[],"left":["CHANGES.txt"]}"#));
        assert!(!has_left(br#"{"pre-merge":"settled no maps","settled":[],"left":[]}"#));
    }
}
