//! Owned authority data (domain/authority.md, sections 3 and 4).

pub use jig_domain_contract::effects::Name;

use skein_lib::{Duration, Wall};

/// Resolve a request span at this decision (domain/authority-budgets.md, section 1).
#[must_use]
pub fn deadline_after(decision: Wall, span: Duration) -> Wall {
    Wall::from_nanos(decision.as_nanos().saturating_add(span.as_nanos()))
}

pub use jig_domain_contract::settings::rules::{
    Authority, Budget, Delegation, Executor, Grant, Last, Models, Pattern, ResourceScope, Scopes, Tools,
};
