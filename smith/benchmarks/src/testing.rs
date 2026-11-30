//! Native adapters and request fixtures for the benchmark test binaries.

pub(crate) mod request_fixture;
pub use request_fixture::request;

pub use crate::run::testing::{record_preparation_refusal, record_scratch_work_with};

pub fn verify_seed_digest(digest: Result<String, crate::Refusal>, expected: &str) -> Result<(), crate::Fault> {
    crate::isolate::verify_seed_digest(digest, expected)
}

pub mod arm {
    pub use crate::arm::testing::{build_lock, git, output, outside_repositories};
}

pub mod batch {
    pub use crate::batch::testing::{DispatchFiles, dispatch_result, run};
}

pub mod task;

/// Frozen product-adapter inputs for smith's offline live-configuration check.
pub mod live_configuration {
    /// The pin that verifies the adjacent layer before the adapter renders it.
    pub const PIN: &str = include_str!("../agents/smith/everything.pin.toml");
    /// The layer named by the pin, with its original bytes for digest verification.
    pub const LAYER: &str = include_str!("../agents/smith/everything.toml");
    /// The first-request probe for the product check.
    pub const FIRST_REQUEST: &str = include_str!("../tasks/probes/first-request/task.toml");
}

pub mod validate {
    pub use crate::validate::testing::{ReplayPaths, validate_catalogue, validate_catalogue_with};
}
