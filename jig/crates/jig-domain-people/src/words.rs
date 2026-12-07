//! Party words are UTF-8 at request admission (client/domain/contract/documents.md, 3).
use crate::{EscalationDecision, NoteChange, PersonResult, ProposalDecision};
use jig_domain_contract::ops::{Amending, Batch, Op, Proposed};
use skein_lib::bytes::is_utf8;

pub(crate) fn valid(op: &Op) -> bool {
    match op {
        Op::Talk { words, .. } | Op::Message { words, .. } | Op::AskAbove { words, .. } => is_utf8(words),
        Op::Propose { proposed: Proposed::Batch(Batch::People(batch)), reason, .. } => {
            is_utf8(reason) && batch_words(batch)
        }
        Op::Create { batch: Batch::People(batch) } | Op::Delegate { batch, .. } => batch_words(batch),
        Op::MakeService { name, .. } => is_utf8(name),
        Op::Restore { reason, .. }
        | Op::Propose { proposed: Proposed::Settings { .. }, reason, .. }
        | Op::Move { reason, .. }
        | Op::Cancel { reason, .. }
        | Op::Stop { reason, .. } => is_utf8(reason),
        Op::DecideEscalation { decision, .. } => match decision {
            EscalationDecision::Reject { reason } => is_utf8(reason),
            EscalationDecision::Release | EscalationDecision::Pass => true,
        },
        Op::DecideProposal { decision, .. } => match decision {
            ProposalDecision::Reject { reason } => is_utf8(reason),
            ProposalDecision::Accept | ProposalDecision::Pass => true,
        },
        Op::AnswerPerson { result, .. } => match result {
            PersonResult::Report { words } | PersonResult::Verdict { words, .. } => is_utf8(words),
            PersonResult::Failure { reason } => is_utf8(reason),
            PersonResult::Approved { words, .. } => match words {
                Some(words) => is_utf8(words),
                None => true,
            },
        },
        Op::EditNote { change, .. } => match change.as_ref() {
            NoteChange::Correct { description, body, .. } => is_utf8(description) && is_utf8(body),
            NoteChange::Delete { .. } => true,
        },
        Op::Propose { proposed: Proposed::Amend { amendment, .. }, reason, .. } => {
            is_utf8(reason) && amendment_words(amendment)
        }
        Op::Amend { change: Amending::People { amendment, .. }, .. } => amendment_words(amendment),
        Op::ReissueService { .. }
        | Op::Seen { .. }
        | Op::Application { .. }
        | Op::Adopt { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::Conclude { .. }
        | Op::Lift { .. }
        | Op::Leave { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::SetRoles { .. }
        | Op::ChangePolicy { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::SetPool { .. }
        | Op::Withdraw { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. } => true,
        Op::Create { batch: Batch::Tasks(_) }
        | Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::Propose {
            proposed: Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_), ..
        }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => false,
    }
}

pub(super) fn batch_words(batch: &[crate::Member]) -> bool {
    for member in batch {
        if !is_utf8(&member.words) {
            return false;
        }
        for parameter in &member.parameters {
            match parameter {
                crate::Parameter::Bytes { value, .. } => {
                    if !is_utf8(value) {
                        return false;
                    }
                }
                crate::Parameter::Number { .. } | crate::Parameter::Resource { .. } => {}
            }
        }
    }
    true
}

pub(super) fn amendment_words(amendment: &crate::Amendment) -> bool {
    if !is_utf8(&amendment.reason) {
        return false;
    }
    if let Some(instructions) = &amendment.instructions
        && !is_utf8(instructions)
    {
        return false;
    }
    if let Some(spec) = &amendment.spec {
        if !is_utf8(&spec.words) {
            return false;
        }
        for parameter in &spec.parameters {
            match parameter {
                crate::Parameter::Bytes { value, .. } => {
                    if !is_utf8(value) {
                        return false;
                    }
                }
                crate::Parameter::Number { .. } | crate::Parameter::Resource { .. } => {}
            }
        }
    }
    true
}
