//! A request's canonical original name context and tagged selectors (protocol/store/records.md, 1).
use crate::{Amendment, Authority, Member, PartyIntent, PolicyChange};
use alloc::boxed::Box;
pub use jig_domain_contract::ops::party::Models;
use jig_domain_contract::ops::{Amending, Batch, Op, Proposed};

use crate::MODELS;
pub const MODEL_NAME_BYTES: u32 = 4_096;
/// The most bytes in a configured model's description (protocol/limits.md).
pub const MODEL_DESCRIPTION_BYTES: u32 = 512;

#[must_use]
/// Protocols validate UTF-8; the domain checks count, lengths and canonical byte order.
pub fn valid_model_names(names: &[Box<[u8]>]) -> bool {
    if names.len() > skein_lib::length::usize_of(MODELS) {
        return false;
    }
    for (at, name) in names.iter().enumerate() {
        if name.is_empty() || name.len() > skein_lib::length::usize_of(MODEL_NAME_BYTES) {
            return false;
        }
        for earlier in names.iter().take(at) {
            if earlier >= name {
                return false;
            }
        }
    }
    true
}

fn authority(value: &mut Authority, moved: &[u64; 64]) {
    if let Some(models) = value.models {
        value.models = Some(models.remap(moved));
    }
}
fn amendment(value: &mut Amendment, moved: &[u64; 64]) {
    if let Some(value) = &mut value.authority {
        authority(value, moved);
    }
}
fn members(values: &mut [Member], moved: &[u64; 64]) {
    for value in values {
        authority(&mut value.authority, moved);
    }
}

/// Remap selectors to the slots of the supplied model names.
pub fn remap_operation_models(ops: &mut skein_lib::List<Op>, moved: &[u64; 64]) {
    for at in 0..ops.len() {
        remap_op(ops.get_mut(at).expect("bounded operation"), moved);
    }
}

fn remap_op(op: &mut Op, moved: &[u64; 64]) {
    match op {
        Op::Create { batch: Batch::People(batch) } | Op::Delegate { batch, .. } => members(batch, moved),
        Op::Amend { change: Amending::People { amendment: value, .. }, .. } => amendment(value, moved),
        Op::Propose { proposed, .. } => match proposed {
            Proposed::Batch(Batch::People(batch)) => members(batch, moved),
            Proposed::Amend { amendment: value, .. } => amendment(value, moved),
            Proposed::Settings { .. }
            | Proposed::Batch(Batch::Tasks(_))
            | Proposed::Goal { .. }
            | Proposed::Task(_) => {}
        },
        Op::ChangePolicy { change, .. } => match change {
            PolicyChange::Role(role) => authority(&mut role.authority, moved),
            PolicyChange::RoleSpend { .. }
            | PolicyChange::ProjectSpend { .. }
            | PolicyChange::Requirements { .. }
            | PolicyChange::Projections { .. }
            | PolicyChange::Permissions { .. }
            | PolicyChange::Templates { .. } => {}
        },
        Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::Restore { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Seen { .. }
        | Op::Application { .. }
        | Op::EditNote { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::Adopt { .. }
        | Op::Withdraw { .. }
        | Op::Conclude { .. }
        | Op::Stop { .. }
        | Op::Cancel { .. }
        | Op::Lift { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Move { .. }
        | Op::DecideProposal { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::DecideEscalation { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::Create { batch: Batch::Tasks(_) }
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
        | Op::Close { .. } => {}
    }
}

/// Named references and explicit presence are independent: ALL and NONE both select explicitly.
struct Selectors {
    bits: u64,
    any: bool,
}

impl Selectors {
    fn authority(&mut self, value: &Authority) {
        match value.models {
            Some(Models::Named(bits)) => {
                self.bits |= bits;
                self.any = true;
            }
            Some(Models::All) => self.any = true,
            None => {}
        }
    }
    fn amendment(&mut self, value: &Amendment) {
        if let Some(authority) = &value.authority {
            self.authority(authority);
        }
    }
    fn members(&mut self, values: &[Member]) {
        for value in values {
            self.authority(&value.authority);
        }
    }
}

fn selectors(intent: &PartyIntent) -> Selectors {
    let mut selected = Selectors { bits: 0, any: false };
    for op in &intent.ops {
        select_op(&mut selected, op);
    }
    selected
}

fn select_op(selected: &mut Selectors, op: &Op) {
    match op {
        Op::Create { batch: Batch::People(batch) } | Op::Delegate { batch, .. } => selected.members(batch),
        Op::Amend { change: Amending::People { amendment, .. }, .. } => selected.amendment(amendment),
        Op::Propose { proposed, .. } => match proposed {
            Proposed::Batch(Batch::People(batch)) => selected.members(batch),
            Proposed::Amend { amendment, .. } => selected.amendment(amendment),
            Proposed::Settings { .. }
            | Proposed::Batch(Batch::Tasks(_))
            | Proposed::Goal { .. }
            | Proposed::Task(_) => {}
        },
        Op::ChangePolicy { change, .. } => match change {
            PolicyChange::Role(role) => selected.authority(&role.authority),
            PolicyChange::RoleSpend { .. }
            | PolicyChange::ProjectSpend { .. }
            | PolicyChange::Requirements { .. }
            | PolicyChange::Projections { .. }
            | PolicyChange::Permissions { .. }
            | PolicyChange::Templates { .. } => {}
        },
        Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::Restore { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Seen { .. }
        | Op::Application { .. }
        | Op::EditNote { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::Adopt { .. }
        | Op::Withdraw { .. }
        | Op::Conclude { .. }
        | Op::Stop { .. }
        | Op::Cancel { .. }
        | Op::Lift { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Move { .. }
        | Op::DecideProposal { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::DecideEscalation { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::Create { batch: Batch::Tasks(_) }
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
        | Op::Close { .. } => {}
    }
}

/// The original context contains exactly the names referenced by frozen selectors.
#[must_use]
pub fn valid_model_context(intent: &PartyIntent, names: &[Box<[u8]>]) -> bool {
    if !valid_model_names(names) {
        return false;
    }
    let mask = u64::MAX
        .checked_shr(u32::try_from(64_usize.checked_sub(names.len()).expect("bounded context")).expect("bounded names"))
        .unwrap_or(0);
    selectors(intent).bits == mask
}

/// Application parts have no model-name carrier; explicit selectors need that capability.
pub(crate) fn has_model_selector(intent: &PartyIntent) -> bool {
    selectors(intent).any
}
