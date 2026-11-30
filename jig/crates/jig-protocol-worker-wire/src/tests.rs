//! Records retain their bounds across bytes (protocol/channel/testing.md, 1).
mod drift;
pub(crate) mod fixtures;
mod records;
mod sizes;

mod sources;

mod live;

mod jobs;

mod lists;

mod fit;

mod convert;
mod kinds;
mod layouts;
