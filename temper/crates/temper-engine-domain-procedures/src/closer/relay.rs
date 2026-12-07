//! Inbox fences and admitted messages for the closer's relay (temper/docs/design/domain/forge/branches-closer.md, 1).
use super::{Box, Env, Limits, List, ProcedureStep, StepEnd, c, forge, tasks};
use c::relay::Form;
use jig_domain_contract::ops::Op;
use jig_domain_core::StepNotice;

pub(super) fn apply(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &mut forge::CloserRow,
    decision: &mut ProcedureStep,
) -> (bool, bool) {
    let record = forge.procedure_context(row.task).expect("live closer");
    let offered = record.procedure_offered.unwrap_or(0);
    let closer = match forge.closer(row.task) {
        Some(previous) => &previous.closer,
        None => &row.closer,
    };
    let candidates = c::relay::steps(closer);
    let mut open = List::with_capacity(2);
    for candidate in &candidates {
        match candidate {
            Some(step) if !ended(record, step.change) => open.push(*step).expect("at most two open steps"),
            Some(_) | None => {}
        }
    }
    let mut took_answer = false;
    for word in &record.inbox {
        if word.number > offered {
            continue;
        }
        let tasks::Party::Task(from) = word.from else { continue };
        // Its inbox prefix may include words from a child the closer can
        // no longer answer. Do not let a refusal to that child abort the step.
        if ended(record, from) {
            continue;
        }
        let Some(form) = form(&word.kind) else { continue };
        took_answer |=
            c::relay::take(&mut row.relay, open.as_slice(), row.task, row.goal, from, word.number, &form, &word.words);
    }
    let done = match &row.relay.open {
        Some(open) => ended(record, open.asker),
        None => false,
    };
    let batch = env.limits.tasks.batch;
    let room = c::relay::Room { left: super::message_room(decision, batch), batch };
    let relayed = c::relay::relay(
        &row.relay,
        super::view::subject(record, row.goal),
        done,
        room,
        env.limits.tasks.message_bytes,
        env.wall,
        took_answer,
    );
    let mut messages = List::with_capacity(room.left);
    for message in relayed.messages {
        // A reply kept for lack of room can also outlive its recipient.
        if ended(record, message.target) {
            continue;
        }
        let op = match message.form {
            Form::Words => Op::Message { task: message.target, kind: tasks::MessageKind::Words, words: message.words },
            Form::Answer { question } => Op::Message {
                task: message.target,
                kind: tasks::MessageKind::Answer { question },
                words: message.words,
            },
            Form::Question => {
                let open = relayed.relay.open.as_ref().expect("only the open question is passed up");
                Op::AskAbove { task: message.target, words: message.words, asker: open.asker, question: open.number }
            }
        };
        messages.push(op).expect("relay uses remaining message room");
    }
    // The held notice spends its question's room, not one of the ordinary slots.
    if let Some(notice) = relayed.notice {
        decision.notices = Box::new([StepNotice { question: notice.question, target: row.goal, words: notice.words }]);
    }
    row.relay = relayed.relay;
    super::append_ops(decision, messages.into_boxed());
    // Reporting waits until the durable question and its last notice have settled.
    if row.done && (row.relay.open.is_some() || !row.relay.waiting.is_empty() || !row.relay.replies.is_empty()) {
        row.done = false;
        decision.end = StepEnd::Wait;
    }
    (relayed.asked, relayed.more)
}
fn ended(record: &tasks::RunContext, task: u64) -> bool {
    let phase = if let Some(goal) = &record.goal
        && goal.task == task
    {
        Some(&goal.phase)
    } else {
        crate::landing::delegate_phase(record, task)
    };
    match phase {
        Some(phase) => match phase {
            tasks::Phase::Closing(_)
            | tasks::Phase::Held { was: tasks::Was::Closing(_), .. }
            | tasks::Phase::Ended(_) => true,
            tasks::Phase::Waiting
            | tasks::Phase::Active(_)
            | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => false,
        },
        None => true,
    }
}
fn form(kind: &tasks::MessageKind) -> Option<Form> {
    match kind {
        tasks::MessageKind::Question => Some(Form::Question),
        tasks::MessageKind::Answer { question } => Some(Form::Answer { question: *question }),
        tasks::MessageKind::Words => Some(Form::Words),
        tasks::MessageKind::Result(_)
        | tasks::MessageKind::Escalation { .. }
        | tasks::MessageKind::Proposal { .. }
        | tasks::MessageKind::ProposalDecision { .. }
        | tasks::MessageKind::SettingsDecision { .. }
        | tasks::MessageKind::FinishRequested { .. }
        | tasks::MessageKind::Amendment { .. }
        | tasks::MessageKind::Met { .. }
        | tasks::MessageKind::Notice { .. }
        | tasks::MessageKind::DeferralMet { .. }
        | tasks::MessageKind::Holding
        | tasks::MessageKind::HoldingReminder
        | tasks::MessageKind::HoldingMet
        | tasks::MessageKind::QuestionReminder { .. }
        | tasks::MessageKind::PassedQuestion { .. }
        | tasks::MessageKind::PassedAnswer { .. }
        | tasks::MessageKind::QuestionAnswered { .. }
        | tasks::MessageKind::QuestionOwed
        | tasks::MessageKind::NothingAwaited
        | tasks::MessageKind::QuestionEnded { .. }
        | tasks::MessageKind::Cadence { .. }
        | tasks::MessageKind::Timer { .. }
        | tasks::MessageKind::PersonStalled { .. }
        | tasks::MessageKind::EffectNotMade { .. }
        | tasks::MessageKind::News { .. } => None,
    }
}
