//! Texts carried by a work's held recipes and its refusal replies.
use super::{Refusal, Unresolved, WorkValues};
use crate::WORK_LANDING;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, bytes};
use temper_protocol_temper_dir as method;

pub fn landing_values(parameters: &[tasks::Parameter]) -> Result<WorkValues, Refusal> {
    for parameter in parameters {
        if let tasks::Parameter::Bytes { name: WORK_LANDING, value } = parameter {
            let Ok(landing) = method::read_landing(value) else {
                return Err(words(b"the work's retained landing values no longer read"));
            };
            return Ok(WorkValues {
                ci: landing.ci,
                up_to_date: landing.up_to_date,
                approvals: landing.approvals,
                ..WorkValues::EMPTY
            });
        }
    }
    Err(words(b"the work has no retained landing values"))
}

#[must_use]
pub fn move_words(why: &tasks::MoveRefusal) -> Box<[u8]> {
    match why {
        tasks::MoveRefusal::Stale => b"the work is already at this revision or a newer one".as_slice().into(),
        tasks::MoveRefusal::Unknown => b"the work no longer runs".as_slice().into(),
        tasks::MoveRefusal::Missing(name) => {
            bytes::concat(&[b"the new way lacks the work's live recipe `", name, b"`"])
        }
        tasks::MoveRefusal::Invalid(fault) => match &fault.recipe {
            Some(name) => bytes::concat(&[b"the new way has an invalid recipe `", name, b"`"]),
            None => b"the new way's recipes are not valid".as_slice().into(),
        },
    }
}

#[must_use]
pub fn words(value: &[u8]) -> Refusal {
    Refusal::Words(value.into())
}

#[must_use]
pub fn bounded_text(words: Box<[u8]>, limit: usize) -> Box<[u8]> {
    if !bytes::is_utf8(&words) {
        return bytes::utf8_replaced(words.get(..words.len().min(limit)).expect("prefix within words"));
    }
    if words.len() > limit {
        return bytes::utf8_prefix(&words, limit).into();
    }
    words
}

#[must_use]
pub fn unresolved(why: Unresolved) -> Box<[u8]> {
    match why {
        Unresolved::NoCharter(name) => {
            bytes::concat(&[b"the way does not resolve: charter `", &name, b"` isn't offered"])
        }
        Unresolved::TooLarge => b"the way does not resolve: its record is too large".as_slice().into(),
        Unresolved::Approval(approval) => bytes::concat(&[
            b"the way does not resolve: invalid approval for role ",
            Decimal::of(u64::from(approval.role)).as_bytes(),
        ]),
    }
}

#[must_use]
pub fn tool_refusal_words(why: Refusal) -> Box<[u8]> {
    match why {
        Refusal::NotOffered(words) | Refusal::NotFitting(words) | Refusal::Approval(words) | Refusal::Words(words) => {
            words
        }
        Refusal::Unread => b"the project's way has not been read yet".as_slice().into(),
        Refusal::Unresolved(why) => unresolved(why),
        Refusal::Damaged { fault, .. } => {
            bytes::concat(&[b"the way does not resolve: ", &super::offers::fault_words(&fault)])
        }
        Refusal::Core(_) => b"this task cannot start work in the project".as_slice().into(),
    }
}
