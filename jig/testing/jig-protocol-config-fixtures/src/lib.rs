//! Configuration limits for tests (the stock).
#![forbid(unsafe_code)]

mod small;

/// Small limits for tests alone.
#[must_use]
pub fn small() -> jig_protocol_config::Limits {
    small::LIMITS
}

#[cfg(test)]
mod tests;
