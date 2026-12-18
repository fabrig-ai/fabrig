//! Authored benchmark guards name smith's packages (tools/repository-step/design.md, 3).

use std::collections::BTreeSet;
use std::path::Path;

use crate::snapshot::Snapshot;

const SMITH: &str = "smith";

/// Report every malformed guard in the authored benchmark tasks, and every guard naming no smith package.
#[must_use]
pub fn authored_guard_breaches(snapshot: &Snapshot) -> Vec<String> {
    const TASKS: &str = "smith/benchmarks/tasks";
    if let Err(error) = snapshot.check_directory(Path::new(TASKS)) {
        return vec![format!("{TASKS}: cannot list tasks: {error}")];
    }
    let mut breaches = Vec::new();
    let packages = smith_packages(snapshot, &mut breaches);
    for path in snapshot.under(TASKS).iter().map(Path::new) {
        if path.file_name().is_some_and(|name| name == "task.toml") {
            check_manifest(snapshot, path, &packages, &mut breaches);
        }
    }
    breaches.sort_unstable();
    breaches
}

/// smith's package names, as smith-bench reads them without a build: the `[package]` name of the
/// `Cargo.toml` at the smith tree's root, in `benchmarks/`, and in each directory under `crates/`,
/// `testing/` and `tests/`. A manifest that cannot be read is a breach.
fn smith_packages(snapshot: &Snapshot, breaches: &mut Vec<String>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for path in snapshot.under(SMITH) {
        let parts: Vec<&str> = path.split('/').skip(1).collect();
        let manifest = matches!(
            parts.as_slice(),
            ["Cargo.toml"] | ["benchmarks", "Cargo.toml"] | ["crates" | "testing" | "tests", _, "Cargo.toml"]
        );
        if !manifest {
            continue;
        }
        let name = snapshot
            .text(Path::new(path))
            .map_err(|error| format!("cannot read manifest: {error}"))
            .and_then(|source| source.parse::<toml::Table>().map_err(|error| format!("cannot parse manifest: {error}")))
            .map(|manifest| {
                manifest
                    .get("package")
                    .and_then(|package| package.get("name"))
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
            });
        match name {
            Ok(Some(name)) => {
                names.insert(name);
            }
            Ok(None) => {}
            Err(error) => breaches.push(format!("{path}: {error}")),
        }
    }
    names
}

fn check_manifest(snapshot: &Snapshot, path: &Path, packages: &BTreeSet<String>, breaches: &mut Vec<String>) {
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
        // Match smith-bench's guard rule without linking the benchmark harness.
        let result = guard
            .as_str()
            .ok_or("expected a string")
            .and_then(|guard| if packages.contains(guard) { Ok(()) } else { Err("names no smith package") });
        if let Err(why) = result {
            breaches.push(format!("{}: guards[{index}]: {guard}: {why}", path.display()));
        }
    }
}
