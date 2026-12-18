//! Inputs and entry points for replaying task and suite checks.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::files::Files;
use crate::{AttemptResult, CatalogueTask, Packages, Refusal, Task};

pub use crate::check::seed_digest_with;

/// The packages the tasks' guards name, so that authored guards check without reading smith's tree.
#[must_use]
pub fn guard_packages<'a>(tasks: impl IntoIterator<Item = &'a Task>) -> Packages {
    tasks.into_iter().flat_map(|task| task.guards.iter().cloned()).collect()
}

/// The packages the guards of every task below `tasks` name.
pub fn authored_packages(files: &dyn Files, tasks: &Path) -> Result<Packages, Refusal> {
    let mut manifests = Vec::new();
    crate::check::find_manifests(files, tasks, &mut manifests)?;
    manifests.sort();
    let tasks = manifests.iter().map(|file| crate::task::read_task_with(files, file)).collect::<Result<Vec<_>, _>>()?;
    Ok(guard_packages(&tasks))
}

/// Lay a smith tree at `smith` holding a manifest for each package the guards below `tasks` name.
pub fn stage_authored_packages(files: &dyn Files, tasks: &Path, smith: &Path) -> Result<(), Refusal> {
    let mut manifests = Vec::new();
    crate::check::find_manifests(files, tasks, &mut manifests)?;
    manifests.sort();
    let tasks = manifests.iter().map(|file| crate::task::read_task_with(files, file)).collect::<Result<Vec<_>, _>>()?;
    let names = tasks.iter().flat_map(|task| &task.guards).collect::<BTreeSet<_>>();
    for name in names {
        let directory = smith.join("crates").join(name);
        let file = directory.join("Cargo.toml");
        files
            .create_dir_all(&directory, 0o700)
            .and_then(|()| files.write(&file, format!("[package]\nname = \"{name}\"\n").as_bytes()))
            .map_err(|error| Refusal::new(&file, "packages", error.to_string()))?;
    }
    Ok(())
}

/// Validate a parsed task with the caller's packages and seed fixtures.
pub fn check_task_with(
    file: &std::path::Path,
    task: Task,
    packages: &Packages,
    digest_seed: impl FnOnce(&std::path::Path) -> Result<String, crate::Refusal>,
) -> Result<Task, crate::Refusal> {
    crate::check::check_task_inputs(&crate::files::Native, file, task, packages, digest_seed)
}
pub use crate::formats::parse_document;
pub use crate::suite::validate_suite_with;
pub use crate::task::parse_task;

pub fn probe_cases(result: AttemptResult) {
    crate::batch::probe_cases(result.clone());
    crate::fix::probe_cases(result);
}

#[must_use]
pub fn sample_catalogue(manifest: PathBuf, mut task: Task) -> Vec<CatalogueTask> {
    task.behaviours.push("read".into());
    task.variant.push(crate::Variant {
        calibration: None,
        replace_checks: false,
        deciding: Vec::new(),
        name: "short".into(),
        prompt: None,
        effort: None,
        person: None,
        input_end: None,
        smith: std::collections::BTreeMap::new(),
        environment: std::collections::BTreeMap::new(),
        outcome: Vec::new(),
        event: Vec::new(),
        waives: Vec::new(),
        budget: None,
    });
    vec![CatalogueTask { name: "probes/recorded".into(), manifest, task }]
}
