//! A party's batch (domain/tasks/README.md, sections 3 and 4).
use crate::Parameter;
use alloc::boxed::Box;
pub use jig_domain_contract::ops::party::{
    Action, Closer, Contract, Deadline, Dependency, EndedBy, FieldRule, Flags, Given, Member, Retention, TaskExecutor,
    Verdict,
};
pub use jig_domain_contract::procedures::Budget;
pub use jig_domain_contract::recipes::Symbol;
use skein_lib::length::len_u64;

pub(crate) fn invalid(limits: &crate::Limits, batch: &[Member]) -> crate::LimitKind {
    if batch.is_empty() {
        crate::LimitKind::Empty
    } else if batch.len() > skein_lib::length::usize_of(limits.batch) {
        crate::LimitKind::Batch
    } else {
        crate::LimitKind::Words
    }
}

/// Checked owned payload, excluding the inline member.
#[must_use]
pub fn member_bytes(member: &Member) -> Option<u64> {
    let mut total = crate::authority_bytes(&member.authority)?.checked_add(len_u64(member.words.len()))?;
    if let Some(reference) = &member.charter {
        total = total.checked_add(reference.owned_bytes()?)?;
    }
    total = total
        .checked_add(len_u64(member.parameters.len()).checked_mul(u64::try_from(size_of::<Parameter>()).ok()?)?)?;
    total = total
        .checked_add(len_u64(member.dependencies.len()).checked_mul(u64::try_from(size_of::<Dependency>()).ok()?)?)?;
    total = total.checked_add(len_u64(member.inputs.len()).checked_mul(8)?)?;
    let mut named = member.authority.clone();
    named.grants.clone_from(&member.named);
    named.delegation.kinds = Box::new([]);
    named.note_resources = Box::new([]);
    total = total.checked_add(crate::authority_bytes(&named)?)?;
    total = total.checked_add(crate::llm_bytes(member.llm.as_ref())?)?;
    total = total.checked_add(len_u64(member.symbols.len()).checked_mul(u64::try_from(size_of::<Symbol>()).ok()?)?)?;
    for parameter in &member.parameters {
        match parameter {
            Parameter::Bytes { value, .. } => total = total.checked_add(len_u64(value.len()))?,
            Parameter::Number { .. } | Parameter::Resource { .. } => {}
        }
    }
    match &member.contract {
        Contract::Report { .. } | Contract::Change { .. } => {}
        Contract::Verdict { choices } => {
            total =
                total.checked_add(len_u64(choices.len()).checked_mul(u64::try_from(size_of::<Verdict>()).ok()?)?)?;
            for choice in choices {
                total = total.checked_add(
                    len_u64(choice.fields.len()).checked_mul(u64::try_from(size_of::<FieldRule>()).ok()?)?,
                )?;
                for field in &choice.fields {
                    total = total.checked_add(len_u64(field.name.len()))?;
                }
            }
        }
    }
    Some(total)
}
pub(crate) fn valid(limits: &crate::Limits, batch: &[Member]) -> bool {
    if batch.is_empty() || batch.len() > skein_lib::length::usize_of(limits.batch) {
        return false;
    }
    for member in batch {
        if member.words.len() > skein_lib::length::usize_of(limits.spec_bytes)
            || !crate::llm::valid(member.llm.as_ref())
        {
            return false;
        }
        match member_bytes(member) {
            Some(bytes) if bytes <= u64::from(limits.amendment_bytes) => {}
            Some(_) | None => return false,
        }
    }
    true
}

/// Ending authority fits its executor and conversation (jig/docs/design/domain/tasks/lifecycle-endings.md, 2 and 3).
#[must_use]
pub fn shaped(member: &Member) -> bool {
    let gathering = match member.executor {
        TaskExecutor::Procedure { connector, code } => connector == u16::MAX && code == 2,
        TaskExecutor::Agent { .. } | TaskExecutor::Person(_) => false,
    };
    if gathering {
        let ending = match member.flags.ended_by {
            EndedBy::Requester | EndedBy::Closer(_) => true,
            EndedBy::Result | EndedBy::Standing => false,
        };
        return ending
            && !member.flags.conversation
            && member.dependencies.is_empty()
            && match member.contract {
                Contract::Report { .. } => true,
                Contract::Verdict { .. } | Contract::Change { .. } => false,
            };
    }
    if member.flags.ended_by == EndedBy::Result {
        return true;
    }
    let agent = match member.executor {
        TaskExecutor::Agent { .. } => true,
        TaskExecutor::Person(_) | TaskExecutor::Procedure { .. } => false,
    };
    match member.flags.ended_by {
        EndedBy::Result => true,
        EndedBy::Requester => member.flags.conversation && agent,
        EndedBy::Closer(_) => !member.flags.conversation && agent,
        EndedBy::Standing => !member.flags.conversation && agent && member.tracked.is_none(),
    }
}
