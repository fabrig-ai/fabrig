//! Owned payload of the party requests added by jig's batch and compound vocabulary.
use alloc::boxed::Box;
use jig_domain_contract::ops::{Amending, Batch, NotePlace, Op, Proposed};
use jig_domain_people as people;

pub(super) fn batch(batch: &[people::Member]) -> Option<u64> {
    let mut bytes = skein_lib::len_u64(batch.len()).checked_mul(u64::try_from(size_of::<people::Member>()).ok()?)?;
    for member in batch {
        bytes = bytes.checked_add(people::member_bytes(member)?)?;
    }
    Some(bytes)
}

pub(super) fn intent(intent: &people::PartyIntent) -> Option<u64> {
    // Only a compound charges for the operation slots, even when it has one operation.
    let mut bytes = if intent.compound {
        u64::from(intent.ops.len()).checked_mul(u64::try_from(size_of::<Op>()).ok()?)?
    } else {
        0
    };
    for op in &intent.ops {
        bytes = bytes.checked_add(operation(op)?)?;
    }
    Some(bytes)
}

#[expect(clippy::too_many_lines, reason = "one sizing match covers the retained party operation forms")]
fn operation(op: &Op) -> Option<u64> {
    match op {
        Op::AccountChange { change, .. } => {
            use jig_domain_people::AccountChange;
            match change {
                AccountChange::LoginProgram { name, .. } | AccountChange::DeclareProgram { name, .. } => {
                    Some(skein_lib::len_u64(name.len()))
                }
                AccountChange::SetUses { uses, .. } => skein_lib::len_u64(uses.as_deref().unwrap_or_default().len())
                    .checked_mul(u64::try_from(size_of::<jig_domain_people::Use>()).ok()?),
                AccountChange::ReadLists { .. }
                | AccountChange::CancelLogin { .. }
                | AccountChange::LoginEnded { .. }
                | AccountChange::CheckProgram { .. }
                | AccountChange::FinishSignIn { .. }
                | AccountChange::AddKey { .. }
                | AccountChange::ReplaceKey { .. }
                | AccountChange::RemoveKey { .. }
                | AccountChange::Resume { .. }
                | AccountChange::Remove { .. }
                | AccountChange::MoveAccount { .. }
                | AccountChange::MoveSource { .. }
                | AccountChange::MoveOut { .. }
                | AccountChange::Written { .. }
                | AccountChange::MoveIn { .. } => Some(0),
            }
        }
        Op::Create { batch: Batch::People(members) } | Op::Delegate { batch: members, .. } => batch(members),
        Op::Propose { proposed: Proposed::Batch(Batch::People(members)), reason, .. } => {
            batch(members)?.checked_add(skein_lib::len_u64(reason.len()))
        }
        Op::Restore { reason, .. }
        | Op::Move { reason, .. }
        | Op::Cancel { reason, .. }
        | Op::Stop { reason, .. }
        | Op::Propose { proposed: Proposed::Settings { .. }, reason, .. } => Some(skein_lib::len_u64(reason.len())),
        Op::Propose { proposed: Proposed::Amend { amendment, .. }, reason, .. } => {
            jig_domain_people::amendment_bytes(amendment)?.checked_add(skein_lib::len_u64(reason.len()))
        }
        Op::EditNote { place, change, .. } => {
            let NotePlace::People(scope) = place.as_ref() else { return None };
            let scope_bytes = match scope {
                jig_domain_people::NoteScope::Deployment
                | jig_domain_people::NoteScope::Project
                | jig_domain_people::NoteScope::Goal { .. }
                | jig_domain_people::NoteScope::Party { .. } => 0,
                jig_domain_people::NoteScope::Resources { pattern, .. } => {
                    let mut bytes = skein_lib::len_u64(pattern.segments.len())
                        .checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?;
                    for segment in &pattern.segments {
                        bytes = bytes.checked_add(skein_lib::len_u64(segment.len()))?;
                    }
                    let last = match &pattern.last {
                        jig_domain_people::Last::Exact(bytes) | jig_domain_people::Last::Open(bytes) => bytes.len(),
                    };
                    bytes.checked_add(u64::try_from(last).ok()?)?
                }
            };
            let change_bytes = match change.as_ref() {
                jig_domain_people::NoteChange::Correct { description, body, references, .. } => {
                    skein_lib::len_u64(description.len())
                        .checked_add(skein_lib::len_u64(body.len()))?
                        .checked_add(skein_lib::len_u64(references.len()).checked_mul(8)?)?
                }
                jig_domain_people::NoteChange::Delete { .. } => 0,
            };
            scope_bytes
                .checked_add(change_bytes)?
                .checked_add(u64::try_from(size_of::<NotePlace>()).ok()?)?
                .checked_add(u64::try_from(size_of::<people::NoteChange>()).ok()?)
        }
        Op::MakeProject { name, .. } | Op::Rename { name, .. } => Some(skein_lib::len_u64(name.len())),
        Op::ChangeSettings { projects, .. } => skein_lib::len_u64(projects.len()).checked_mul(4),
        Op::MakeService { name, .. } => Some(skein_lib::len_u64(name.len())),
        Op::Adopt { adoption, .. } => super::adoption_bytes(adoption),
        Op::SetRoles { holdings, .. } => {
            skein_lib::len_u64(holdings.len()).checked_mul(u64::try_from(size_of::<jig_domain_people::Holding>()).ok()?)
        }
        Op::Amend { change: Amending::People { amendment, .. }, .. } => {
            u64::try_from(size_of::<people::Amendment>()).ok()?.checked_add(people::amendment_bytes(amendment)?)
        }
        Op::ChangePolicy { change, .. } => jig_domain_people::policy_change_bytes(change),
        Op::Talk { words, .. } | Op::Message { words, .. } => Some(skein_lib::len_u64(words.len())),
        Op::Leave { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::ReissueService { .. }
        | Op::Withdraw { .. }
        | Op::Seen { .. }
        | Op::Application { .. }
        | Op::TakePerson { .. }
        | Op::SetPool { .. }
        | Op::HandBackPerson { .. }
        | Op::Conclude { .. }
        | Op::Lift { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. } => Some(0),
        Op::AnswerPerson { result, .. } => match result {
            jig_domain_people::PersonResult::Report { words }
            | jig_domain_people::PersonResult::Verdict { words, .. } => Some(skein_lib::len_u64(words.len())),
            jig_domain_people::PersonResult::Failure { reason } => Some(skein_lib::len_u64(reason.len())),
            jig_domain_people::PersonResult::Approved { state, words } => {
                skein_lib::len_u64(state.len()).checked_add(match words {
                    Some(words) => skein_lib::len_u64(words.len()),
                    None => 0,
                })
            }
        },
        Op::DecideEscalation { decision, .. } => Some(super::decision_bytes(decision)),
        Op::DecideProposal { decision, .. } => match decision {
            jig_domain_people::ProposalDecision::Accept | jig_domain_people::ProposalDecision::Pass => Some(0),
            jig_domain_people::ProposalDecision::Reject { reason } => Some(skein_lib::len_u64(reason.len())),
        },
        Op::Create { batch: Batch::Tasks(_) }
        | Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::Propose {
            proposed: Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_), ..
        }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::Close { .. } => None,
    }
}
