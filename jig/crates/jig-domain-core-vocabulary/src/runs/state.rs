//! Run models, policies and charters (jig/docs/design/domain/engine/executors.md, 1).

use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_tasks as tasks;

pub use jig_domain_contract::settings::{Model, Speed};

/// The most efforts a configured model declares (protocol/configuration-engine.md, 1).
pub const EFFORTS: u32 = 16;
/// The most bytes in an effort's name: the bound smith's charter holds an effort to
/// (smith's protocol/charter.md, sections 2 and 6).
pub const EFFORT_BYTES: u32 = 32;
/// Byte bounds on a configured model's name and description (protocol/limits.md).
pub use jig_domain_people::{MODEL_DESCRIPTION_BYTES, MODEL_NAME_BYTES};

pub use jig_domain_contract::settings::RunPolicy;

/// Which alternatives enter the start charter (domain/hosts/charters.md, 3).
/// Neither form changes the policy used for placement or account grants.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CarriedModels {
    All,
    Named {
        /// A bit for each omitted position in `RunPolicy::alternatives`, not a catalogue number.
        omitted: u64,
        /// At least one omitted model has not been withdrawn.
        more: bool,
    },
}

impl CarriedModels {
    #[must_use]
    pub fn carries(self, alternative: usize) -> bool {
        match self {
            Self::All => true,
            Self::Named { omitted, .. } => {
                let bit = u32::try_from(alternative).expect("bounded alternative position");
                omitted.checked_shr(bit).expect("at most 64 alternatives") & 1 == 0
            }
        }
    }
}

/// The root's complete task-specific charter, kept behind one bounded
/// assignment cell so delivery queues carry a small fixed-size value. Its settings
/// revision is fixed when preparation begins (domain/engine/settings.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunCharter {
    /// The settings revision recorded as this run began preparation.
    pub revision: u32,
    pub ended_by: tasks::EndedBy,
    /// The task's conversation flag, independent of who ends it.
    pub conversation: bool,
    /// Selected grant for main then each retained alternative; none sources have no grant.
    pub sources: Box<[Option<u32>]>,
    pub accounts: Box<[authority::AccountBinding]>,
    pub placement: jig_domain_fleet::PlacementConstraint,
    pub policy: RunPolicy,
    pub carried_models: CarriedModels,
    pub contract: tasks::Contract,
    pub authority: tasks::Authority,
    pub budget: u64,
}

/// A completion's maximum price, rounded up once (domain/authority-budgets.md, 1).
#[must_use]
pub fn most_costly(model: &Model) -> Option<u64> {
    let (input_price, cached_price, cache_write_price, output_price) = match model.run_speed() {
        Some(speed) => (speed.input_price, speed.cached_price, speed.cache_write_price, speed.output_price),
        None => (model.input_price, model.cached_price, model.cache_write_price, model.output_price),
    };
    let rate = input_price.max(cached_price).max(cache_write_price.unwrap_or(input_price));
    let input = u128::from(model.window).checked_mul(u128::from(rate))?;
    let output = u128::from(model.output).checked_mul(u128::from(output_price))?;
    let sum = input.checked_add(output)?;
    let unit = u128::from(model.price_unit);
    let rounded = sum.checked_div(unit)?.checked_add(u128::from(sum.checked_rem(unit)? != 0))?;
    u64::try_from(rounded).ok()
}

/// Reserve turns and one completion more (domain/authority-budgets.md, 1).
#[must_use]
pub fn reserve_floor(policy: &RunPolicy) -> Option<u64> {
    most_costly(&policy.model)?.checked_mul(u64::from(policy.reserve_turns).checked_add(1)?)
}
