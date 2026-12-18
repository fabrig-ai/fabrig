//! The step binary supplies its own paths to the shared benchmark fixture readers.

use std::path::{Path, PathBuf};

use smith_bench::files::Native;
use smith_bench::testing::task::authored_packages;
use smith_bench::{AttemptResult, CatalogueTask, Task};
use smith_bench_fixtures::common as fixtures;

pub use fixtures::{calibration, captured, edit, events, json, observe, tool_pair};

pub fn repository() -> PathBuf {
    skein_scratch::paths::package()
}

pub fn packages() -> smith_bench::Packages {
    fixtures::packages()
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
    let packages = authored_packages(&Native, tasks).expect("authored guard packages");
    smith_bench::catalogue(tasks, &packages).expect("frozen catalogue")
}
