//! Authored benchmark guards resolve in smith's design (tools/repository-step/design.md, 3).

use std::fs;
use std::io;
use std::path::{Component, Path};

/// Report every malformed or unresolved guard in the authored benchmark tasks.
#[must_use]
pub fn authored_guard_breaches(root: &Path) -> Vec<String> {
    let mut breaches = Vec::new();
    walk(root, Path::new("smith/benchmarks/tasks"), &mut breaches);
    breaches.sort_unstable();
    breaches
}

fn walk(root: &Path, directory: &Path, breaches: &mut Vec<String>) {
    let entries = match fs::read_dir(root.join(directory)) {
        Ok(entries) => entries,
        Err(error) => {
            breaches.push(format!("{}: cannot list tasks: {error}", directory.display()));
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                breaches.push(format!("{}: cannot read task entry: {error}", directory.display()));
                continue;
            }
        };
        let path = directory.join(entry.file_name());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(root, &path, breaches),
            Ok(_) if entry.file_name() == "task.toml" => check_manifest(root, &path, breaches),
            Ok(_) => (),
            Err(error) => breaches.push(format!("{}: cannot read task entry type: {error}", path.display())),
        }
    }
}

fn check_manifest(root: &Path, path: &Path, breaches: &mut Vec<String>) {
    let manifest = fs::read_to_string(root.join(path))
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
    let design = root.join("smith/docs/design");
    for (index, guard) in guards.iter().enumerate() {
        let result =
            guard.as_str().ok_or_else(|| "expected a string".to_owned()).and_then(|guard| check_guard(&design, guard));
        if let Err(why) = result {
            breaches.push(format!("{}: guards[{index}]: {guard}: {why}", path.display()));
        }
    }
}

fn check_guard(design: &Path, guard: &str) -> Result<(), String> {
    // Match smith-bench's guard syntax without linking the benchmark harness.
    let (name, section) = guard.split_once(", section ").ok_or("expected '<design file>, section <number>'")?;
    let path = Path::new(name);
    if name.is_empty() || path.components().any(|part| !matches!(part, Component::Normal(_))) {
        return Err("expected a path relative to smith/docs/design without traversal".to_owned());
    }
    if !section.split('.').all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())) {
        return Err("expected a numbered section".to_owned());
    }
    let path = design.join(path).canonicalize().map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            "design file does not exist".to_owned()
        } else {
            format!("cannot resolve design file: {error}")
        }
    })?;
    let design = design.canonicalize().map_err(|error| format!("cannot resolve design directory: {error}"))?;
    if !path.starts_with(design) {
        return Err("design file resolves outside smith/docs/design".to_owned());
    }
    let text = fs::read_to_string(path).map_err(|error| format!("cannot read design file: {error}"))?;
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
