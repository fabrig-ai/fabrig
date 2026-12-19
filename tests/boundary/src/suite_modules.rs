//! Source files in a test suite directory that no module declares.
//! A suite directory is the directory holding the root of a test binary
//! (a target with `test = true`) when that root is named `main.rs`. Each listed
//! `.rs` file at or below it must be reached by the module tree of some target of
//! the same package. Exceptions cover a package's files at or below a path, and
//! fail when they cover no finding. Unreadable sources always fail.
//! One reader serves every target of the run.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::snapshot::Snapshot;
use crate::{Package, Trees};

/// A path at or below which a package may hold undeclared suite files.
pub struct Exception {
    pub package: &'static str,
    pub path: &'static str,
    pub until: &'static str,
}

/// Undeclared suite files and scan failures for one package.
pub struct Suites {
    package: String,
    pub undeclared: BTreeSet<PathBuf>,
    failures: Vec<String>,
}

/// Find the package's suite files that no target's module tree reaches.
#[must_use]
pub fn measure(snapshot: &Snapshot, package: &Package, trees: &mut Trees<'_>) -> Suites {
    let mut suites = Suites { package: package.name.clone(), undeclared: BTreeSet::new(), failures: Vec::new() };
    let mut directories = BTreeSet::new();
    for target in package.targets.iter().filter(|target| target.test) {
        if target.root.file_name().is_none_or(|name| name != "main.rs") {
            continue;
        }
        let binary = format!("{} {}", target.kinds.join("/"), target.name);
        match target.root.parent().map(|directory| directory.strip_prefix(snapshot.root())) {
            Some(Ok(directory)) => {
                directories.insert(directory.to_path_buf());
            }
            Some(Err(why)) => suites.failures.push(format!("{binary}: {}: {why}", target.root.display())),
            None => suites.failures.push(format!("{binary}: {} has no directory", target.root.display())),
        }
    }
    if directories.is_empty() {
        return suites;
    }
    let mut declared = BTreeSet::new();
    for target in &package.targets {
        let tree = trees.tree(&package.directory, &target.root);
        let binary = format!("{} {}", target.kinds.join("/"), target.name);
        suites.failures.extend(tree.failures.into_iter().map(|why| format!("{binary}: {why}")));
        declared.extend(
            tree.files.into_keys().filter_map(|file| file.strip_prefix(snapshot.root()).ok().map(Path::to_path_buf)),
        );
    }
    for directory in &directories {
        let Some(directory) = directory.to_str() else {
            suites.failures.push(format!("{}: not valid UTF-8", directory.display()));
            continue;
        };
        for path in snapshot.under(directory) {
            let path = Path::new(path);
            if path.extension().is_some_and(|extension| extension == "rs") && !declared.contains(path) {
                suites.undeclared.insert(path.to_path_buf());
            }
        }
    }
    suites
}

/// Whether the exception covers this package and file.
#[must_use]
pub fn covers(exception: &Exception, suites: &Suites, file: &Path) -> bool {
    exception.package == suites.package && file.starts_with(exception.path)
}

/// Report unexcepted undeclared files, source failures and unused exceptions.
#[must_use]
pub fn findings(suites: &[Suites], exceptions: &[Exception]) -> Vec<String> {
    let mut failures = Vec::new();
    for suite in suites {
        failures.extend(suite.failures.iter().map(|why| format!("{}: {why}", suite.package)));
        for file in &suite.undeclared {
            if !exceptions.iter().any(|exception| covers(exception, suite, file)) {
                failures.push(format!("{}: {}: no module declares it", suite.package, file.display()));
            }
        }
    }
    for exception in exceptions {
        if !suites.iter().any(|suite| suite.undeclared.iter().any(|file| covers(exception, suite, file))) {
            failures.push(format!(
                "{}: {} (until {}): remove it: the check's exceptions only shrink",
                exception.package, exception.path, exception.until
            ));
        }
    }
    failures
}
