//! Codec crate dependencies and one version per family (tools/crates/design.md, 2.2 and 3.2).
//! Cargo metadata selects workspace packages and their normal dependencies under
//! every target. Packages holding generated records depend on no workspace crate
//! but skein-lib, skein-codec and the recorded allowances. Glue alone is free.
//! Allowances and exceptions only shrink: unmatched entries fail the check too.
//! Metadata, generated or schema directories the check cannot read always fail it.
//! Schema files directly under `schema/` must name their family and version.
//! The workspace graph also checks the box's dependencies (tools/repository-step/design.md, 3).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::record_family;

/// An allowed normal dependency of one codec package.
pub struct Allowance {
    pub package: &'static str,
    pub dependency: &'static str,
    pub reason: &'static str,
}

/// A package-wide exception to the codec dependency rule.
pub struct Exception {
    pub what: &'static str,
    pub until: &'static str,
}

/// A package allowed to hold more than one schema version.
pub struct VersionAllowance {
    pub package: &'static str,
    pub reason: &'static str,
}

/// A workspace package as seen by the codec and version rules.
#[derive(Debug)]
pub struct Package {
    name: String,
    generated: BTreeSet<String>,
    schemas: BTreeMap<String, BTreeSet<u32>>,
    dependencies: BTreeSet<String>,
    failures: Vec<String>,
}

/// Read workspace package dependencies, generated records and current schema texts.
///
/// # Errors
/// Returns an error for malformed or incomplete Cargo metadata. Source failures are recorded on the package.
pub fn packages(metadata: &str) -> Result<Vec<Package>, String> {
    let metadata: Value = serde_json::from_str(metadata).map_err(|why| format!("metadata: {why}"))?;
    let members = metadata["workspace_members"].as_array().ok_or("metadata: no workspace_members array")?;
    let members = members
        .iter()
        .map(|member| member.as_str().ok_or("metadata: invalid workspace member"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for package in metadata["packages"].as_array().ok_or("metadata: no packages array")? {
        let id = package["id"].as_str().ok_or("metadata: no package id")?;
        if !members.contains(id) {
            continue;
        }
        seen.insert(id);
        let name = package["name"].as_str().ok_or("metadata: no package name")?;
        let manifest = package["manifest_path"].as_str().ok_or_else(|| format!("{name}: no manifest_path"))?;
        let directory = Path::new(manifest).parent().ok_or_else(|| format!("{name}: no manifest directory"))?;
        let mut dependencies = BTreeSet::new();
        for dependency in package["dependencies"].as_array().ok_or_else(|| format!("{name}: no dependencies array"))? {
            let dependency_name = dependency["name"].as_str().ok_or_else(|| format!("{name}: no dependency name"))?;
            match dependency.get("kind") {
                Some(Value::Null) => {
                    dependencies.insert(dependency_name.to_owned());
                }
                Some(Value::String(kind)) if kind == "dev" || kind == "build" => (),
                Some(_) | None => return Err(format!("{name}: invalid dependency kind for {dependency_name}")),
            }
        }
        let mut package = Package {
            name: name.to_owned(),
            generated: BTreeSet::new(),
            schemas: BTreeMap::new(),
            dependencies,
            failures: Vec::new(),
        };
        generated(&directory.join("src/generated"), &mut package);
        schemas(&directory.join("schema"), &mut package);
        result.push(package);
    }
    if seen != members {
        return Err("metadata: workspace member missing from packages".to_owned());
    }
    Ok(result)
}

fn source_directory(directory: &Path, package: &mut Package) -> Option<fs::ReadDir> {
    match fs::symlink_metadata(directory) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return None,
        Err(why) => {
            package.failures.push(format!("{}: {why}", directory.display()));
            return None;
        }
        Ok(_) => (),
    }
    match fs::read_dir(directory) {
        Ok(entries) => Some(entries),
        Err(why) => {
            package.failures.push(format!("{}: {why}", directory.display()));
            None
        }
    }
}

fn generated(directory: &Path, package: &mut Package) {
    if let Some(entries) = source_directory(directory, package) {
        for entry in entries {
            match entry {
                Ok(entry) => {
                    let path = entry.path();
                    if path.is_file() && versioned_module(&path) {
                        package.failures.push(format!("{}: generated module named by a version", path.display()));
                    }
                    match record_family(&path) {
                        Ok(Some(family)) => {
                            package.generated.insert(family);
                        }
                        Ok(None) => (),
                        Err(why) => package.failures.push(format!("{}: {why}", path.display())),
                    }
                }
                Err(why) => package.failures.push(format!("{}: {why}", directory.display())),
            }
        }
    }
}

fn schemas(directory: &Path, package: &mut Package) {
    if let Some(entries) = source_directory(directory, package) {
        for entry in entries {
            match entry {
                Ok(entry) => {
                    let path = entry.path();
                    if path.extension().is_some_and(|extension| extension == "schema") {
                        match fs::metadata(&path) {
                            Ok(metadata) => {
                                if metadata.is_file() {
                                    if let Some((family, version)) = text_family(&path) {
                                        package.schemas.entry(family.to_owned()).or_default().insert(version);
                                    } else {
                                        package.failures.push(format!("{}: invalid schema text name", path.display()));
                                    }
                                }
                            }
                            Err(why) => package.failures.push(format!("{}: {why}", path.display())),
                        }
                    }
                }
                Err(why) => package.failures.push(format!("{}: {why}", directory.display())),
            }
        }
    }
}

/// Versioned filenames are forbidden even when their contents are not records.
fn versioned_module(path: &Path) -> bool {
    let Some(stem) = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(".rs")) else {
        return false;
    };
    let version = stem.rsplit_once("_v").map(|(_, version)| version).or_else(|| stem.strip_prefix('v'));
    version.is_some_and(|version| !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Current texts, including split texts (tools/crates/design.md, 3.2).
fn text_family(path: &Path) -> Option<(&str, u32)> {
    let stem = path.file_name()?.to_str()?.strip_suffix(".schema")?;
    for (index, _) in stem.match_indices("-v") {
        let family = stem.get(..index)?;
        let suffix = stem.get(index..)?.strip_prefix("-v")?;
        let end = suffix.find(|character: char| !character.is_ascii_digit()).unwrap_or(suffix.len());
        let version = suffix.get(..end)?;
        let part = suffix.get(end..)?;
        if version.is_empty() || !(part.is_empty() || part.starts_with('-') && part.len() > 1) {
            continue;
        }
        if family.is_empty()
            || !family.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return None;
        }
        return Some((family, version.parse().ok()?));
    }
    None
}

/// Report forbidden codec dependencies, source failures and unused allowances or exceptions.
#[must_use]
pub fn findings(packages: &[Package], allowed: &[Allowance], exceptions: &[Exception]) -> Vec<String> {
    let members: BTreeSet<_> = packages.iter().map(|package| package.name.as_str()).collect();
    let mut edges = BTreeSet::new();
    let mut failures = Vec::new();
    for package in packages {
        failures.extend(package.failures.iter().map(|why| format!("{}: {why}", package.name)));
        if !package.generated.is_empty() {
            for dependency in &package.dependencies {
                if members.contains(dependency.as_str()) && !["skein-lib", "skein-codec"].contains(&dependency.as_str())
                {
                    edges.insert((package.name.as_str(), dependency.as_str()));
                }
            }
        }
    }
    let mut excepted = BTreeSet::new();
    for (package, dependency) in &edges {
        if allowed.iter().any(|allowance| allowance.package == *package && allowance.dependency == *dependency) {
            continue;
        }
        excepted.insert(*package);
        if !exceptions.iter().any(|exception| exception.what == *package) {
            failures.push(format!("{package}: normal dependency on workspace member {dependency}"));
        }
    }
    for allowance in allowed {
        if !edges.contains(&(allowance.package, allowance.dependency)) {
            failures.push(format!(
                "{} -> {} ({}): remove it: the check's allowances only shrink",
                allowance.package, allowance.dependency, allowance.reason
            ));
        }
    }
    for exception in exceptions {
        if !excepted.contains(exception.what) {
            failures.push(format!(
                "{} (until {}): remove it: the check's exceptions only shrink",
                exception.what, exception.until
            ));
        }
    }
    failures
}

/// Report normal dependencies of `name` with the given prefix other than `allowed`, or a missing workspace package.
#[must_use]
pub fn dependency_prefix_findings(packages: &[Package], name: &str, prefix: &str, allowed: &str) -> Vec<String> {
    let Some(package) = packages.iter().find(|package| package.name == name) else {
        return vec![format!("{name}: missing workspace package")];
    };
    package
        .dependencies
        .iter()
        .filter(|dependency| dependency.starts_with(prefix) && dependency.as_str() != allowed)
        .map(|dependency| format!("{name}: forbidden normal dependency on {dependency}"))
        .collect()
}

/// Report multiple versions of current texts, source failures and unused allowances.
#[must_use]
pub fn version_findings(packages: &[Package], allowed: &[VersionAllowance]) -> Vec<String> {
    let mut failures = Vec::new();
    let mut matched = BTreeSet::new();
    for package in packages {
        failures.extend(package.failures.iter().map(|why| format!("{}: {why}", package.name)));
        for (family, versions) in &package.schemas {
            if versions.len() > 1 {
                matched.insert(package.name.as_str());
                if !allowed.iter().any(|allowance| allowance.package == package.name) {
                    failures.push(format!("{}: schema text family {family} has versions {versions:?}", package.name));
                }
            }
        }
    }
    for allowance in allowed {
        if !matched.contains(allowance.package) {
            failures.push(format!(
                "{} ({}): remove it: the check's allowances only shrink",
                allowance.package, allowance.reason
            ));
        }
    }
    failures
}
