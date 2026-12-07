//! Supplied hold facts in the same words for task reads and change panels.
use super::{Parts, ShellCall, Text, document, next_step};
use crate::jig::{
    call::{Call, Value},
    rows,
};
use alloc::boxed::Box;
use jig_client::{contract as c, words::Word};
use skein_ui::phrases::Hole;

#[must_use]
pub fn summary(task: &c::Task, vocabulary: &dyn Parts) -> Box<[u8]> {
    let supplied = match task.hold.as_ref() {
        Some(hold) => hold.words.is_some(),
        None => false,
    };
    if budget(task.hold.as_deref()) && !supplied {
        return skein_lib::bytes::copy_of(b"Insufficient activation budget");
    }
    let mut measure = Text::measure();
    reason(task, vocabulary, &mut measure);
    let mut out = Text::writing_exact(measure);
    reason(task, vocabulary, &mut out);
    out.finish()
}

pub(crate) fn text(task: &c::Task, vocabulary: &dyn Parts, out: &mut Text) {
    if task.hold.is_none() {
        return;
    }
    out.put(b"held: ");
    reason(task, vocabulary, out);
    out.put(b"\nway out: ");
    way_out(task, vocabulary, out);
    out.put(b"\n");
}

pub fn way_out(task: &c::Task, vocabulary: &dyn Parts, out: &mut Text) {
    let hold = task.hold.as_ref().expect("supplied hold");
    let uncertain = hold.uncertain();
    if uncertain {
        out.put(b"check whether the effect happened before deciding to repeat it; ");
    } else {
        out.put(recovery(hold, vocabulary));
    }
    out.put(&release_command(vocabulary, task.chip.task, hold.revision().value, uncertain));
    if uncertain {
        out.put(b" (only to repeat the effect)");
    }
    out.put(b"; or cancel it: ");
    out.put(&next_step::print(
        vocabulary,
        rows::CANCEL_AT,
        &rows::CANCEL,
        &[(b"task", Value::Number(task.chip.task)), (b"reason", Value::Placeholder(b"REASON"))],
    ));
}

pub(super) fn release_call(task: u64, revision: Option<u64>, again: bool) -> Call {
    let hold = match revision {
        Some(value) => Value::Number(value),
        None => Value::Placeholder(b"REV"),
    };
    let mut call =
        next_step::call(rows::RELEASE_AT, &rows::RELEASE, 0, &[(b"task", Value::Number(task)), (b"hold", hold)]);
    if again {
        next_step::set(&mut call, &rows::RELEASE, b"again", Value::Switch);
    }
    call
}

pub(super) fn release_command(parts: &dyn Parts, task: u64, revision: u64, again: bool) -> Box<[u8]> {
    parts.print_call(&release_call(task, Some(revision), again), b"", ShellCall::Text)
}

pub(super) fn lift_command(parts: &dyn Parts, hold: u64, revision: u64) -> Box<[u8]> {
    let call = next_step::call(
        rows::LIFT_AT,
        &rows::LIFT,
        0,
        &[(b"hold", Value::Number(hold)), (b"rev", Value::Number(revision)), (b"with-tasks", Value::Switch)],
    );
    parts.print_call(&call, b"", ShellCall::Text)
}

fn recovery(hold: &c::ChipHold, vocabulary: &dyn Parts) -> &'static [u8] {
    match hold.reason {
        c::HoldCategory::Exceeded(value) if value.bound == c::Bound::Items => {
            b"reduce calls per response or raise agent.json's calls_per_response, then "
        }
        c::HoldCategory::Exceeded(_) => b"reduce the request or raise its configured allowance, then ",
        c::HoldCategory::Budget | c::HoldCategory::Waited => b"",
        c::HoldCategory::Deadline => b"amend the task's deadline, then ",
        c::HoldCategory::Effects | c::HoldCategory::EffectFailed => b"review and resolve the effects, then ",
        c::HoldCategory::Failures { .. } => vocabulary.failures_recovery(),
        c::HoldCategory::Stalled
        | c::HoldCategory::Dependency { .. }
        | c::HoldCategory::Stopped
        | c::HoldCategory::Placed { .. }
        | c::HoldCategory::Drift
        | c::HoldCategory::Uncertain { .. }
        | c::HoldCategory::HoldsWaited
        | c::HoldCategory::Circle
        | c::HoldCategory::ResourceUnavailable
        | c::HoldCategory::ResourceAccess
        | c::HoldCategory::PoolLost { .. }
        | c::HoldCategory::Procedure => b"resolve the reason, then ",
    }
}

fn budget(hold: Option<&c::ChipHold>) -> bool {
    if let Some(hold) = hold {
        return hold.reason == c::HoldCategory::Budget;
    }
    false
}

fn budget_reason(task: &c::Task, vocabulary: &dyn Parts, out: &mut Text) {
    let book = vocabulary.phrasebook(4096);
    let said = book
        .say(0, Word::hold(&c::HoldCategory::Budget).id(), &[Hole::Number(task.chip.task)])
        .expect("budget hold phrase");
    out.put(&said.text);
}

fn reason(task: &c::Task, vocabulary: &dyn Parts, out: &mut Text) {
    match task.hold.as_ref() {
        None => out.put(b"reason unavailable"),
        Some(hold) => {
            if let Some(words) = &hold.words {
                out.put(words.bytes());
                if words.cut {
                    out.put(b"...");
                }
            } else if budget(task.hold.as_deref()) {
                budget_reason(task, vocabulary, out);
            } else {
                owner(&hold.reason, out);
            }
            if let Some(source) = &hold.source {
                out.put(b"; source: ");
                vocabulary.owner_part(source, out);
            }
        }
    }
}

fn owner(reason: &c::HoldCategory, out: &mut Text) {
    let number = match reason {
        c::HoldCategory::Exceeded(value) if value.bound != c::Bound::History => Some(value.value),
        c::HoldCategory::Dependency { task } => Some(*task),
        c::HoldCategory::Uncertain { entry } => Some(*entry),
        c::HoldCategory::PoolLost { pool } => Some(*pool),
        c::HoldCategory::Exceeded(_)
        | c::HoldCategory::Failures { .. }
        | c::HoldCategory::Stalled
        | c::HoldCategory::Stopped
        | c::HoldCategory::Placed { .. }
        | c::HoldCategory::Drift
        | c::HoldCategory::Effects
        | c::HoldCategory::EffectFailed
        | c::HoldCategory::Budget
        | c::HoldCategory::Deadline
        | c::HoldCategory::Waited
        | c::HoldCategory::HoldsWaited
        | c::HoldCategory::Circle
        | c::HoldCategory::ResourceUnavailable
        | c::HoldCategory::ResourceAccess
        | c::HoldCategory::Procedure => None,
    };
    let holes: Box<[_]> = match number {
        Some(n) => Box::new([Hole::Number(n)]),
        None => Box::new([]),
    };
    let book = document::phrasebook(4096);
    let said = book.say(0, Word::hold(reason).id(), &holes).expect("hold phrase");
    out.put(said.text.strip_prefix(b"Held: ").unwrap_or(&said.text));
    match reason {
        c::HoldCategory::Placed { hold } => {
            out.put(b" ");
            out.number(*hold);
        }
        c::HoldCategory::Failures { class } => {
            out.put(b": ");
            out.put(match class {
                c::HoldFailure::Transient => b"transient failures",
                c::HoldFailure::Permanent => b"permanent failures",
                c::HoldFailure::Run => b"run failures",
                c::HoldFailure::Agent => b"agent failures",
                c::HoldFailure::Lost => b"lost runs",
                c::HoldFailure::Invalid => b"invalid results",
                c::HoldFailure::Infrastructure => b"infrastructure failures",
            });
        }
        c::HoldCategory::Exceeded(_)
        | c::HoldCategory::Stalled
        | c::HoldCategory::Dependency { .. }
        | c::HoldCategory::Stopped
        | c::HoldCategory::Drift
        | c::HoldCategory::Effects
        | c::HoldCategory::EffectFailed
        | c::HoldCategory::Uncertain { .. }
        | c::HoldCategory::Budget
        | c::HoldCategory::Deadline
        | c::HoldCategory::Waited
        | c::HoldCategory::HoldsWaited
        | c::HoldCategory::Circle
        | c::HoldCategory::ResourceUnavailable
        | c::HoldCategory::ResourceAccess
        | c::HoldCategory::PoolLost { .. }
        | c::HoldCategory::Procedure => {}
    }
}
