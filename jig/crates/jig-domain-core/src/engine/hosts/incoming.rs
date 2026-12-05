//! Read host values for the fleet's admissions (jig/docs/design/domain/engine/decoding.md, 5).
use super::Link;
use crate::CoreEvent;
use crate::engine::host::{Answer, Ended};
use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_link as host;
use jig_domain_link::Phase;
use jig_domain_tasks as tasks;
use skein_lib::{List, Token, length::len_u64};

#[must_use]
pub(super) fn up(domain: &mut Link, channel: Token, up: host::LinkUp) -> Option<CoreEvent> {
    let event = match up {
        // Guides go to the owning application.
        host::LinkUp::Guides { .. } => return None,
        host::LinkUp::Output { run, attempt, output } => fleet::Event::Output { channel, run, attempt, output },
        host::LinkUp::Part { run, attempt, part } => fleet::Event::Part { channel, run, attempt, part },
        // jig/docs/design/domain/engine/fleet.md, A paused worker leaves placement too builds this route.
        host::LinkUp::Paused { state } => fleet::Event::Paused { channel, state },
        host::LinkUp::Draining => fleet::Event::Draining { channel },
        host::LinkUp::Piece { run, attempt, piece } => return live_piece(domain, run, attempt, piece),
        host::LinkUp::Background { run, attempt, change } => {
            return Some(CoreEvent::RunBackground { channel, run, attempt, change });
        }
        host::LinkUp::ListRead { read, outcome } => fleet::Event::ListRead { channel, read, outcome },
        host::LinkUp::Logins { logins } => fleet::Event::Logins { channel, logins },
        host::LinkUp::SignedOut { name, result } => fleet::Event::SignedOut { channel, name, result },
        host::LinkUp::Turn { run, attempt, turn } => fleet::Event::Turn { channel, run, attempt, turn },
        host::LinkUp::Answer { .. } | host::LinkUp::JobAnswer { .. } => {
            unreachable!("the protocol decodes answers at arrival")
        }
        host::LinkUp::Call { .. } | host::LinkUp::Model { .. } | host::LinkUp::Ask { .. } => {
            unreachable!("the protocol decodes calls and asks at arrival")
        }
        host::LinkUp::Unauthorized { run, attempt, account, generation } => {
            fleet::Event::Unauthorized { channel, run, attempt, account, generation }
        }
        host::LinkUp::Usage { run, attempt, account, window } => {
            fleet::Event::Usage { channel, run, attempt, account, window }
        }
        host::LinkUp::UsageRead { read, outcome } => fleet::Event::UsageRead { channel, read, outcome },
        host::LinkUp::Limited { run, attempt, account, reset } => {
            fleet::Event::Limited { channel, run, attempt, account, reset }
        }
        host::LinkUp::AccountRefused { run, attempt, account, code, reason } => {
            fleet::Event::AccountRefused { channel, run, attempt, account, code, reason }
        }
        host::LinkUp::Activity { run, attempt, activity } => {
            fleet::Event::Observe { channel, run, attempt, report: report(activity) }
        }
    };
    Some(CoreEvent::Fleet(event))
}

/// Reduce the decoded answer to what the engine and fleet use. Its interpretation
/// can decide nothing until the fleet hands it on.
pub(super) fn ended(channel: Token, ended: Ended) -> fleet::Event {
    let Ended { run, attempt, answer, end, stopped, saved, invalid_saved, invalid, part } = ended;
    let (kind, cumulative, read, refused, unusable_history, untooled, outcome) = match answer {
        Answer::Run(answer) => {
            let kind = match answer.ending {
                host::Ending::Ended { .. } => fleet::Answer::Ended,
                host::Ending::Parked { .. } => fleet::Answer::Parked,
                host::Ending::Failed { failure, .. } => fleet::Answer::Failed { turned: turned(failure) },
                host::Ending::Refused(host::Refusal::Busy) => fleet::Answer::Busy,
                host::Ending::Refused(host::Refusal::Invalid(_)) => fleet::Answer::Invalid,
                host::Ending::Refused(host::Refusal::Version(_)) => fleet::Answer::Version,
                host::Ending::Refused(host::Refusal::Untranslated(_)) => fleet::Answer::Untranslated,
            };
            let untooled = !invalid && end.is_none() && untooled(&answer.ending);
            let outcome = if invalid {
                invalid_end()
            } else if let Some(end) = end {
                fleet::Outcome::End(end)
            } else if let host::Ending::Failed { failure: host::Failure::Cancelled(host::Reason::Shutdown), .. } =
                answer.ending
            {
                fleet::Outcome::Stopped
            } else {
                fleet::Outcome::End(run_end(&answer.ending))
            };
            (
                kind,
                answer.spent,
                read_name(answer.read),
                refusals(answer.refused),
                !invalid && unusable_history(&answer.ending),
                untooled,
                outcome,
            )
        }
        Answer::Job(answer) => {
            let kind = match *answer {
                host::JobEnding::Finished { .. } => fleet::Answer::Ended,
                host::JobEnding::Failed { .. } => fleet::Answer::Failed { turned: None },
                host::JobEnding::Refused(host::JobRefusal::Busy) => fleet::Answer::Busy,
                host::JobEnding::Refused(host::JobRefusal::Untranslated(_)) => fleet::Answer::Untranslated,
                host::JobEnding::Refused(host::JobRefusal::Invalid(_)) => fleet::Answer::Invalid,
            };
            let outcome = if invalid {
                invalid_end()
            } else if let Some(end) = end {
                fleet::Outcome::End(end)
            } else {
                match *answer {
                    host::JobEnding::Finished { result, .. } => fleet::Outcome::End(tasks::End::Finished {
                        result: tasks::TaskResult::Job { bytes: result },
                        cancel_delegates: false,
                    }),
                    host::JobEnding::Failed {
                        failure: host::JobFailure::Cancelled(host::Reason::Shutdown), ..
                    } => fleet::Outcome::Stopped,
                    ending @ (host::JobEnding::Refused(_) | host::JobEnding::Failed { .. }) => {
                        fleet::Outcome::End(job_end(&ending))
                    }
                }
            };
            (kind, 0, None, Box::<[u64]>::default(), false, false, outcome)
        }
    };
    let saved = if invalid { None } else { saved };
    let bytes = terminal_bytes(&outcome, &refused, saved.as_deref())
        .checked_add(stopped.owned_bytes())
        .expect("owned terminal fits in u64");
    let terminal = Box::new(fleet::Terminal {
        outcome,
        stopped,
        cumulative,
        read,
        refused,
        saved,
        invalid_saved,
        unusable_history,
        untooled,
        part,
        bytes,
    });
    let answer = if invalid { fleet::Answer::Failed { turned: None } } else { kind };
    fleet::Event::Answer { channel, run, attempt, answer, terminal }
}

fn terminal_bytes(outcome: &fleet::Outcome, refused: &[u64], saved: Option<&[tasks::SavedResource]>) -> u64 {
    use ::core::mem::size_of_val;
    let mut bytes = match outcome {
        fleet::Outcome::End(end) => tasks::terminal_bytes(end).expect("owned end fits in u64"),
        fleet::Outcome::Stopped => 0,
    };
    bytes = bytes.checked_add(len_u64(size_of_val(refused))).expect("owned refusals fit in u64");
    if let Some(saved) = saved {
        bytes = bytes.checked_add(len_u64(size_of_val(saved))).expect("owned saved state fits in u64");
        for resource in saved {
            bytes = bytes.checked_add(len_u64(size_of_val(&*resource.path))).expect("owned path fits in u64");
            for segment in &resource.path {
                bytes = bytes.checked_add(len_u64(segment.len())).expect("owned path segment fits in u64");
            }
        }
    }
    bytes
}

fn invalid_end() -> fleet::Outcome {
    fleet::Outcome::End(tasks::End::FailedWithReason {
        class: tasks::Class::Invalid,
        reason: Box::from(b"its answer's parts are past their bounds".as_slice()),
    })
}

fn untooled(ending: &host::Ending) -> bool {
    if let host::Ending::Failed { failure: host::Failure::Run(host::RunFailure::Untooled), .. } = ending {
        return true;
    }
    false
}

/// The account a failed run turned on, as the fleet carries it.
const fn turned(failure: host::Failure) -> Option<fleet::Turned> {
    match failure {
        host::Failure::Run(host::RunFailure::Limited { account, reset }) => {
            Some(fleet::Turned::Limited { account, reset })
        }
        host::Failure::Run(host::RunFailure::Refused { account }) => Some(fleet::Turned::Refused { account }),
        host::Failure::Run(
            host::RunFailure::Exceeded(_)
            | host::RunFailure::Transcript
            | host::RunFailure::Model
            | host::RunFailure::Untooled
            | host::RunFailure::Budget
            | host::RunFailure::Policy
            | host::RunFailure::Cancelled
            | host::RunFailure::Stale,
        )
        | host::Failure::Unprepared(_)
        | host::Failure::Agent(_)
        | host::Failure::Cancelled(_) => None,
    }
}
fn read_name(name: Option<Token>) -> Option<u64> {
    Some(name?.raw())
}
fn refusals(values: Box<[host::Refused]>) -> Box<[u64]> {
    let mut names = List::with_capacity(u32::try_from(values.len()).expect("bounded refusals"));
    for value in values {
        names.push(value.name.raw()).expect("one slot per refusal");
    }
    names.into_boxed()
}

fn run_end(ending: &host::Ending) -> tasks::End {
    match ending {
        host::Ending::Refused(host::Refusal::Busy) => tasks::End::Refused,
        host::Ending::Refused(host::Refusal::Version(mismatch)) => {
            tasks::End::RefusedWithReason { reason: mismatch.reason() }
        }
        host::Ending::Refused(host::Refusal::Untranslated(reason)) => {
            tasks::End::RefusedWithReason { reason: reason.clone() }
        }
        host::Ending::Refused(host::Refusal::Invalid(
            host::Invalid::Transcript | host::Invalid::Start { cause: host::StartCause::Transcript, .. },
        )) => tasks::End::Failed(tasks::Class::Transient),
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Other | host::StartCause::Grants,
            why,
        })) if !why.is_empty() => {
            tasks::End::FailedWithReason { class: tasks::Class::Permanent, reason: start_reason(why) }
        }
        host::Ending::Refused(host::Refusal::Invalid(_)) => tasks::End::Failed(tasks::Class::Permanent),
        host::Ending::Parked { .. } => tasks::End::Parked,
        host::Ending::Failed { failure: host::Failure::Run(host::RunFailure::Model), model: Some(model), .. } => {
            tasks::End::FailedWithReason {
                class: if model.outage() { tasks::Class::Infrastructure } else { tasks::Class::Run },
                reason: model.words(),
            }
        }
        host::Ending::Failed { failure, detail, .. } => match failure {
            host::Failure::Run(host::RunFailure::Exceeded(value)) => tasks::End::Exceeded(tasks::Exceeded {
                bound: match value.bound {
                    host::Bound::Reasoning => tasks::Bound::Reasoning,
                    host::Bound::Metadata => tasks::Bound::Metadata,
                    host::Bound::Items => tasks::Bound::Items,
                    host::Bound::Answer => tasks::Bound::Answer,
                    host::Bound::Tools => tasks::Bound::Tools,
                    host::Bound::HistoryItems => tasks::Bound::HistoryItems,
                    host::Bound::History => tasks::Bound::History,
                    host::Bound::Window => tasks::Bound::Window,
                    host::Bound::Output => tasks::Bound::Output,
                },
                value: value.value,
            }),
            host::Failure::Unprepared(host::Preparation::Transient) => {
                if detail.is_empty() {
                    tasks::End::Failed(tasks::Class::Infrastructure)
                } else {
                    tasks::End::FailedWithReason { class: tasks::Class::Infrastructure, reason: job_reason(detail) }
                }
            }
            host::Failure::Run(host::RunFailure::Transcript) => tasks::End::Failed(tasks::Class::Transient),
            host::Failure::Run(host::RunFailure::Untooled) => tasks::End::Refused,
            host::Failure::Unprepared(host::Preparation::Permanent { .. }) => {
                tasks::End::Failed(tasks::Class::Permanent)
            }
            host::Failure::Run(
                host::RunFailure::Model
                | host::RunFailure::Budget
                | host::RunFailure::Policy
                | host::RunFailure::Cancelled
                | host::RunFailure::Stale
                | host::RunFailure::Limited { .. }
                | host::RunFailure::Refused { .. },
            ) => tasks::End::Failed(tasks::Class::Run),
            host::Failure::Cancelled(host::Reason::Contact) => tasks::End::Recheck,
            host::Failure::Cancelled(host::Reason::Shutdown) => {
                unreachable!("shutdown is read with the answering worker")
            }
            host::Failure::Agent(_) | host::Failure::Cancelled(host::Reason::Engine) => {
                tasks::End::Failed(tasks::Class::Agent)
            }
        },
        host::Ending::Ended { .. } => tasks::End::FailedWithReason {
            class: tasks::Class::Invalid,
            reason: Box::from(b"it ended with no end its application read".as_slice()),
        },
    }
}

fn start_reason(why: &[u8]) -> Box<[u8]> {
    let text = if skein_lib::bytes::is_utf8(why) {
        Box::from(why)
    } else {
        let mut text = skein_lib::Writer::new(why.len());
        for byte in why {
            let byte = if byte.is_ascii() { *byte } else { b'?' };
            text.put(&[byte]).expect("one text byte per diagnostic byte");
        }
        text.finish()
    };
    let bound = skein_lib::usize_of(tasks::REASON_BYTES);
    if text.len() <= bound {
        return text;
    }
    let marker = b" [cut]";
    let head = skein_lib::bytes::utf8_prefix(&text, bound.saturating_sub(marker.len()));
    let length = head.len().checked_add(marker.len()).expect("marked head fits the reason bound");
    let mut reason = skein_lib::Writer::new(length);
    reason.put(head).expect("head leaves room for cut marker");
    reason.put(marker).expect("cut marker fits after head");
    reason.finish()
}

/// Unusable resume history keeps its own reason (jig/docs/design/domain/hosts/hub.md, 3).
fn unusable_history(ending: &host::Ending) -> bool {
    match ending {
        host::Ending::Refused(host::Refusal::Invalid(
            host::Invalid::Transcript | host::Invalid::Start { cause: host::StartCause::Transcript, .. },
        ))
        | host::Ending::Failed { failure: host::Failure::Run(host::RunFailure::Transcript), .. } => true,
        host::Ending::Refused(
            host::Refusal::Busy
            | host::Refusal::Version(_)
            | host::Refusal::Untranslated(_)
            | host::Refusal::Invalid(
                host::Invalid::Charter
                | host::Invalid::Grants
                | host::Invalid::Messages
                | host::Invalid::Start { cause: host::StartCause::Other | host::StartCause::Grants, .. },
            ),
        )
        | host::Ending::Failed {
            failure:
                host::Failure::Unprepared(_)
                | host::Failure::Agent(_)
                | host::Failure::Cancelled(_)
                | host::Failure::Run(
                    host::RunFailure::Exceeded(_)
                    | host::RunFailure::Model
                    | host::RunFailure::Untooled
                    | host::RunFailure::Budget
                    | host::RunFailure::Policy
                    | host::RunFailure::Cancelled
                    | host::RunFailure::Stale
                    | host::RunFailure::Limited { .. }
                    | host::RunFailure::Refused { .. },
                ),
            ..
        }
        | host::Ending::Parked { .. }
        | host::Ending::Ended { .. } => false,
    }
}

fn report(activity: host::AgentActivity) -> fleet::Report {
    match activity {
        host::AgentActivity::Phase(phase) => fleet::Report::Activity(match phase {
            Phase::Preparing => fleet::Activity::Preparing,
            Phase::Starting => fleet::Activity::Starting,
            Phase::Active => fleet::Activity::Active,
            Phase::Waiting => fleet::Activity::Waiting,
            Phase::Ending | Phase::Answered => fleet::Activity::Ending,
        }),
        host::AgentActivity::Long { operation, span } => {
            fleet::Report::Activity(fleet::Activity::Long { operation, span })
        }
        host::AgentActivity::LongDone => fleet::Report::Activity(fleet::Activity::Active),
        host::AgentActivity::Count { kind, elapsed, count } => fleet::Report::Count { kind, elapsed, count },
    }
}

fn live_piece(domain: &mut Link, run: Token, attempt: Token, piece: host::Piece) -> Option<CoreEvent> {
    if let Ok(offset) = u32::try_from(piece.offset) {
        match piece.kind {
            host::LiveKind::Text => {
                return Some(CoreEvent::RunText {
                    run,
                    attempt,
                    turn: piece.turn,
                    retry: piece.retry,
                    offset,
                    text: piece.bytes,
                    call: None,
                });
            }
            host::LiveKind::Input { call, tool } => {
                return Some(CoreEvent::RunInput {
                    run,
                    attempt,
                    turn: piece.turn,
                    retry: piece.retry,
                    offset,
                    id: call,
                    tool,
                    input: piece.bytes,
                });
            }
            host::LiveKind::Reasoning => {}
        }
    }
    domain.pieces_dropped = domain.pieces_dropped.saturating_add(1);
    None
}

/// A job carries its bytes directly, with no result read (jig/docs/design/domain/engine/executors.md, 5).
fn job_end(ending: &host::JobEnding) -> tasks::End {
    let end = match ending {
        host::JobEnding::Finished { .. } => unreachable!("job result moves into its end"),
        host::JobEnding::Refused(host::JobRefusal::Busy) => tasks::End::Refused,
        host::JobEnding::Refused(host::JobRefusal::Untranslated(reason)) => {
            tasks::End::RefusedWithReason { reason: reason.clone() }
        }
        host::JobEnding::Refused(host::JobRefusal::Invalid(_)) => tasks::End::Failed(tasks::Class::Permanent),
        host::JobEnding::Failed { failure, .. } => match failure {
            host::JobFailure::Unprepared(host::Preparation::Transient) => {
                tasks::End::Failed(tasks::Class::Infrastructure)
            }
            host::JobFailure::Undelivered(host::DeliveryOutcome::Failed) => tasks::End::Failed(tasks::Class::Transient),
            host::JobFailure::Unprepared(host::Preparation::Permanent { .. })
            | host::JobFailure::Undelivered(host::DeliveryOutcome::Stale | host::DeliveryOutcome::Refused) => {
                tasks::End::Failed(tasks::Class::Permanent)
            }
            host::JobFailure::Failed | host::JobFailure::Deadline => tasks::End::Failed(tasks::Class::Run),
            host::JobFailure::Unstarted => tasks::End::Failed(tasks::Class::Agent),
            host::JobFailure::Result => tasks::End::Failed(tasks::Class::Invalid),
            host::JobFailure::Cancelled(host::Reason::Shutdown) => {
                unreachable!("shutdown is read with the answering worker")
            }
            host::JobFailure::Cancelled(host::Reason::Contact) => tasks::End::Failed(tasks::Class::Lost),
            host::JobFailure::Cancelled(host::Reason::Engine) => tasks::End::Refused,
            host::JobFailure::Undelivered(host::DeliveryOutcome::Delivered | host::DeliveryOutcome::Nothing) => {
                tasks::End::Failed(tasks::Class::Invalid)
            }
        },
    };
    if let tasks::End::Failed(class) = &end
        && let host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start { why })) = ending
        && !why.is_empty()
    {
        return tasks::End::FailedWithReason { class: *class, reason: job_reason(why) };
    }
    if let tasks::End::Failed(class) = &end
        && let host::JobEnding::Failed { detail, .. } = ending
        && !detail.is_empty()
    {
        return tasks::End::FailedWithReason { class: *class, reason: job_reason(detail) };
    }
    end
}

// Raw worker diagnostics may begin inside a UTF-8 character after tail truncation.
// Keep a bounded text cause even for binary stderr.
fn job_reason(detail: &[u8]) -> Box<[u8]> {
    let bound = skein_lib::usize_of(tasks::REASON_BYTES);
    let start = detail.len().saturating_sub(bound);
    let tail = detail.get(start..).expect("bounded failure tail");
    if skein_lib::bytes::is_utf8(tail) {
        return Box::from(tail);
    }
    let mut text = skein_lib::Writer::new(tail.len());
    for byte in tail {
        let byte = if byte.is_ascii() { *byte } else { b'?' };
        text.put(&[byte]).expect("one text byte per diagnostic byte");
    }
    text.finish()
}
