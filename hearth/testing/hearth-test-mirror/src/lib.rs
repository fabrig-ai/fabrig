//! The pinned local mirror for test tiers (hearth/docs/design/testing/real-builds.md, 2).
pub mod mirror;
pub mod pin;
pub mod proxy;
pub use mirror::{CACHE, Mirror, Missing};
pub use pin::{Pin, PinError, Target, Wrong};
pub use proxy::{HEAD, Method, ORIGIN, Proxy, Served, target};
use skein_scratch::paths;
use std::path::PathBuf;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;

fn directory() -> PathBuf {
    paths::tree().join("testing/hearth-test-mirror/mirror")
}

/// The kept universe beside the pin (hearth/docs/design/testing/real-builds.md, 2).
#[must_use]
pub fn universe() -> PathBuf {
    directory().join("universe")
}
