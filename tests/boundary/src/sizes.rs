//! Library and generated-family sizes (tools/crates/design.md, 2 and 3.1).
//! Cargo metadata selects workspace libraries. A lexical module-tree scan reads
//! their sources, including cfg(test), path attributes and source includes.
//! Libraries outside generated record code are bounded at 60,000 lines; families
//! sharing a package are bounded at 20,000, by family stem. Lines include
//! blanks and comments. Exceptions only shrink: an unmatched exception fails too.
//! Metadata or a source the check cannot read, and unsupported includes, fail it.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::{module_tree, record_family};

/// A size exception for a library or a generated family in a shared library.
pub struct Exception {
    pub what: &'static str,
    pub until: &'static str,
}

/// A workspace library selected by the size rule.
#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub directory: PathBuf,
    pub root: PathBuf,
}

/// Select workspace library targets from Cargo metadata.
///
/// # Errors
/// Returns an error for malformed or incomplete Cargo metadata.
pub fn packages(metadata: &str) -> Result<Vec<Package>, String> {
    let mut libraries = Vec::new();
    for package in crate::packages(metadata)? {
        for target in package.targets {
            if target
                .kinds
                .iter()
                .any(|kind| ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"].contains(&kind.as_str()))
            {
                libraries.push(Package {
                    name: package.name.clone(),
                    directory: package.directory.clone(),
                    root: target.root,
                });
            }
        }
    }
    Ok(libraries)
}

/// Line counts and source failures for one workspace library.
#[derive(Debug)]
pub struct Size {
    pub name: String,
    pub library: usize,
    pub families: BTreeMap<String, usize>,
    pub failures: Vec<String>,
}

/// Count a library and its generated families, retaining source failures.
#[must_use]
pub fn measure(package: &Package) -> Size {
    let tree = module_tree(&package.directory, &package.root);
    let generated = package.directory.join("src/generated");
    let library = tree
        .files
        .iter()
        .filter(|(path, _)| !path.starts_with(&generated) || record_family(path).ok().flatten().is_none())
        .map(|(_, lines)| lines)
        .sum();
    let mut size = Size { name: package.name.clone(), library, families: BTreeMap::new(), failures: tree.failures };
    match fs::read_dir(&generated) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => {
                        let path = entry.path();
                        match record_family(&path) {
                            Ok(Some(family)) => {
                                let lines = tree
                                    .files
                                    .get(&path)
                                    .copied()
                                    .map_or_else(|| fs::read_to_string(&path).map(|source| source.lines().count()), Ok);
                                match lines {
                                    Ok(lines) => *size.families.entry(family).or_default() += lines,
                                    Err(why) => size.failures.push(format!("{}: {why}", path.display())),
                                }
                            }
                            Ok(None) => (),
                            Err(why) => size.failures.push(format!("{}: {why}", path.display())),
                        }
                    }
                    Err(why) => size.failures.push(format!("{}: {why}", generated.display())),
                }
            }
        }
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => (),
        Err(why) => size.failures.push(format!("{}: {why}", generated.display())),
    }
    size
}

/// Report oversized libraries and families, source failures and unused exceptions.
#[must_use]
pub fn findings(sizes: &[Size], library_bound: usize, family_bound: usize, exceptions: &[Exception]) -> Vec<String> {
    let mut over = BTreeMap::new();
    let mut failures = Vec::new();
    for size in sizes {
        failures.extend(size.failures.iter().map(|why| format!("{}: {why}", size.name)));
        if size.library > library_bound {
            over.insert(size.name.clone(), format!("{}: {} lines, bound {library_bound}", size.name, size.library));
        }
        if size.families.len() > 1 {
            for (family, lines) in &size.families {
                if *lines > family_bound {
                    let what = format!("{} {family}", size.name);
                    over.insert(what.clone(), format!("{what}: {lines} lines, bound {family_bound}"));
                }
            }
        }
    }
    for (what, finding) in &over {
        if !exceptions.iter().any(|exception| exception.what == what) {
            failures.push(finding.clone());
        }
    }
    for exception in exceptions {
        if !over.contains_key(exception.what) {
            failures.push(format!(
                "{} (until {}): remove it: the check's exceptions only shrink",
                exception.what, exception.until
            ));
        }
    }
    failures
}
