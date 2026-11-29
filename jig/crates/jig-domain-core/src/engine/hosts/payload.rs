//! Owned payloads and link metadata (jig/docs/design/domain/hosts/hub.md, 3–8).
use super::{HostCall, Link, dropped};
use crate::engine::{
    Out, Peer,
    host::{Channel, Down, Ending},
};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_fleet as fleet;
use jig_domain_link as host;
use jig_domain_link::Phase;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, List, Queue, Token, length::len_u64};
#[derive(Hash, Debug)]
pub(super) enum Payload {
    Busy,
    Part(core::PartRecord),
    Turn {
        task: u64,
        attempt: u64,
        turn: u32,
        cumulative: u64,
        read: Option<u64>,
        transcript: Box<[u8]>,
        opens_window: bool,
        refused: Box<[u64]>,
    },
    Answer(Answer),
    SettledCall(core::SettledCall),
    InboxWord(tasks::Word),
}

#[derive(Hash, Debug)]
pub(super) struct Answer {
    pub(super) channel: Token,
    pub(super) task: u64,
    pub(super) attempt: u64,
    invalid: bool,
    cumulative: u64,
    ending: Reading,
    read: Option<u64>,
    refused: Box<[u64]>,
}

#[derive(Hash, Debug)]
enum Reading {
    Ready(Ending),
    Waiting { unusable_history: bool, untooled: bool },
    Read,
}

impl Payload {
    pub(super) fn bytes(&self) -> u64 {
        match self {
            Self::Turn { transcript, .. } => len_u64(transcript.len()),
            Self::Part(part) => len_u64(part.body.len()),
            Self::InboxWord(word) => len_u64(word.words.len()),
            Self::SettledCall(call) => call.owned_bytes().expect("settled call bytes fit u64"),
            Self::Answer(answer) => match &answer.ending {
                Reading::Ready(ending) => ending_bytes(ending),
                Reading::Waiting { .. } | Reading::Read => 0,
            },
            Self::Busy => 0,
        }
    }
}

fn ending_bytes(ending: &Ending) -> u64 {
    match ending {
        Ending::Run(ending) => match ending.as_ref() {
            host::Ending::Ended { outcome, .. } => len_u64(outcome.len()),
            host::Ending::Failed { detail, model, .. } => {
                let mut bytes = len_u64(detail.len());
                if let Some(model) = model {
                    bytes = bytes.checked_add(len_u64(model.endpoint.len())).expect("model endpoint bytes");
                    bytes = bytes.checked_add(len_u64(model.model.len())).expect("model name bytes");
                    if let Some(refusal) = &model.refusal {
                        bytes = bytes.checked_add(len_u64(refusal.len())).expect("model refusal bytes");
                    }
                }
                bytes
            }
            host::Ending::Refused(host::Refusal::Version(mismatch)) => len_u64(mismatch.wire.len()),
            host::Ending::Refused(
                host::Refusal::Invalid(host::Invalid::Start { why, .. }) | host::Refusal::Untranslated(why),
            ) => len_u64(why.len()),
            host::Ending::Parked { .. }
            | host::Ending::Refused(
                host::Refusal::Busy
                | host::Refusal::Invalid(
                    host::Invalid::Charter
                    | host::Invalid::Transcript
                    | host::Invalid::Grants
                    | host::Invalid::Messages,
                ),
            ) => 0,
        },
        Ending::Job(ending) => match ending.as_ref() {
            host::JobEnding::Finished { result, .. } => len_u64(result.len()),
            host::JobEnding::Failed { detail, .. }
            | host::JobEnding::Refused(
                host::JobRefusal::Untranslated(detail)
                | host::JobRefusal::Invalid(host::JobInvalid::Start { why: detail }),
            ) => len_u64(detail.len()),
            host::JobEnding::Refused(
                host::JobRefusal::Busy
                | host::JobRefusal::Invalid(
                    host::JobInvalid::Kind
                    | host::JobInvalid::Spec
                    | host::JobInvalid::Deadline
                    | host::JobInvalid::Grants,
                ),
            ) => 0,
        },
    }
}

pub(super) struct Receipt {
    pub(super) receipt: Token,
    pub(super) invalid: bool,
}

/// Retain a worker's bytes and translate only their boundary metadata.
#[must_use]
pub(super) fn up(
    domain: &mut Link,
    channel: Token,
    up: host::LinkUp,
    mut receipt: Option<Receipt>,
    out: &mut Queue<Out>,
) -> Option<core::Event> {
    #[expect(clippy::wildcard_enum_match_arm, reason = "only answers can carry application parts")]
    match &up {
        host::LinkUp::Answer { .. } | host::LinkUp::JobAnswer { .. } => {}
        _ => {
            if let Some(receipt) = receipt.take() {
                dropped(channel, receipt.receipt, out);
            }
        }
    }
    let event = match up {
        // The owning application receives its own report, not the core's link.
        host::LinkUp::Guides { .. } => return None,
        host::LinkUp::Part { run, attempt, part } => {
            if !domain.payload_room() {
                out.push(Out::Now(Peer::Host(Channel(channel), Down::PartBusy { run, attempt, part: part.number })));
                return None;
            }
            part_event(domain, channel, run, attempt, part)
        }
        host::LinkUp::Ask { run, attempt, number, bytes } => fleet::Event::Ask { channel, run, attempt, number, bytes },
        // jig/docs/design/domain/engine/fleet.md, A paused worker leaves placement too builds this route.
        host::LinkUp::Paused { state } => fleet::Event::Paused { channel, state },
        host::LinkUp::Draining => fleet::Event::Draining { channel },
        host::LinkUp::JobAnswer { run, attempt, answer } => {
            job_answer_event(domain, channel, run, attempt, answer, receipt)
        }
        host::LinkUp::Piece { run, attempt, piece } => return live_piece(domain, run, attempt, piece),
        host::LinkUp::ListRead { read, outcome } => fleet::Event::ListRead { channel, read, outcome },
        host::LinkUp::Logins { logins } => fleet::Event::Logins { channel, logins },
        host::LinkUp::SignedOut { name, result } => fleet::Event::SignedOut { channel, name, result },
        host::LinkUp::Turn { run, attempt, turn } => {
            let number = turn.turn;
            if !domain.payload_room() {
                out.push(Out::Now(Peer::Host(Channel(channel), Down::TurnBusy { run, attempt, turn: number })));
                return None;
            }
            let body = domain.retain(Payload::Turn {
                task: run.raw(),
                attempt: attempt.raw(),
                turn: number,
                cumulative: turn.spent,
                read: read_name(turn.read),
                transcript: turn.body,
                opens_window: turn.opens_window,
                refused: refusals(turn.refused),
            });
            fleet::Event::Turn { channel, run, attempt, turn: number, body }
        }
        host::LinkUp::Answer { run, attempt, answer } => answer_event(domain, channel, run, attempt, answer, receipt),
        host::LinkUp::Call { run, attempt, contract, call, tool, writes, input, deadline } => {
            domain.host_calls.insert(call.clone(), HostCall { channel, run, attempt }).expect("uncapped relay routes");
            fleet::Event::Relay {
                channel,
                run,
                attempt,
                call: fleet::Call { name: call, contract, tool, writes, input, deadline },
            }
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
    Some(core::Event::Fleet(event))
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

fn run_end(ending: &host::Ending, worker: Option<u32>, window: Duration) -> tasks::End {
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
            host::Failure::Cancelled(host::Reason::Shutdown) => stopped(worker, window),
            host::Failure::Agent(_) | host::Failure::Cancelled(host::Reason::Engine) => {
                tasks::End::Failed(tasks::Class::Agent)
            }
        },
        host::Ending::Ended { .. } => unreachable!("ended payloads leave for the routing"),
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

fn part_event(
    domain: &mut Link,
    channel: Token,
    run: Token,
    attempt: Token,
    part: jig_domain_link::Part,
) -> fleet::Event {
    let number = part.number;
    let body = domain.retain(Payload::Part(core::PartRecord {
        key: core::PartKey { task: run.raw(), attempt: attempt.raw(), number },
        turn: part.turn,
        thread: part.thread,
        call: part.call,
        kind: part.kind,
        body: part.body,
    }));
    fleet::Event::Part { channel, run, attempt, part: number, body }
}

fn job_answer_event(
    domain: &mut Link,
    channel: Token,
    run: Token,
    attempt: Token,
    answer: host::JobEnding,
    receipt: Option<Receipt>,
) -> fleet::Event {
    let kind = match &answer {
        host::JobEnding::Finished { .. } => fleet::Answer::Ended,
        host::JobEnding::Failed { .. } => fleet::Answer::Failed { turned: None },
        host::JobEnding::Refused(host::JobRefusal::Busy) => fleet::Answer::Busy,
        host::JobEnding::Refused(host::JobRefusal::Untranslated(_)) => fleet::Answer::Untranslated,
        host::JobEnding::Refused(host::JobRefusal::Invalid(_)) => fleet::Answer::Invalid,
    };
    retain_answer(
        domain,
        kind,
        receipt,
        Answer {
            channel,
            task: run.raw(),
            attempt: attempt.raw(),
            invalid: false,
            cumulative: 0,
            read: None,
            refused: Box::new([]),
            ending: Reading::Ready(Ending::Job(Box::new(answer))),
        },
    )
}

fn answer_event(
    domain: &mut Link,
    channel: Token,
    run: Token,
    attempt: Token,
    answer: host::RunAnswer,
    receipt: Option<Receipt>,
) -> fleet::Event {
    let kind = match answer.ending {
        host::Ending::Ended { .. } => fleet::Answer::Ended,
        host::Ending::Parked { .. } => fleet::Answer::Parked,
        host::Ending::Failed { failure, .. } => fleet::Answer::Failed { turned: turned(failure) },
        host::Ending::Refused(host::Refusal::Busy) => fleet::Answer::Busy,
        host::Ending::Refused(host::Refusal::Invalid(_)) => fleet::Answer::Invalid,
        host::Ending::Refused(host::Refusal::Version(_)) => fleet::Answer::Version,
        host::Ending::Refused(host::Refusal::Untranslated(_)) => fleet::Answer::Untranslated,
    };
    retain_answer(
        domain,
        kind,
        receipt,
        Answer {
            channel,
            task: run.raw(),
            attempt: attempt.raw(),
            invalid: false,
            cumulative: answer.spent,
            read: read_name(answer.read),
            refused: refusals(answer.refused),
            ending: Reading::Ready(Ending::Run(Box::new(answer.ending))),
        },
    )
}

fn retain_answer(
    domain: &mut Link,
    mut kind: fleet::Answer,
    receipt: Option<Receipt>,
    mut answer: Answer,
) -> fleet::Event {
    if let Some(receipt) = &receipt
        && receipt.invalid
    {
        answer.invalid = true;
        kind = fleet::Answer::Failed { turned: None };
    }
    let channel = answer.channel;
    let run = Token::new(answer.task);
    let attempt = Token::new(answer.attempt);
    let payload = domain.retain(Payload::Answer(answer));
    if let Some(receipt) = receipt {
        domain.keep_receipt(channel, payload, receipt.receipt);
    }
    fleet::Event::Answer { channel, run, attempt, answer: kind, payload }
}

fn live_piece(domain: &mut Link, run: Token, attempt: Token, piece: host::Piece) -> Option<core::Event> {
    if let Ok(offset) = u32::try_from(piece.offset) {
        match piece.kind {
            host::LiveKind::Text => {
                return Some(core::Event::RunText {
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
                return Some(core::Event::RunInput {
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

/// Only a worker's shutdown suspends; the engine's own hosts still recheck (jig/docs/design/domain/engine/executors.md, 6.1).
fn stopped(worker: Option<u32>, window: Duration) -> tasks::End {
    match worker {
        Some(position) => tasks::End::Suspended(tasks::Suspended {
            worker: position.checked_add(1).expect("configured worker number fits"),
            why: tasks::SuspendWhy::Stopped,
            window,
        }),
        None => tasks::End::Recheck,
    }
}

/// A job carries its bytes directly, with no result read (jig/docs/design/domain/engine/executors.md, 5).
fn job_end(ending: &host::JobEnding, worker: Option<u32>, window: Duration) -> tasks::End {
    let end = match ending {
        host::JobEnding::Finished { result, .. } => {
            tasks::End::Finished { result: tasks::TaskResult::Job { bytes: result.clone() }, cancel_delegates: false }
        }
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
            host::JobFailure::Cancelled(host::Reason::Shutdown) => stopped(worker, window),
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

/// Hand ownership of the ending to the reader, keeping only the fenced answer's metadata.
pub(super) fn read(
    link: &mut Link,
    run: Token,
    attempt: Token,
    payload: Token,
    worker: Option<u32>,
    window: Duration,
) -> Option<(Channel, Down)> {
    let Some(Payload::Answer(answer)) = link.payloads.get_mut(&payload) else {
        unreachable!("fleet retained an answer payload");
    };
    assert_eq!((answer.task, answer.attempt), (run.raw(), attempt.raw()), "fenced answer identity");
    if let Reading::Waiting { .. } | Reading::Read = answer.ending {
        return None;
    }
    let Reading::Ready(ending) = ::core::mem::replace(&mut answer.ending, Reading::Read) else {
        unreachable!("unread answer");
    };
    let (end, unusable_history, untooled) = match &ending {
        Ending::Run(ending) => match ending.as_ref() {
            host::Ending::Ended { .. } => (None, false, false),
            other @ (host::Ending::Refused(_) | host::Ending::Parked { .. } | host::Ending::Failed { .. }) => {
                (Some(run_end(other, worker, window)), unusable_history(other), untooled(other))
            }
        },
        Ending::Job(ending) => (Some(job_end(ending, worker, window)), false, false),
    };
    let invalid = answer.invalid;
    answer.ending = Reading::Waiting { unusable_history: unusable_history && !invalid, untooled: untooled && !invalid };
    let channel = answer.channel;
    let receipt = link.take_receipt(channel, payload);
    let end = if invalid && receipt.is_none() { Some(tasks::End::Failed(tasks::Class::Invalid)) } else { end };
    link.release_bytes(ending_bytes(&ending));
    Some((Channel(channel), Down::Answer { payload, run, attempt, ending, end, receipt }))
}

fn untooled(ending: &host::Ending) -> bool {
    if let host::Ending::Failed { failure: host::Failure::Run(host::RunFailure::Untooled), .. } = ending {
        return true;
    }
    false
}

pub(super) fn result(
    link: &mut Link,
    channel: Token,
    payload: Token,
    end: tasks::End,
    saved: Option<Box<[tasks::SavedResource]>>,
    invalid_saved: bool,
) -> Option<core::Event> {
    let Some(Payload::Answer(answer)) = link.payloads.get_mut(&payload) else { return None };
    if answer.channel != channel {
        return None;
    }
    let Reading::Waiting { unusable_history, untooled } = answer.ending else { return None };
    answer.ending = Reading::Read;
    Some(core::Event::AnswerPayload {
        run: Token::new(answer.task),
        attempt: Token::new(answer.attempt),
        payload,
        cumulative: answer.cumulative,
        end,
        saved,
        invalid_saved,
        unusable_history,
        untooled,
        read: answer.read,
        refused: ::core::mem::replace(&mut answer.refused, Box::new([])),
    })
}
