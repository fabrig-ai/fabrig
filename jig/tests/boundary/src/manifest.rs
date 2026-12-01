//! The kit manifests and their normal and target dependencies.

use crate::Files;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(crate) mod workspace;

/// A package name and its normal and target dependencies; the workspace has no name.
#[derive(Clone, Debug)]
pub struct CrateManifest {
    pub path: PathBuf,
    pub name: Option<String>,
    pub dependencies: Vec<String>,
}

pub(crate) fn walk_directory(name: &str, at_root: bool) -> bool {
    !(name.starts_with('.') || name == "golden" || (at_root && name.starts_with("target")))
}

pub(crate) fn source_files<'a>(files: &Files<'a>, directory: &Path, suffixes: &[&str]) -> Vec<&'a Path> {
    files
        .under(directory)
        .filter(|path| {
            let relative = path.strip_prefix(directory).expect("file is under the kit");
            relative
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| suffixes.iter().any(|suffix| name.ends_with(suffix)))
                && relative
                    .parent()
                    .expect("file has a parent")
                    .iter()
                    .enumerate()
                    .all(|(depth, name)| walk_directory(name.to_str().expect("listed path is UTF-8"), depth == 0))
        })
        .collect()
}

pub(crate) fn quoted_value(value: &str) -> Option<&str> {
    let value = value.trim();
    let quote = value.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    value[1..].split_once(quote).map(|(name, _)| name)
}

fn dependency_key(line: &str) -> Option<&str> {
    let (key, _) = line.split_once('=')?;
    let key = key.trim().split_once('.').map_or(key.trim(), |(name, _)| name);
    let key = key.trim_matches('"').trim_matches('\'');
    (!key.is_empty()).then_some(key)
}

fn dependency_name(line: &str) -> Option<String> {
    let key = dependency_key(line)?;
    let (_, value) = line.split_once('=')?;
    let package =
        value.split_once("package").and_then(|(_, rest)| rest.split_once('=')).and_then(|(_, rest)| quoted_value(rest));
    Some(package.unwrap_or(key).to_owned())
}

/// Read a package name and its normal and target dependencies.
#[must_use]
pub fn parse_manifest(path: PathBuf, source: &str) -> CrateManifest {
    let mut section = String::new();
    let mut name = None;
    let mut dependencies = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            line.trim_matches(['[', ']']).clone_into(&mut section);
        } else if section == "package" && line.starts_with("name =") {
            name = Some(
                line.split_once('=')
                    .and_then(|(_, value)| quoted_value(value))
                    .expect("package name is quoted")
                    .to_owned(),
            );
        } else if (section == "dependencies" || section.ends_with(".dependencies"))
            && !line.starts_with('#')
            && let Some(dependency) = dependency_name(line)
        {
            dependencies.push(dependency);
        }
    }
    assert!(
        name.as_ref().is_some_and(|name| !name.is_empty()) || workspace_manifest(source),
        "{} has no package name",
        path.display()
    );
    CrateManifest { path, name, dependencies }
}

pub(crate) fn workspace_manifest(source: &str) -> bool {
    let mut workspace = false;
    for line in source.lines().map(str::trim) {
        let section = line.split('#').next().expect("line has a first part").trim();
        if section == "[package]" {
            return false;
        }
        workspace |= section == "[workspace]";
    }
    workspace
}

/// Read manifests under `directory`, skipping hidden, golden and top-level target directories.
#[must_use]
pub fn manifests(files: &Files<'_>, directory: &Path) -> Vec<CrateManifest> {
    source_files(files, directory, &["Cargo.toml"])
        .into_iter()
        .map(|path| {
            let source = files.text(path).expect("manifest is readable");
            parse_manifest(files.root().join(path), source)
        })
        .collect()
}

/// The keys of every dependency table of a package manifest: normal, target, dev and build.
fn dependency_keys(source: &str) -> BTreeSet<&str> {
    let mut section = "";
    let mut keys = BTreeSet::new();
    for line in source.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']);
        } else if section.ends_with("dependencies")
            && !line.starts_with('#')
            && let Some(key) = dependency_key(line)
        {
            keys.insert(key);
        }
    }
    keys
}

/// The workspace manifest's share for the kit: its `[workspace.dependencies]` entries that the kit's
/// package manifests (`kit`) inherit, as a workspace manifest of their own.
#[must_use]
pub fn share(workspace: &str, kit: &[&str]) -> String {
    let inherited: BTreeSet<&str> = kit.iter().flat_map(|source| dependency_keys(source)).collect();
    let mut section = "";
    let mut share = String::from("[workspace]\n[workspace.dependencies]\n");
    for line in workspace.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']);
        } else if section == "workspace.dependencies"
            && !line.starts_with('#')
            && dependency_key(line).is_some_and(|key| inherited.contains(key))
        {
            share.push_str(line);
            share.push('\n');
        }
    }
    share
}

/// The workspace manifest above the kit's tree, and its share for the kit's packages ([`share`]).
#[must_use]
pub fn workspace_share(files: &Files<'_>, directory: &Path) -> (PathBuf, String) {
    let path = directory.parent().expect("the kit is a tree of the workspace").join("Cargo.toml");
    let workspace = files.text(&path).expect("workspace manifest is readable");
    let kit: Vec<_> = source_files(files, directory, &["Cargo.toml"])
        .into_iter()
        .map(|file| files.text(file).expect("manifest is readable"))
        .collect();
    (files.root().join(path), share(workspace, &kit))
}
