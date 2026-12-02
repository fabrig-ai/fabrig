//! The real store in domain worlds (protocol/store/testing.md, 1).
#![forbid(unsafe_code)]
mod disk;
pub use disk::Disk as Directory;
mod files;
pub use files::Files;
mod durable;
pub mod evidence;
mod store;
pub use store::{Fault, KillFrom, Pending, ReadbackFinding, Store, StoreImage, component_limits};
#[doc(hidden)]
pub mod testing {
    pub use crate::disk::testing::fork_first_operation;
}
#[cfg(test)]
mod tests;
