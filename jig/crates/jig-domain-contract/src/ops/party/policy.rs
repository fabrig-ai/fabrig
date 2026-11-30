//! Party policy amendments (jig/docs/design/domain/people/acts.md, 2).

use super::{Authority, Grant, Pattern, TemplateOverride};
use crate::effects::Judge;
use alloc::boxed::Box;
use skein_lib::Duration;

/// A keyed edit to one mutable part of a project's policy.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PolicyChange {
    /// Replace project spend for future periods and decisions.
    ProjectSpend { period_spend: u64 },
    /// Replace one role's authority, allotment and proposal decisions.
    Role(PolicyRole),
    /// Replace the project's system-neutral effect requirements.
    Requirements { requirements: Box<[Requirement]> },
    /// Replace the grants for writes projecting this project's goals.
    Projections { grants: Box<[Grant]> },
    /// Replace the map from a connector's permission number to a project role.
    Permissions { mappings: Box<[PermissionRole]> },
    /// Replace the project's template overrides.
    Templates { overrides: Box<[TemplateOverride]> },
    /// Replace one role's spend per period alone (jig/docs/design/domain/authority-budgets.md, 1).
    RoleSpend { role: u32, period_spend: u64 },
}

/// One role's grant, funding and request decision authority.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PolicyRole {
    pub number: u32,
    pub authority: Authority,
    pub period_spend: u64,
    pub requests: u16,
    pub decides: u8,
}

/// A connector's permission mapped to an existing project role at adoption.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PermissionRole {
    pub connector: u16,
    pub permission: u16,
    pub role: u32,
}

/// Whether the connector checks a verdict at application or it was observed earlier.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Guard {
    Guarded,
    Observed { freshness: Duration },
}

/// One authority requirement on an effect kind and resource pattern.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Requirement {
    pub connector: u16,
    pub kind: u16,
    pub pattern: Pattern,
    pub judge: Judge,
    pub guard: Guard,
    pub must_be_guarded: bool,
}
