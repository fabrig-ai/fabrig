//! Seeds for root-translated repair work and person tasks
//! (jig/docs/design/domain/engine/vocabulary.md, 2.5).

pub use jig_domain_contract::effects::{EffectDescription, EffectForm, EffectRefusal, OutboxOutcome, Recovery};
pub use jig_domain_contract::lifecycle::{AdoptedParty, AdoptionRole, RestartStage};
pub use jig_domain_contract::ops::SeededGoal;
pub use jig_domain_contract::procedures::PersonSeed;
pub use jig_domain_contract::resources::{HoldKind, ResourceRole};
pub use jig_domain_contract::settings::{DefaultState, DroppedDefault, Judged};
