//! Worker-root stories at the protocol's boundary.

mod admission;
mod entrance;
mod finish;
pub(crate) mod fixtures;
mod git_notes;
pub(crate) mod harness;
mod jobs;
mod lifecycle;
mod limits;
mod live;
mod model_failures;
mod orders;
mod stopping;

mod translate;

pub(crate) mod reds;
