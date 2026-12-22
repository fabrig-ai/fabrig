//! Fit a typed charter before the protocol fills its configured bindings.

use alloc::boxed::Box;
use skein_lib::{Decimal, bytes};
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

    /// The bounded terminal reason on the engine's failed attempt.
    #[must_use]
    pub(crate) fn words(self, result_bytes: u32) -> Box<[u8]> {
        let field = self.field().as_bytes();
        let words = match self {
            Self::Size { measure: _, figure, bound } => bytes::concat(&[
                field,
                b": ",
                Decimal::of(figure).as_bytes(),
                b" bytes, bound ",
                Decimal::of(bound).as_bytes(),
            ]),
            Self::Endpoint { number, dialect } => bytes::concat(&[
                field,
                b": missing name for endpoint ",
                Decimal::of(u64::from(number)).as_bytes(),
                b", dialect ",
                Decimal::of(u64::from(dialect)).as_bytes(),
            ]),
            Self::Ownership => bytes::concat(&[field, b" could not be measured"]),
            Self::Schema { field: _, reason } => bytes::concat(&[field, schema_words(reason)]),
        };
        // Restart restores the reason on the terminal proof as well.
        let bound = skein_lib::usize_of(jig_domain_core::tasks::REASON_BYTES.min(result_bytes.saturating_mul(2)));
        if words.len() <= bound { words } else { Box::from(bytes::utf8_prefix(&words, bound)) }
    }
}

fn schema_words(reason: skein_codec::Reason) -> &'static [u8] {
    match reason {
        skein_codec::Reason::Short => b" too short",
        skein_codec::Reason::Bound => b" too large",
        skein_codec::Reason::Tag => b" bad tag",
        skein_codec::Reason::Bool => b" bad boolean",
        skein_codec::Reason::Utf8 => b" not UTF-8",
        skein_codec::Reason::Version => b" unknown version",
        skein_codec::Reason::Trailing => b" trailing bytes",
        skein_codec::Reason::Malformed => b" malformed",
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
