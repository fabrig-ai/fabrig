//! Inputs and entry points for replaying task and suite checks.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::files::Files;
use crate::{AttemptResult, CatalogueTask, Refusal, Task};

pub use crate::check::seed_digest_with;

/// Make enough design text to exercise authored guards without reading smith's design.
/// Malformed guards still reach the checker unchanged.
#[must_use]
pub fn guard_headings<'a>(tasks: impl IntoIterator<Item = &'a Task>) -> BTreeMap<PathBuf, String> {
    let mut sections = BTreeMap::<PathBuf, BTreeSet<&str>>::new();
    for task in tasks {
        for guard in &task.guards {
            if let Some((name, section)) = guard.split_once(", section ") {
                let path = Path::new(name);
                if crate::check::check_path(path, "guard", path).is_ok()
                    && section.split('.').all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
                {
                    sections.entry(path.to_path_buf()).or_default().insert(section);
                }
            }
        }
    }
    sections
        .into_iter()
        .map(|(path, headings)| {
            let mut text = String::new();
            for section in headings {
                writeln!(text, "## {section}. Guard fixture").expect("write a string");
            }
            (path, text)
        })
        .collect()
}

/// Stage those headings in a scratch design for the authored task directory supplied by the test.
pub fn stage_authored_design(files: &dyn Files, tasks: &Path, design: &Path) -> Result<(), Refusal> {
    let mut manifests = Vec::new();
    crate::check::find_manifests(files, tasks, &mut manifests)?;
    manifests.sort();
    let tasks = manifests.iter().map(|file| crate::task::read_task_with(files, file)).collect::<Result<Vec<_>, _>>()?;
    for (path, text) in guard_headings(&tasks) {
        let file = design.join(path);
        let directory = file.parent().expect("design file has a directory");
        files
            .create_dir_all(directory, 0o700)
            .and_then(|()| files.write(&file, text.as_bytes()))
            .map_err(|error| Refusal::new(&file, "design", error.to_string()))?;
    }
    Ok(())
}

/// Validate a parsed task with the caller's design text and seed fixtures.
pub fn check_task_with(
    file: &std::path::Path,
    task: Task,
    read_guard: impl Fn(&std::path::Path) -> std::io::Result<String>,
    digest_seed: impl FnOnce(&std::path::Path) -> Result<String, crate::Refusal>,
) -> Result<Task, crate::Refusal> {
    crate::check::check_task_inputs(&crate::files::Native, file, task, read_guard, digest_seed)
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
