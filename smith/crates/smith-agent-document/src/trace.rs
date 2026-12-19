//! Startup's append destination and its service-owned delivery policy.
//! No file writer, thread or credential lives here; the shell opens the path
//! beneath its parent root and the service owns its IO lifecycle.

use std::path::PathBuf;

pub use smith_protocol_events::sinks::{Capture, Delivery};

/// A configured append destination; the service closes it after its session end.
pub struct TraceConfig {
    pub path: PathBuf,
    pub capture: Capture,
    pub delivery: Delivery,
}
