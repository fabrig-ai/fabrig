//! Files compiled by several test binaries of one package (tools/crates/design.md, 3.2).
//! Test binaries are exactly the targets with `test = true`; each tree reads by
//! section 2.1's rules. Exceptions cover a package's files at or below a path,
//! and fail when they cover no shared file. Unreadable sources always fail.
//! One reader serves every target of the run (tools/crates/design.md, 3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::snapshot::Snapshot;
use crate::{Package, Trees};

/// A path at or below which a package may share test sources.
pub struct Exception {
    pub package: &'static str,
    pub path: &'static str,
    pub until: &'static str,
}

/// Shared test files and scan failures for one package.
pub struct Sharing {
    package: String,
    pub files: BTreeMap<PathBuf, Vec<String>>,
    failures: Vec<String>,
}

/// Find files compiled by two or more test binaries of one package.
#[must_use]
pub fn measure(snapshot: &Snapshot, package: &Package, trees: &mut Trees<'_>) -> Sharing {
    let mut sharing = Sharing { package: package.name.clone(), files: BTreeMap::new(), failures: Vec::new() };
    for target in package.targets.iter().filter(|target| target.test) {
        let tree = trees.tree(&package.directory, &target.root);
        let binary = format!("{} {}", target.kinds.join("/"), target.name);
        sharing.failures.extend(tree.failures.into_iter().map(|why| format!("{binary}: {why}")));
        for file in tree.files.keys() {
            match file.strip_prefix(snapshot.root()) {
                Ok(path) => sharing.files.entry(path.to_path_buf()).or_default().push(binary.clone()),
                Err(why) => sharing.failures.push(format!("{binary}: {}: {why}", file.display())),
            }
        }
    }
    sharing.files.retain(|_, binaries| binaries.len() >= 2);
    sharing
}

/// Whether the exception covers this package and shared file.
#[must_use]
pub fn covers(exception: &Exception, sharing: &Sharing, file: &Path) -> bool {
    exception.package == sharing.package && file.starts_with(exception.path)
}

/// Report unexcepted sharing, source failures and unused exceptions.
#[must_use]
pub fn findings(sharings: &[Sharing], exceptions: &[Exception]) -> Vec<String> {
    let mut failures = Vec::new();
    for sharing in sharings {
        failures.extend(sharing.failures.iter().map(|why| format!("{}: {why}", sharing.package)));
        for (file, binaries) in &sharing.files {
            if !exceptions.iter().any(|exception| covers(exception, sharing, file)) {
                failures.push(format!("{}: {}: {}", sharing.package, file.display(), binaries.join(", ")));
            }
        }
    }
    for exception in exceptions {
        if !sharings.iter().any(|sharing| sharing.files.keys().any(|file| covers(exception, sharing, file))) {
            failures.push(format!(
                "{}: {} (until {}): remove it: the check's exceptions only shrink",
                exception.package, exception.path, exception.until
            ));
        }
    }
    failures
}
