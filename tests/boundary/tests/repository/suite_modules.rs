//! The repository step's `suite_modules` checks.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fabrig_boundary::packages;
use fabrig_boundary::suite_modules::{Exception, covers, findings, measure};

const EXCEPTIONS: &[Exception] = &[];

#[test]
fn workspace_suite_files_are_declared_or_excepted() {
    let snapshot = super::support::snapshot();
    let metadata = snapshot.metadata().unwrap_or_else(|why| panic!("{why}"));
    let packages = packages(metadata).expect("workspace metadata reads");
    let mut directories = BTreeSet::new();
    for package in &packages {
        for target in package
            .targets
            .iter()
            .filter(|target| target.test && target.root.file_name().is_some_and(|name| name == "main.rs"))
        {
            if let Some(directory) =
                target.root.parent().and_then(|directory| directory.strip_prefix(snapshot.root()).ok())
            {
                directories.insert(directory.to_path_buf());
            }
        }
    }
    let files: usize = directories
        .iter()
        .filter_map(|directory| directory.to_str())
        .map(|directory| {
            snapshot
                .under(directory)
                .iter()
                .filter(|path| Path::new(path).extension().is_some_and(|ext| ext == "rs"))
                .count()
        })
        .sum();
    let suites = {
        let mut trees = super::support::trees();
        packages.iter().map(|package| measure(snapshot, package, &mut trees)).collect::<Vec<_>>()
    };
    eprintln!("Read {} suite directories holding {files} Rust source files.", directories.len());
    for exception in EXCEPTIONS {
        let count: usize = suites
            .iter()
            .map(|suite| suite.undeclared.iter().filter(|file| covers(exception, suite, file)).count())
            .sum();
        eprintln!("{}: {}: {count} undeclared files", exception.package, exception.path);
    }
    let kit: Vec<PathBuf> = suites
        .iter()
        .flat_map(|suite| suite.undeclared.iter())
        .filter(|file| file.starts_with("temper/tests/engine/kit/tests/suite"))
        .cloned()
        .collect();
    assert!(kit.is_empty(), "The kit's suite holds undeclared files: {kit:?}");
    let failures = findings(&suites, EXCEPTIONS);
    assert!(failures.is_empty(), "Suite module findings:\n{}", failures.join("\n"));
}
