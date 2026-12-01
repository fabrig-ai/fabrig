//! Authored benchmark guards resolve in smith's design (tools/repository-step/design.md, 3).

use std::io;
use std::path::{Component, Path};

use crate::snapshot::Snapshot;

/// Report every malformed or unresolved guard in the authored benchmark tasks.
#[must_use]
pub fn authored_guard_breaches(snapshot: &Snapshot) -> Vec<String> {
    const TASKS: &str = "smith/benchmarks/tasks";
    if let Err(error) = snapshot.check_directory(Path::new(TASKS)) {
        return vec![format!("{TASKS}: cannot list tasks: {error}")];
    }
    let mut breaches = Vec::new();
    for path in snapshot.under(TASKS).iter().map(Path::new) {
        if path.file_name().is_some_and(|name| name == "task.toml") {
            check_manifest(snapshot, path, &mut breaches);
        }
    }
    breaches.sort_unstable();
    breaches
}

fn check_manifest(snapshot: &Snapshot, path: &Path, breaches: &mut Vec<String>) {
    let manifest = snapshot
        .text(path)
        .map_err(|error| format!("cannot read manifest: {error}"))
        .and_then(|source| source.parse::<toml::Table>().map_err(|error| format!("cannot parse manifest: {error}")));
    let manifest = match manifest {
        Ok(manifest) => manifest,
        Err(error) => {
            breaches.push(format!("{}: {error}", path.display()));
            return;
        }
    };
    let Some(guards) = manifest.get("guards") else {
        return;
    };
    let Some(guards) = guards.as_array() else {
        breaches.push(format!("{}: guards: {guards}: expected an array", path.display()));
        return;
    };
    for (index, guard) in guards.iter().enumerate() {
        let result =
            guard.as_str().ok_or_else(|| "expected a string".to_owned()).and_then(|guard| check_guard(snapshot, guard));
        if let Err(why) = result {
            breaches.push(format!("{}: guards[{index}]: {guard}: {why}", path.display()));
        }
    }
}

fn check_guard(snapshot: &Snapshot, guard: &str) -> Result<(), String> {
    // Match smith-bench's guard syntax without linking the benchmark harness.
    let (name, section) = guard.split_once(", section ").ok_or("expected '<design file>, section <number>'")?;
    let path = Path::new(name);
    if name.is_empty() || path.components().any(|part| !matches!(part, Component::Normal(_))) {
        return Err("expected a path relative to smith/docs/design without traversal".to_owned());
    }
    if !section.split('.').all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())) {
        return Err("expected a numbered section".to_owned());
    }
    let design = Path::new("smith/docs/design");
    let path = design.join(path);
    let resolved = snapshot.canonicalize(&path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            "design file does not exist".to_owned()
        } else {
            format!("cannot resolve design file: {error}")
        }
    })?;
    let resolved_design =
        snapshot.canonicalize(design).map_err(|error| format!("cannot resolve design directory: {error}"))?;
    let relative = resolved
        .strip_prefix(resolved_design)
        .map_err(|_| "design file resolves outside smith/docs/design".to_owned())?;
    let text = snapshot.text(&design.join(relative)).map_err(|error| format!("cannot read design file: {error}"))?;
    if !text.lines().any(|line| names_section(line, section)) {
        return Err("guarded section does not exist".to_owned());
    }
    Ok(())
}

fn names_section(line: &str, section: &str) -> bool {
    let heading = line.trim_start_matches('#');
    if !(1..=6).contains(&(line.len() - heading.len())) || !heading.starts_with([' ', '\t']) {
        return false;
    }
    heading
        .trim_start()
        .strip_prefix(section)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(". ") || rest.starts_with(' '))
}
