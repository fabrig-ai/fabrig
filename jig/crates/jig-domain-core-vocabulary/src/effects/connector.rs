//! Seeds for root-translated repair work and person tasks
//! (jig/docs/design/domain/engine/vocabulary.md, 2.5).

pub use jig_domain_contract::effects::{EffectDescription, EffectForm, EffectRefusal, OutboxOutcome, Recovery};
pub use jig_domain_contract::lifecycle::{AdoptedParty, AdoptionRole, RestartStage};
pub use jig_domain_contract::ops::SeededGoal;
pub use jig_domain_contract::resources::{HoldKind, ResourceRole};
pub use jig_domain_contract::settings::{DefaultState, DroppedDefault, Judged};
use jig_domain_tasks as tasks;

/// A person's task in no project (jig/docs/design/domain/authority.md, 6.1).
#[derive(Hash, Debug)]
pub struct PersonSeed {
    pub number: u64,
    pub funder: tasks::Funder,
    pub authority: tasks::Authority,
    pub opens: (Option<tasks::Event>, Option<tasks::Event>),
}

impl PersonSeed {
    /// The models its authority allows (jig/docs/design/domain/authority.md, 6.1).
    #[must_use]
    pub const fn models(&self) -> tasks::Models {
        self.authority.models
    }

    /// The allocated task number.
    #[must_use]
    pub const fn number(&self) -> u64 {
        self.number
    }
}
