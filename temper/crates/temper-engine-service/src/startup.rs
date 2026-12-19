//! The checked startup joined to the component.
pub use temper_engine_service_startup::startup::*;
mod start;
pub use start::{restoring_prepared, restoring_with, with_setup_given};
