//! Turn and answer admission fences (domain/engine/executors-transcripts.md, 1, and domain/engine/executors.md, 4).
use crate::engine::Request;
use crate::{Core, Limits, Output, TurnRecord, routing::Work};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

#[expect(clippy::too_many_lines, reason = "a fenced terminal routes its summary, saved state and end together")]
/// An account terminal whose source is usable again takes a refusal pause (jig/docs/design/domain/tasks/lifecycle-holds.md, 1).
pub(crate) fn route_answer(
    core: &mut Core,
    limits: &Limits,
    work: &mut Queue<Work>,
    run: Token,
    attempt: Token,
    answer: jig_domain_fleet::Terminal,
    worker: Option<u32>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if !core.current_proof(run.raw(), attempt.raw()) {
        crate::routing::children::forget_answer_part(answer.part, &mut out);
        return out;
    }
    if let Some((connector, part)) = answer.part {
        out.push(Output::Port(Request::Ask(
            connector,
            jig_domain_contract::Ask::Resources(jig_domain_contract::resources::Ask::Left {
                task: run.raw(),
                attempt: attempt.raw(),
                part,
            }),
        )));
    }
    let jig_domain_fleet::Terminal {
        outcome,
        stopped,
        cumulative,
        saved,
        invalid_saved,
        unusable_history,
        untooled,
        read,
        refused,
        ..
    } = answer;
    let end = answer_end(outcome, worker, limits.fleet.restart_wait);
    let refused = refused.as_ref();
    let (cumulative, end, saved) = match core.committed_terminal(run.raw(), attempt.raw()) {
        Some(terminal) => (terminal.cumulative, terminal.end, None),
        None => {
            let proof = core.runs.proof(run.raw()).expect("current proof");
            let last_read = match proof.turn {
                Some(turn) => turn.read,
                None => None,
            };
            let mut invalid = read > last_read;
            for number in refused {
                invalid |= *number == 0 || Some(*number) > proof.offered;
            }
            let unreadable = if invalid_saved {
                Some(b"its saved state does not translate".as_slice())
            } else if invalid {
                Some(b"it read a message it was never offered".as_slice())
            } else if invalid_reason(&end) {
                Some(b"its answer's parts are past their bounds".as_slice())
            } else if past_batch_bytes(&limits.tasks, &end) {
                Some(b"its result is past the batch's bytes".as_slice())
            } else {
                None
            };
            if let Some(reason) = unreadable {
                (
                    cumulative,
                    tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason: Box::from(reason) },
                    None,
                )
            } else {
                if !refused.is_empty() {
                    work.push(Work::Tasks(tasks::Event::Refusals {
                        task: run.raw(),
                        attempt: attempt.raw(),
                        refused: Box::from(refused),
                        offered: proof.offered,
                    }));
                }
                if unusable_history {
                    // Only this window's history closes it (jig/docs/design/domain/engine/executors-transcripts.md, 1).
                    core.runs.close_window(run.raw());
                }
                let end = if untooled {
                    match untooled_place(core, run, attempt) {
                        Some((reason, fault)) => {
                            work.push(Work::Fleet(fault));
                            tasks::End::RefusedWithReason { reason }
                        }
                        None => tasks::End::Failed(tasks::Class::Run),
                    }
                } else {
                    end
                };
                (cumulative, end, saved)
            }
        }
    };
    let proof = core.runs.proof(run.raw()).expect("current proof");
    let source = match proof.account_failure {
        Some(source) => core.accounts.source(source),
        None => None,
    };
    let account_wait = proof.account_terminal
        || match source {
            Some(fact) => !fact.usable,
            None => proof.account_failure.is_some(),
        };
    let end = match end {
        tasks::End::Failed(
            tasks::Class::Transient | tasks::Class::Infrastructure | tasks::Class::Permanent | tasks::Class::Run,
        )
        | tasks::End::FailedWithReason {
            class: tasks::Class::Transient | tasks::Class::Infrastructure | tasks::Class::Permanent | tasks::Class::Run,
            ..
        } if account_wait && !unusable_history => match source {
            Some(fact) if proof.account_terminal && fact.usable => {
                tasks::End::RefusedWithReason { reason: account_terminal_reason(fact.account) }
            }
            Some(_) | None => tasks::End::Recheck,
        },
        tasks::End::Finished { .. }
        | tasks::End::FinishedWithFollowups { .. }
        | tasks::End::Exceeded(_)
        | tasks::End::Parked
        | tasks::End::Failed(_)
        | tasks::End::FailedWithReason { .. }
        | tasks::End::Refused
        | tasks::End::RefusedWithReason { .. }
        | tasks::End::Suspended(_)
        | tasks::End::Recheck => end,
    };
    let proof = core.runs.proof_mut(run.raw()).expect("terminal proof pre-reserved");
    proof.terminal =
        Some(Box::new(crate::TerminalRecord { task: run.raw(), attempt: attempt.raw(), cumulative, end: end.clone() }));
    let token =
        core.flights.internal(crate::routing::flight::Internal::Answer { task: run.raw(), attempt: attempt.raw() });
    work.push(Work::Tasks(tasks::Event::Activation {
        reads_project: false,
        reply_to: ReplyTo::new(token),
        task: run.raw(),
        attempt: attempt.raw(),
        cause: tasks::Cause::Priced { cumulative },
        end,
        stopped,
        saved,
    }));
    out
}

fn answer_end(outcome: jig_domain_fleet::Outcome, worker: Option<u32>, window: skein_lib::Duration) -> tasks::End {
    match outcome {
        jig_domain_fleet::Outcome::End(end) => end,
        jig_domain_fleet::Outcome::Stopped => match worker {
            Some(position) => tasks::End::Suspended(tasks::Suspended {
                worker: position.checked_add(1).expect("configured worker number fits"),
                why: tasks::SuspendWhy::Stopped,
                window,
            }),
            None => tasks::End::Recheck,
        },
    }
}

/// Fixed words and a u32 account number fit within `REASON_BYTES` (domain/tasks/lifecycle-holds.md, 1).
fn account_terminal_reason(account: u32) -> Box<[u8]> {
    let number = skein_lib::Decimal::of(u64::from(account));
    let parts = [b"account ".as_slice(), number.as_bytes(), b"'s source ended the run and is usable again"];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded account terminal reason");
    }
    let mut reason = skein_lib::Writer::new(length);
    for part in parts {
        reason.put(part).expect("measured account terminal reason");
    }
    reason.finish()
}

/// The main model's program binding and the answering claim's current channel, including adoption.
fn untooled_place(core: &Core, run: Token, attempt: Token) -> Option<(Box<[u8]>, jig_domain_fleet::Event)> {
    use jig_domain_fleet as fleet;
    let proof = core.runs.proof(run.raw())?;
    let policy = core.chosen_policy(run.raw());
    let program = policy.model.program.as_ref()?;
    let mut source = None;
    for binding in &proof.accounts {
        if binding.provider == policy.model.provider
            && core.accounts.source(binding.source)?.kind == jig_domain_accounts::Kind::Program
        {
            let account = core.accounts.account(binding.account)?;
            source = Some(
                jig_domain_link::SourceName::new(jig_domain_accounts::programs::name(
                    &core.accounts,
                    binding.source,
                    account.holder(),
                )?)
                .expect("issued program source name"),
            );
        }
    }
    let source = source?;
    let mut channel = proof.placement;
    for claim in &core.fleet.attempt_views() {
        if claim.run == run && claim.attempt == attempt {
            channel = match claim.placement {
                fleet::Placement::Connected { channel, .. } => Some(channel),
                fleet::Placement::Adrift { channel, .. } => channel,
                fleet::Placement::None => None,
            };
        }
    }
    let channel = channel?;
    let mut worker = None;
    for host in &core.fleet.host_views() {
        if host.channel == channel {
            worker = host.worker;
        }
    }
    let worker = worker?;
    let number = skein_lib::Decimal::of(u64::from(worker).checked_add(1).expect("configured worker number"));
    let fallback = [b"worker ".as_slice(), number.as_bytes()];
    let mut unnamed = skein_lib::Writer::new(7_usize.checked_add(number.as_bytes().len()).expect("worker name length"));
    for part in fallback {
        unnamed.put(part).expect("worker number fits");
    }
    let unnamed = unnamed.finish();
    let worker = core.fleet.worker_name(worker).unwrap_or(&unnamed);
    let parts =
        [program.as_ref(), b" started without smith's tools: account ", source.as_bytes(), b" on worker ", worker];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded place names");
    }
    let mut text = skein_lib::Writer::new(length);
    for part in parts {
        text.put(part).expect("measured place words");
    }
    let text = text.finish();
    Some((place_reason(&text), fleet::Event::Untooled { run, channel, source }))
}

/// Diagnostic heads keep the same character boundary and marker as invalid starts (hosts/hub.md, 3).
fn place_reason(words: &[u8]) -> Box<[u8]> {
    let mut text = skein_lib::Writer::new(words.len());
    let utf8 = skein_lib::bytes::is_utf8(words);
    for byte in words {
        text.put(&[if utf8 || byte.is_ascii() { *byte } else { b'?' }]).expect("one byte per word byte");
    }
    let text = text.finish();
    let bound = skein_lib::usize_of(tasks::REASON_BYTES);
    if text.len() <= bound {
        return text;
    }
    let marker = b" [cut]";
    let head = skein_lib::bytes::utf8_prefix(&text, bound.saturating_sub(marker.len()));
    let mut reason = skein_lib::Writer::new(head.len().checked_add(marker.len()).expect("bounded reason"));
    reason.put(head).expect("head leaves room for cut marker");
    reason.put(marker).expect("marker fits");
    reason.finish()
}

fn invalid_reason(end: &tasks::End) -> bool {
    if let tasks::End::FailedWithReason { reason, .. } = end {
        return reason.len() > skein_lib::usize_of(tasks::REASON_BYTES) || !skein_lib::bytes::is_utf8(reason);
    }
    false
}

fn past_batch_bytes(limits: &tasks::Limits, end: &tasks::End) -> bool {
    let batch = match end {
        tasks::End::FinishedWithFollowups { followups, .. } => match followups {
            tasks::ResultFollowups::Delegates(batch) => Some(batch),
            tasks::ResultFollowups::Proposal(proposal) => match &proposal.action {
                tasks::ProposalAction::Batch(batch) => Some(batch),
                tasks::ProposalAction::Settings { .. }
                | tasks::ProposalAction::Effect { .. }
                | tasks::ProposalAction::ProcedureEffect { .. }
                | tasks::ProposalAction::Amend { .. }
                | tasks::ProposalAction::Widen { .. }
                | tasks::ProposalAction::Release { .. }
                | tasks::ProposalAction::ReleasePlaced { .. } => None,
            },
        },
        tasks::End::Finished { .. }
        | tasks::End::Exceeded(_)
        | tasks::End::Parked
        | tasks::End::Failed(_)
        | tasks::End::FailedWithReason { .. }
        | tasks::End::Refused
        | tasks::End::RefusedWithReason { .. }
        | tasks::End::Suspended(_)
        | tasks::End::Recheck => None,
    };
    match batch {
        Some(batch) => match tasks::batch_bytes(batch) {
            Some(bytes) => bytes > u64::from(limits.batch_bytes),
            None => true,
        },
        None => false,
    }
}

pub(crate) fn route_turn(
    core: &mut Core,
    env: &Env<Limits>,
    run: Token,
    attempt: Token,
    turn: jig_domain_link::Turn,
) -> (Queue<Output>, bool) {
    assert!(core.current_proof(run.raw(), attempt.raw()), "current turn has reserved proof");
    let proof = core.runs.proof(run.raw()).expect("current proof");
    let last_read = match proof.turn {
        Some(turn) => turn.read,
        None => None,
    };
    let read = match turn.read {
        Some(name) => Some(name.raw()),
        None => None,
    };
    if read < last_read || read > last_read && !proof.outstanding.contains(&read.expect("new read is present")) {
        return (Queue::uncapped(), false);
    }
    let mut refused = List::with_capacity(u32::try_from(turn.refused.len()).expect("bounded turn refusals"));
    for word in turn.refused {
        refused.push(word.name.raw()).expect("one slot per refusal");
    }
    let record = TurnRecord {
        task: run.raw(),
        attempt: attempt.raw(),
        turn: turn.turn,
        spent: turn.spent,
        read,
        transcript: turn.body,
        opens_window: turn.opens_window,
        at: env.wall,
    };
    let admission = tasks::Event::Turn {
        reply_to: ReplyTo::new(super::super::task::TURN_ADMISSION),
        task: record.task,
        attempt: record.attempt,
        turn: record.turn,
        read: if read == last_read { None } else { read },
        refused: refused.into_boxed(),
        offered: proof.offered,
        outstanding: proof.outstanding.clone(),
        holding_offers: proof.holding_offers.clone(),
        cumulative: record.spent,
    };
    super::super::task::admit_turn(core, env, admission, record)
}
