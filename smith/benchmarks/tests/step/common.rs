//! The step binary supplies its own paths to the shared benchmark fixture readers.

use std::path::{Path, PathBuf};

use smith_bench::files::Native;
use smith_bench::testing::task::stage_authored_design;
use smith_bench::{AttemptResult, CatalogueTask, Task};
use smith_bench_fixtures::common as fixtures;

pub use fixtures::{calibration, captured, edit, events, json, observe, tool_pair};

pub fn repository() -> PathBuf {
    skein_scratch::paths::package()
}

pub fn design() -> PathBuf {
    fixtures::design(&repository())
}

pub fn offline_recorded(name: &str) -> PathBuf {
    fixtures::offline_recorded(&repository(), name)
}

pub fn attempt() -> AttemptResult {
    fixtures::attempt(&repository())
}

pub fn recorded_passes() -> Vec<AttemptResult> {
    fixtures::recorded_passes(&repository())
}

pub fn probe_result() -> AttemptResult {
    fixtures::probe_result(&repository())
}

pub fn task(name: &str) -> Task {
    fixtures::task(&repository(), name)
}

pub fn authored_catalogue(tasks: &Path) -> Vec<CatalogueTask> {
    let scratch = skein_scratch::Scratch::new("bench-design");
    let design = scratch.path().join("design");
    stage_authored_design(&Native, tasks, &design).expect("authored guard headings");
    smith_bench::catalogue(tasks, &design).expect("frozen catalogue")
}
