//! Source ownership checks through the root boundary; provider terminals are
//! whole completions, so a failed retry supplies no captured partial text.

use super::*;
use crate::llm::{CompletionName, Evidence, Failure};

pub(super) fn named(emitted: Box<[Request]>) -> (Token, Prompt, CompletionName) {
    let [Request::Lower(crate::Lower::Complete { owner, name, .. })] = &*emitted else {
        panic!("expected one completion, got {emitted:?}");
    };
    let name = *name;
    let expected_owner = *owner;
    let (owner, prompt) = completing(emitted);
    assert_eq!(owner, expected_owner);
    (owner, prompt, name)
}

fn retry(harness: &mut Harness, owner: Token) -> CompletionName {
    assert!(
        harness
            .step(Event::Below(crate::Below::Failed {
                owner,
                failure: Failure::Unavailable,
                evidence: Evidence::Unknown,
                detail: bytes(b"failed provider"),
                report: crate::llm::Report::none(),
            }))
            .is_empty()
    );
    harness.env.now = harness.domain.next_deadline().expect("transient backoff");
    let (reissued, _, name) = named(harness.fire());
    assert_eq!(reissued, owner, "retries retain their session owner");
    name
}

#[test]
fn no_text_retry_starts_keep_the_owner_sequence_and_number_with_queued_native_facts() {
    let mut harness = Harness::new();
    let (_, owner, _, first) = harness.admit_named(7, charter());
    assert_eq!(first, CompletionName { sequence: 1, retry: 0 });
    assert!(harness.domain.pop_content().is_none(), "a start need not produce text");
    let later = retry(&mut harness, owner);
    assert_eq!(later, CompletionName { sequence: 1, retry: 1 });
    assert!(harness.domain.pop_content().is_none(), "retry start is explicit without text");
    assert!(harness.domain.has_facts(), "native facts remain queued independently of the retry name");
    drop(harness.says(owner, b"retry answer"));
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Text { owner, completion: later, text: bytes(b"retry answer") })
    );
    assert!(harness.domain.has_facts());
}

#[test]
fn queued_text_calls_and_usage_keep_the_ended_completion_after_the_next_retry_starts() {
    let mut harness = Harness::new();
    let (_, owner, _, first) = harness.admit_named(7, charter());
    let invalid = Said::ToolCall {
        id: bytes(b"provider-id"),
        name: bytes(b"unknown"),
        input: bytes(b"{}"),
        call: Decoded::Invalid { problem: Problem::UnknownTool },
        replay: None,
    };
    assert!(
        harness
            .answer(owner, Box::new([Said::Text { text: bytes(b"earlier prefix"), replay: None }, invalid,]))
            .is_empty()
    );
    let (next_owner, _, next) = named(harness.next());
    assert_eq!(next_owner, owner);
    assert_eq!(next, CompletionName { sequence: 2, retry: 0 });
    let retried = retry(&mut harness, owner);
    assert_eq!(retried, CompletionName { sequence: 2, retry: 1 });
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Text { owner, completion: first, text: bytes(b"earlier prefix") })
    );
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Call {
            owner,
            completion: first,
            id: bytes(b"provider-id"),
            name: bytes(b"unknown"),
            input: bytes(b"{}"),
        })
    );
    assert_eq!(harness.domain.pop_content(), Some(crate::Content::Usage { owner, completion: first, usage: USAGE }));
    drop(harness.says(owner, b"different next turn"));
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Text { owner, completion: retried, text: bytes(b"different next turn") })
    );
    assert_eq!(harness.domain.pop_content(), Some(crate::Content::Usage { owner, completion: retried, usage: USAGE }));
    assert!(harness.domain.pop_content().is_none());
    assert_eq!(
        harness.turns.iter().next().expect("the first concrete turn").sequence,
        first.sequence,
        "concrete turn identity is independent of retry"
    );
}

#[test]
fn empty_text_and_a_completion_without_text_retain_their_retry_identity() {
    let completions: [Box<[Said]>; 2] = [Box::new([]), Box::new([Said::Text { text: bytes(b""), replay: None }])];
    for content in completions {
        let has_text = !content.is_empty();
        let mut harness = Harness::new();
        let (_, owner, _, _) = harness.admit_named(7, charter());
        let name = retry(&mut harness, owner);
        drop(harness.step(Event::Below(crate::Below::Completed {
            owner,
            completion: Completion {
                content,
                stop: Stop::EndTurn,
                usage: USAGE,
                served: crate::llm::ServedSpeed::Unreported,
                reasoning_dropped: Box::default(),
                display_replay: Box::default(),
            },
        })));
        if has_text {
            assert_eq!(
                harness.domain.pop_content(),
                Some(crate::Content::Text { owner, completion: name, text: bytes(b"") })
            );
        }
        assert_eq!(harness.domain.pop_content(), Some(crate::Content::Usage { owner, completion: name, usage: USAGE }));
        assert!(harness.domain.pop_content().is_none());
    }
}

#[test]
fn nested_sessions_name_their_own_retries_without_renaming_the_parent_content() {
    let mut harness = Harness::new();
    let (_, main, _, parent) = harness.admit_named(7, charter());
    let (child, _, child_first) = named(harness.answer(main, Box::new([served(b"child", sub_agent(b"Find it."))])));
    assert_ne!(child, main);
    assert_eq!(child_first, CompletionName { sequence: 1, retry: 0 });
    let child_retry = retry(&mut harness, child);
    assert_eq!(child_retry, CompletionName { sequence: 1, retry: 1 });
    drop(harness.says(child, b"child answer"));
    let Some(crate::Content::Call { owner, completion, .. }) = harness.domain.pop_content() else {
        panic!("parent provider call");
    };
    assert_eq!((owner, completion), (main, parent));
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Usage { owner: main, completion: parent, usage: USAGE })
    );
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Text { owner: child, completion: child_retry, text: bytes(b"child answer") })
    );
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Usage { owner: child, completion: child_retry, usage: USAGE })
    );
    assert!(harness.next().is_empty());
    let (owner, _, next_parent) = named(harness.next());
    assert_eq!(owner, main);
    assert_eq!(next_parent, CompletionName { sequence: 2, retry: 0 });
}

#[test]
fn retry_exhaustion_ends_the_run_without_another_start_or_content() {
    let mut harness = Harness::new();
    let (_, owner, _, _) = harness.admit_named(7, charter());
    assert_eq!(retry(&mut harness, owner).retry, LIMITS.session.retries);
    let emitted = harness.step(Event::Below(crate::Below::Failed {
        owner,
        failure: Failure::Unavailable,
        evidence: Evidence::Unknown,
        detail: bytes(b"failed again"),
        report: crate::llm::Report::none(),
    }));
    let [Request::Answer { answer: run::Answer::Failed { .. }, .. }] = &*emitted else {
        panic!("retry exhaustion ends the run, got {emitted:?}");
    };
    assert!(harness.next().is_empty());
    assert!(harness.domain.pop_content().is_none());
}

const HOST_RUN: u64 = 7;
const PROVIDER_DELAY: Duration = Duration::from_millis(6500); // Above ordinary backoff.
const COMPLETION: Option<crate::Operation> = Some(crate::Operation::Completion);

fn rate_limit(harness: &mut Harness, owner: Token, retry_after: Duration) -> Box<[Request]> {
    harness.step(Event::Below(crate::Below::Failed {
        owner,
        failure: Failure::RateLimited { retry_after },
        evidence: Evidence::Response { status: Some(200) },
        detail: Box::default(),
        report: crate::llm::Report::none(),
    }))
}

#[test]
fn a_rate_limit_wait_has_its_own_completion_span() {
    let mut h = Harness::new();
    let (_, owner, _) = h.admit(HOST_RUN, charter());
    assert!(rate_limit(&mut h, owner, PROVIDER_DELAY).is_empty());
    let retry_at = Time::ZERO.saturating_add(PROVIDER_DELAY);
    assert_eq!(h.long_until, Some(retry_at));
    h.env.now = retry_at;
    drop(named(h.fire()));
    assert_eq!(h.long.as_slice(), &[COMPLETION, None, COMPLETION, None, COMPLETION]);
}

#[test]
fn overload_backoff_has_no_long_span() {
    let mut h = Harness::new();
    let (_, owner, _) = h.admit(HOST_RUN, charter());
    let _name = retry(&mut h, owner);
    assert_eq!(h.long.as_slice(), &[COMPLETION, None, COMPLETION]);
}

#[test]
fn cancellation_ends_the_rate_limit_wait_span() {
    let mut h = Harness::new();
    let (run, owner, _) = h.admit(HOST_RUN, charter());
    drop(rate_limit(&mut h, owner, PROVIDER_DELAY));
    drop(h.step(Event::Cancel { run }));
    let emitted = h.next();
    let [Request::Answer { answer: run::Answer::Failed { failure: run::RunFailure::Cancelled, .. }, .. }] = &*emitted
    else {
        panic!("cancelling the wait must not need a provider terminal, got {emitted:?}");
    };
    assert_eq!(h.long.as_slice(), &[COMPLETION, None, COMPLETION, None]);
}

#[test]
fn dropping_all_content_does_not_drop_or_default_the_completion_start_name() {
    let mut harness = Harness::new();
    harness.domain.content = Queue::with_capacity(0);
    let (_, owner, _, first) = harness.admit_named(7, charter());
    assert_eq!(first, CompletionName { sequence: 1, retry: 0 });
    let retry_name = retry(&mut harness, owner);
    assert_eq!(retry_name, CompletionName { sequence: 1, retry: 1 });
    let (next_owner, _, next) = named(harness.says(owner, b"dropped content"));
    assert_eq!(next_owner, owner);
    assert_eq!(next, CompletionName { sequence: 2, retry: 0 });
    assert!(harness.domain.has_facts(), "native facts survive omitted content observations");
    assert!(harness.domain.pop_content().is_none());
    assert!(harness.domain.content_lost() > 0);
}

#[test]
fn a_completion_winning_its_cancel_keeps_the_issued_retry_name() {
    let mut harness = Harness::new();
    let (run, owner, _, _) = harness.admit_named(7, charter());
    let name = retry(&mut harness, owner);
    assert!(harness.step(Event::Cancel { run }).is_empty());
    assert_eq!(&*harness.next(), &[Request::Lower(crate::Lower::Cancel { owner })]);
    let ended = harness.says(owner, b"received after cancel");
    let [Request::Answer { .. }] = &*ended else {
        panic!("the cancelled run ends after the provider terminal, got {ended:?}");
    };
    assert_eq!(
        harness.domain.pop_content(),
        Some(crate::Content::Text { owner, completion: name, text: bytes(b"received after cancel") })
    );
    assert_eq!(harness.domain.pop_content(), Some(crate::Content::Usage { owner, completion: name, usage: USAGE }));
}

#[test]
fn a_restored_prefix_names_the_next_source_sequence_without_changing_the_retry() {
    let mut original = Harness::new();
    let (_, owner, _, _) = original.admit_named(7, charter());
    drop(original.says(owner, b"saved answer"));
    let saved = original.turns.iter().next().expect("emitted concrete turn").clone();
    let sequence = saved.sequence.checked_add(1).expect("next source sequence");
    let transcript = crate::Transcript {
        version: saved.version,
        endpoint: saved.endpoint,
        dialect: saved.dialect,
        turns: Box::new([saved]),
    };
    let mut restored = Harness::new();
    let emitted = restored.step(Event::Start(crate::Start {
        grants: Box::new([crate::Grant {
            renewable: true,
            name: crate::GrantName { account: 0, generation: 0 },
            valid: Duration::from_secs(100_000),
        }]),
        activation: 2,
        transcript: Some(transcript),
        ..crate::fixture::start(Token::new(8), Charter { resume: true, ..charter() })
    }));
    let [Request::Admitted { .. }, Request::Lower(crate::Lower::Complete { owner, name, .. })] = &*emitted else {
        panic!("restored main completion, got {emitted:?}");
    };
    assert_eq!(*name, CompletionName { sequence, retry: 0 });
    let retried = retry(&mut restored, *owner);
    assert_eq!(retried, CompletionName { sequence, retry: 1 });
}

fn account_failure(
    failure: Failure,
    report: crate::llm::Report,
    now: Time,
    later: Time,
    account: Option<u32>,
) -> (Option<run::RunFailure>, u32) {
    let mut harness = Harness::new();
    let mut charter = charter();
    charter.llm.account = account;
    let (_, owner, _) = harness.admit(7, charter);
    harness.env.now = now;
    let emitted = harness.step(Event::Below(crate::Below::Failed {
        owner,
        failure,
        report,
        evidence: Evidence::Response { status: Some(403) },
        detail: bytes(b"provider reason"),
    }));
    harness.env.now = later;
    let notices = account_notices(&emitted).len();
    for request in &*emitted {
        if let Request::Answer { answer: run::Answer::Failed { failure, .. }, .. } = request {
            return (Some(failure.clone()), notices);
        }
    }
    (None, notices)
}

#[test]
fn a_limited_account_ends_the_run_with_its_reset() {
    let notice = Time::from_nanos(20_000_000);
    for (reset, later, expected) in [
        (Some(Duration::from_millis(80)), notice, Some(Time::from_nanos(100_000_000))),
        (Some(Duration::ZERO), notice, Some(notice)),
        (None, notice, None),
        (Some(Duration::from_millis(80)), Time::from_nanos(50_000_000), Some(Time::from_nanos(100_000_000))),
    ] {
        let terminal = account_failure(
            Failure::Exhausted { retry_after: reset },
            crate::llm::Report::none(),
            notice,
            later,
            Some(0),
        )
        .0;
        assert_eq!(
            terminal,
            Some(run::RunFailure::Model(run::Fault::Limited { account: 0, reset_at: expected })),
            "{reset:?} at {later:?}"
        );
    }
}

#[test]
fn a_rate_limit_past_expiry_reports_the_account_reset() {
    const ACCOUNT: u32 = 0; // The account in `charter` and the harness grant.
    const RESPONSE_AT: Time = Time::from_nanos(20_000_000);
    let mut h = Harness::new();
    let charter = charter();
    let delay = charter.budget.time;
    let (_, owner, _) = h.admit(HOST_RUN, charter);
    h.env.now = RESPONSE_AT;
    let emitted = rate_limit(&mut h, owner, delay);
    let [
        Request::Limited { account, reset },
        Request::Answer {
            answer:
                run::Answer::Failed {
                    failure: run::RunFailure::Model(run::Fault::Limited { account: ended, reset_at }),
                    ..
                },
            ..
        },
    ] = &*emitted
    else {
        panic!("expected a limited notice then a limited answer, got {emitted:?}");
    };
    assert_eq!(
        (*account, *reset, *ended, *reset_at),
        (ACCOUNT, Some(delay), ACCOUNT, Some(RESPONSE_AT.saturating_add(delay)))
    );
    assert_eq!(h.long.as_slice(), &[COMPLETION, None], "an untaken wait has no span");
}

#[test]
fn a_refused_account_ends_the_run_with_its_code() {
    let report = crate::llm::Report {
        status: None,
        code: bytes(b"not-eligible"),
        request: bytes(b"request"),
        field: Box::default(),
    };
    let terminal = account_failure(Failure::Refused, report, Time::ZERO, Time::ZERO, Some(0)).0;
    assert_eq!(
        terminal,
        Some(run::RunFailure::Model(run::Fault::Refused { account: 0, code: bytes(b"not-eligible") }))
    );
}

#[test]
fn an_unsupported_request_ends_the_run_naming_its_field() {
    let report = crate::llm::Report {
        status: None,
        code: bytes(b"unsupported"),
        request: bytes(b"request"),
        field: bytes(b"temperature"),
    };
    let terminal = account_failure(Failure::Unsupported, report, Time::ZERO, Time::ZERO, Some(0)).0;
    assert_eq!(
        terminal,
        Some(run::RunFailure::Model(run::Fault::Completion {
            failure: run::CompletionFailure::Unsupported,
            evidence: run::CompletionEvidence::Response { status: Some(403) },
            model: 0,
            attempts: 1,
            report: run::Report {
                status: None,
                code: bytes(b"unsupported"),
                request: bytes(b"request"),
                field: bytes(b"temperature")
            }
        }))
    );
}

#[test]
fn an_unaccounted_llms_account_failure_names_no_account() {
    for (failure, expected) in [
        (Failure::Exhausted { retry_after: None }, run::CompletionFailure::Exhausted { retry_after: None }),
        (Failure::Refused, run::CompletionFailure::Refused),
        (Failure::Unauthorized, run::CompletionFailure::Unauthorized),
    ] {
        let terminal = account_failure(failure, crate::llm::Report::none(), Time::ZERO, Time::ZERO, None);
        assert_eq!(
            terminal,
            (
                Some(run::RunFailure::Model(run::Fault::Completion {
                    failure: expected,
                    evidence: run::CompletionEvidence::Response { status: Some(403) },
                    model: 0,
                    attempts: 1,
                    report: run::Report {
                        status: None,
                        code: Box::default(),
                        request: Box::default(),
                        field: Box::default()
                    },
                })),
                0
            ),
            "{failure:?}"
        );
    }
}

#[test]
fn an_untooled_program_answers_with_its_own_fault() {
    let mut harness = Harness::new();
    let (_, owner, _) = harness.admit(7, charter());
    let detail = bytes(b"smith: the program started without smith's tools");
    let emitted = harness.step(Event::Below(crate::Below::Failed {
        owner,
        failure: Failure::Untooled,
        report: crate::llm::Report::none(),
        evidence: Evidence::Unsent,
        detail: detail.clone(),
    }));
    let mut terminal = None;
    for request in &*emitted {
        if let Request::Answer { answer: run::Answer::Failed { failure, .. }, .. } = request {
            assert!(terminal.is_none(), "one run answer");
            terminal = Some(failure.clone());
        }
    }
    assert_eq!(terminal, Some(run::RunFailure::Model(run::Fault::Untooled { name: bytes(b"claude_code"), detail })));
    assert!(account_notices(&emitted).is_empty(), "a program fault is not an account notice");
}

#[test]
fn a_program_failure_report_keeps_its_status_in_the_runs_fault() {
    for status in [Some(403), None] {
        let report =
            crate::llm::Report { status, code: bytes(b"code"), request: bytes(b"request"), field: bytes(b"field") };
        let end = session::End::Failed {
            failure: Failure::Unavailable,
            evidence: Evidence::Unsent,
            attempts: 3,
            detail: bytes(b"program result"),
        };
        assert_eq!(
            crate::translate::end(end, 2, Some(0), None, report),
            run::End::Fault(run::Fault::Completion {
                failure: run::CompletionFailure::Unavailable,
                evidence: run::CompletionEvidence::Unsent,
                model: 2,
                attempts: 3,
                report: run::Report {
                    status,
                    code: bytes(b"code"),
                    request: bytes(b"request"),
                    field: bytes(b"field")
                },
            })
        );
    }
}
