//! Fit a typed charter before the protocol fills its configured bindings.

use alloc::boxed::Box;
use smith_domain_run::Charter;

pub use temper_engine_domain_room::bindings::{
    Bindings, ContextRoute, ContextRoutes, EndpointRef, EndpointSize, ModelRoutes,
};

mod size;

/// The size check that refused a charter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Measure {
    FixedOwned,
    FixedEncoded,
    Owned,
    Encoded,
}

/// A charter that cannot be sent with these bindings and allowance.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    /// A Smith ownership total could not be calculated.
    Ownership,
    Size {
        measure: Measure,
        figure: u64,
        bound: u64,
    },
    /// No configured wire name for this endpoint and dialect.
    Endpoint {
        number: u32,
        dialect: u32,
    },
    /// A field cannot be encoded by the Smith charter codec.
    Schema {
        field: &'static str,
        reason: skein_codec::Reason,
    },
}

impl Refusal {
    /// The field or measure that refused the charter.
    #[must_use]
    pub const fn field(self) -> &'static str {
        match self {
            Self::Ownership => "charter.ownership",
            Self::Size { measure, figure: _, bound: _ } => match measure {
                Measure::FixedOwned => "charter.fixed_owned",
                Measure::FixedEncoded => "charter.fixed_encoded",
                Measure::Owned => "charter.owned",
                Measure::Encoded => "charter.encoded",
            },
            Self::Endpoint { number: _, dialect: _ } => "charter.endpoints",
            Self::Schema { field, reason: _ } => field,
        }
    }
}

/// Keep a charter whole if both measures fit. Otherwise only the brief may
/// change. Measure the assignment's selected routes without resolving them.
pub fn fit(mut charter: Charter, routes: &ModelRoutes, bindings: &Bindings, bound: u64) -> Result<Charter, Refusal> {
    if charter.owned_bytes().ok_or(Refusal::Ownership)? <= bound && size::measure(&charter, routes, bindings)? <= bound
    {
        return Ok(charter);
    }

    let brief = core::mem::replace(&mut charter.brief.sections, Box::new([]));
    let fixed_owned = charter.owned_bytes().ok_or(Refusal::Ownership)?;
    check(Measure::FixedOwned, fixed_owned, bound)?;
    let fixed_encoded = size::measure(&charter, routes, bindings)?;
    check(Measure::FixedEncoded, fixed_encoded, bound)?;

    // Each owned section cell covers its two wire lengths. Reserve only the
    // fixed wire surcharge before fitting the brief to its ownership room.
    charter.brief.sections = brief;
    let owned_bound = bound.saturating_sub(fixed_encoded.saturating_sub(fixed_owned));
    temper_protocol_brief::fit_brief_bytes(&mut charter, owned_bound);
    check(Measure::Owned, charter.owned_bytes().ok_or(Refusal::Ownership)?, bound)?;
    check(Measure::Encoded, size::measure(&charter, routes, bindings)?, bound)?;
    Ok(charter)
}

fn check(measure: Measure, figure: u64, bound: u64) -> Result<(), Refusal> {
    if figure > bound { Err(Refusal::Size { measure, figure, bound }) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
