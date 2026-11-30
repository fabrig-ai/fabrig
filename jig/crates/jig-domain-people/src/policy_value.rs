//! Owner policy amendments and committed snapshots (domain/people/acts.md,
//! section 2; domain/authority.md, sections 6 and 10). The people child
//! retains requests by key; the root checks and applies these values.

use crate::{Authority, Last};
use alloc::boxed::Box;
use core::mem::size_of;
pub use jig_domain_contract::effects::Judge;
pub use jig_domain_contract::ops::party::{Guard, PermissionRole, PolicyChange, PolicyRole, Requirement};
use skein_lib::length::len_u64;

/// Whole project policy saved as one full committed value.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PolicyValue {
    pub ceiling: Authority,
    pub escalation_role: Option<u32>,
    pub period_spend: u64,
    /// Grants for goal projection writes.
    pub projections: Box<[crate::Grant]>,
    pub roles: Box<[PolicyRole]>,
    pub requirements: Box<[Requirement]>,
    pub permissions: Box<[PermissionRole]>,
    pub templates: Box<[crate::TemplateOverride]>,
}

/// Checked deep-byte size of one owner policy payload.
#[must_use]
pub fn policy_bytes(policy: &PolicyValue) -> Option<u64> {
    let mut total = len_u64(policy.roles.len()).checked_mul(u64::try_from(size_of::<PolicyRole>()).ok()?)?;
    total = total.checked_add(crate::authority_bytes(&policy.ceiling)?)?;
    total = total.checked_add(u64::try_from(size_of::<Authority>()).ok()?)?;
    total = total.checked_add(u64::try_from(size_of::<Option<u32>>()).ok()?)?;
    for role in &policy.roles {
        total = total.checked_add(crate::authority_bytes(&role.authority)?)?;
    }
    total = total.checked_add(grants_bytes(&policy.projections)?)?;
    total = total.checked_add(requirements_bytes(&policy.requirements)?)?;
    total = total.checked_add(templates_bytes(&policy.templates)?)?;
    total.checked_add(len_u64(policy.permissions.len()).checked_mul(u64::try_from(size_of::<PermissionRole>()).ok()?)?)
}

/// Checked deep-byte size of system-neutral requirements.
#[must_use]
pub fn requirements_bytes(requirements: &[Requirement]) -> Option<u64> {
    let mut total = len_u64(requirements.len()).checked_mul(u64::try_from(size_of::<Requirement>()).ok()?)?;
    for requirement in requirements {
        let pattern = &requirement.pattern;
        total = total
            .checked_add(len_u64(pattern.segments.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?)?;
        for segment in &pattern.segments {
            total = total.checked_add(len_u64(segment.len()))?;
        }
        total = total.checked_add(match &pattern.last {
            Last::Exact(word) | Last::Open(word) => len_u64(word.len()),
        })?;
    }
    Some(total)
}

/// Checked deep-byte size of one keyed amendment.
#[must_use]
pub fn policy_change_bytes(change: &PolicyChange) -> Option<u64> {
    match change {
        PolicyChange::ProjectSpend { .. } | PolicyChange::RoleSpend { .. } => Some(0),
        PolicyChange::Templates { overrides } => templates_bytes(overrides),
        PolicyChange::Projections { grants } => grants_bytes(grants),
        PolicyChange::Role(role) => crate::authority_bytes(&role.authority),
        PolicyChange::Requirements { requirements } => requirements_bytes(requirements),
        PolicyChange::Permissions { mappings } => {
            len_u64(mappings.len()).checked_mul(u64::try_from(size_of::<PermissionRole>()).ok()?)
        }
    }
}

fn grants_bytes(grants: &[crate::Grant]) -> Option<u64> {
    let mut total = len_u64(grants.len()).checked_mul(u64::try_from(size_of::<crate::Grant>()).ok()?)?;
    for grant in grants {
        total = total.checked_add(
            len_u64(grant.pattern.segments.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
        )?;
        for segment in &grant.pattern.segments {
            total = total.checked_add(len_u64(segment.len()))?;
        }
        total = total.checked_add(match &grant.pattern.last {
            Last::Exact(value) | Last::Open(value) => len_u64(value.len()),
        })?;
    }
    Some(total)
}

fn templates_bytes(overrides: &[crate::TemplateOverride]) -> Option<u64> {
    len_u64(overrides.len()).checked_mul(u64::try_from(size_of::<crate::TemplateOverride>()).ok()?)
}
