//! Worker-root stories at the protocol's boundary (jig's `domain/hosts/README.md`, section 4 and `domain/hosts/hub.md`
//! ; `domain/worker/README.md`, section 2, and `domain/worker/hosted-runs.md`, sections 1.1 and 1.3, and `domain/worker/README.md`, section 6
//! ).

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
