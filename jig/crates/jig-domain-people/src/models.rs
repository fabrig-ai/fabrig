//! A request's canonical original name context and tagged selectors (protocol/store/records.md, 1).
use crate::{Action, Amendment, Ask, Authority, Member, Operation, PartyIntent, PolicyChange};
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

/// Canonicalize the producers' ask selectors until they start sending acts.
pub fn remap_models(ask: &mut Ask, moved: &[u64; 64]) {
    match ask {
        Ask::Create { batch, .. } | Ask::Delegate { batch, .. } => members(batch, moved),
        Ask::Amend { amendment: value, .. } => amendment(value, moved),
        Ask::Propose { action, .. } => match action {
            Action::Batch(batch) => members(batch, moved),
            Action::Amend { amendment: value, .. } => amendment(value, moved),
            Action::Settings { .. } => {}
        },
        Ask::Compound { operations, .. } => {
            for at in 0..operations.len() {
                match operations.get_mut(at).expect("bounded operation") {
                    Operation::Amend { amendment: value, .. } => amendment(value, moved),
                    Operation::Cancel { .. }
                    | Operation::Move { .. }
                    | Operation::Release { .. }
                    | Operation::Message { .. }
                    | Operation::Stop { .. } => {}
                }
            }
        }
        Ask::ChangePolicy { change, .. } => match change {
            PolicyChange::Role(role) => authority(&mut role.authority, moved),
            PolicyChange::RoleSpend { .. }
            | PolicyChange::ProjectSpend { .. }
            | PolicyChange::Requirements { .. }
            | PolicyChange::Projections { .. }
            | PolicyChange::Permissions { .. }
            | PolicyChange::Templates { .. } => {}
        },
        Ask::RemoveProject { .. }
        | Ask::SetVisibility { .. }
        | Ask::Restore { .. }
        | Ask::Rename { .. }
        | Ask::MakeProject { .. }
        | Ask::ChangeSettings { .. }
        | Ask::PauseWorker { .. }
        | Ask::MoveToNewest { .. }
        | Ask::MarkSeen { .. }
        | Ask::Application { .. }
        | Ask::EditNote { .. }
        | Ask::MakeService { .. }
        | Ask::ReissueService { .. }
        | Ask::Adopt { .. }
        | Ask::Withdraw { .. }
        | Ask::Conclude { .. }
        | Ask::Stop { .. }
        | Ask::Cancel { .. }
        | Ask::Lift { .. }
        | Ask::Measure { .. }
        | Ask::Release { .. }
        | Ask::TakePerson { .. }
        | Ask::HandBackPerson { .. }
        | Ask::AnswerPerson { .. }
        | Ask::Move { .. }
        | Ask::DecideProposal { .. }
        | Ask::Talk { .. }
        | Ask::Leave { .. }
        | Ask::Say { .. }
        | Ask::AnswerQuestion { .. }
        | Ask::SetRoles { .. }
        | Ask::SetPool { .. }
        | Ask::DecideEscalation { .. }
        | Ask::AccountSignIn { .. }
        | Ask::AccountSignOut { .. }
        | Ask::AccountChange { .. } => {}
    }
}

/// Remap an admitted route's selectors. The retained intent keeps the original names and slots.
pub fn remap_intent_models(intent: &mut PartyIntent, moved: &[u64; 64]) {
    for at in 0..intent.ops.len() {
        remap_op(intent.ops.get_mut(at).expect("bounded operation"), moved);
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
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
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
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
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
