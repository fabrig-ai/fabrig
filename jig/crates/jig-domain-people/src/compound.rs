//! A compound carries the same bounded task operations as standalone asks.
use crate::{LimitKind, Limits, Refusal};
use jig_domain_contract::ops::{Amending, MessageKind, Op};
use skein_lib::len_u64;

/// Whether an offered party operation can be staged in one atomic compound.
pub(crate) fn allowed(op: &Op) -> bool {
    match op {
        Op::Cancel { .. }
        | Op::Move { .. }
        | Op::Amend { change: Amending::People { .. }, .. }
        | Op::Release { .. }
        | Op::Message { kind: MessageKind::Words, .. }
        | Op::Stop { .. } => true,
        Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Measure { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => false,
    }
}

/// Compare sizes before inspecting a compound member's fields and words.
pub(crate) fn oversized(limits: &Limits, op: &Op) -> Option<Refusal> {
    let (bytes, maximum, which) = if let Op::Cancel { reason, .. }
    | Op::Move { reason, .. }
    | Op::Stop { reason, .. }
    | Op::Message { words: reason, .. } = op
    {
        (Some(len_u64(reason.len())), limits.words, LimitKind::Words)
    } else if let Op::Amend { change: Amending::People { amendment, .. }, .. } = op {
        (crate::amendment_bytes(amendment), limits.amendment_bytes, LimitKind::Spec)
    } else {
        return None;
    };
    if let Some(bytes) = bytes
        && bytes <= u64::from(maximum)
    {
        return None;
    }
    Some(Refusal::Limit { which })
}
