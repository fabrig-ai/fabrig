//! Person amendment payloads (domain/people/acts.md, 1; domain/tasks/changes.md).
//! People retains these only with keyed requests. The root translates them to
//! tasks and checks current policy; this child never sees task records.
use alloc::boxed::Box;
use core::mem::size_of;
pub use jig_domain_contract::ops::party::{
    AddressChange, Amendment, Authority, Delegation, Executor, Grant, Last, Parameter, Pattern, PersonAddress,
    ResourceScope, ResultsWake, Spec, Tracking, WakePolicy, WakeRule,
};
use skein_lib::length::len_u64;

/// Checked owned payload size of one amendment, excluding fixed inline fields.
#[must_use]
pub fn amendment_bytes(amendment: &Amendment) -> Option<u64> {
    let mut total = len_u64(amendment.reason.len());
    if let Some(name) = &amendment.name {
        total = total.checked_add(len_u64(name.len()))?;
    }
    if let Some(instructions) = &amendment.instructions {
        total = total.checked_add(len_u64(instructions.len()))?;
    }
    if let Some(spec) = &amendment.spec {
        total = total.checked_add(len_u64(spec.words.len()))?;
        total = total
            .checked_add(len_u64(spec.parameters.len()).checked_mul(u64::try_from(size_of::<Parameter>()).ok()?)?)?;
        total = total.checked_add(len_u64(spec.inputs.len()).checked_mul(8)?)?;
        for parameter in &spec.parameters {
            match parameter {
                Parameter::Bytes { value, .. } => total = total.checked_add(len_u64(value.len()))?,
                Parameter::Number { .. } | Parameter::Resource { .. } => {}
            }
        }
    }
    if let Some(dependencies) = &amendment.dependencies {
        total = total.checked_add(len_u64(dependencies.len()).checked_mul(8)?)?;
    }
    if let Some(authority) = &amendment.authority {
        total = total.checked_add(authority_bytes(authority)?)?;
    }
    total = total.checked_add(crate::llm_bytes(amendment.llm.as_ref())?)?;
    Some(total)
}

/// Checked deep-byte size of a person's authority value.
#[must_use]
pub fn authority_bytes(authority: &Authority) -> Option<u64> {
    let mut total = len_u64(authority.grants.len()).checked_mul(u64::try_from(size_of::<Grant>()).ok()?)?;
    total = total.checked_add(
        len_u64(authority.note_resources.len()).checked_mul(u64::try_from(size_of::<ResourceScope>()).ok()?)?,
    )?;
    total = total.checked_add(
        len_u64(authority.delegation.kinds.len()).checked_mul(u64::try_from(size_of::<Executor>()).ok()?)?,
    )?;
    for grant in &authority.grants {
        total = total.checked_add(
            len_u64(grant.pattern.segments.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?;
        for segment in &grant.pattern.segments {
            total = total.checked_add(len_u64(segment.len()))?;
        }
        total = total.checked_add(match &grant.pattern.last {
            Last::Exact(word) | Last::Open(word) => len_u64(word.len()),
        })?;
    }
    for scope in &authority.note_resources {
        total = total.checked_add(
            len_u64(scope.pattern.segments.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?;
        for segment in &scope.pattern.segments {
            total = total.checked_add(len_u64(segment.len()))?;
        }
        total = total.checked_add(match &scope.pattern.last {
            Last::Exact(word) | Last::Open(word) => len_u64(word.len()),
        })?;
    }
    Some(total)
}

pub(crate) fn valid(limits: &crate::Limits, amendment: &Amendment) -> bool {
    amendment.reason.len() <= skein_lib::length::usize_of(limits.words)
        && crate::llm::valid(amendment.llm.as_ref())
        && match amendment_bytes(amendment) {
            Some(bytes) => bytes <= u64::from(limits.amendment_bytes),
            None => false,
        }
}
