//! Dependency direction and restricted packages (AGENTS.md, 1; temper/docs/design/release.md, 3).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

/// The trees, and the trees each one's packages may name besides its own:
/// skein to temper in a line, and hearth on skein alone, which nothing names.
pub const TREES: [(&str, &[&str]); 5] = [
    ("skein", &[]),
    ("smith", &["skein"]),
    ("jig", &["skein", "smith"]),
    ("temper", &["skein", "smith", "jig"]),
    ("hearth", &["skein"]),
];

/// Packages that only members under the directory prefix may name.
pub const PACKAGE_DIRECTORIES: [(&str, &str); 1] = [("temper-version", "temper/bin/")];

/// A member: its directory from the root, its package's name and the
/// packages it depends on, in any table.
#[derive(Debug)]
pub struct Member {
    pub directory: String,
    pub name: String,
    pub dependencies: Vec<String>,
}

/// A dependency line: its key, the package it names and whether it
/// inherits the workspace's entry.
struct Entry<'a> {
    key: &'a str,
    package: &'a str,
    inherits: bool,
}

/// The row of [`TREES`] for the tree that holds `directory`.
#[must_use]
pub fn tree(directory: &str) -> Option<(&'static str, &'static [&'static str])> {
    let first = directory.split('/').next()?;
    TREES.iter().copied().find(|(tree, _)| *tree == first)
}

/// The quoted text at the start of `value`.
fn quoted(value: &str) -> Option<&str> {
    let value = value.trim();
    let quote = value.chars().next().filter(|quote| *quote == '"' || *quote == '\'')?;
    value.strip_prefix(quote)?.split_once(quote).map(|(text, _)| text)
}

/// A manifest's tables, each with its lines, blank lines and comments left
/// out; the lines before the first table are the table named "".
fn tables(source: &str) -> Vec<(&str, Vec<&str>)> {
    let mut tables = vec![("", Vec::new())];
    for line in source.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            tables.push((line.trim_matches(['[', ']']), Vec::new()));
        } else if let Some((_, lines)) = tables.last_mut() {
            lines.push(line);
        }
    }
    tables
}

fn entry(line: &str) -> Option<Entry<'_>> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let (key, inherits) = match key.strip_suffix(".workspace") {
        Some(key) => (key, value.trim() == "true"),
        None => (key, value.replace(' ', "").contains("workspace=true")),
    };
    let key = quoted(key).unwrap_or(key);
    if key.is_empty() || !key.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
        return None;
    }
    let package = value
        .split_once("package")
        .and_then(|(_, rest)| rest.trim_start().strip_prefix('='))
        .and_then(quoted)
        .unwrap_or(key);
    Some(Entry { key, package, inherits })
}

/// The members the root manifest lists.
fn members(root: &str) -> Result<Vec<String>, String> {
    let (_, lines) =
        tables(root).into_iter().find(|(table, _)| *table == "workspace").ok_or("the root has no [workspace]")?;
    let text = lines.join("\n");
    let list = text
        .split_once("members")
        .and_then(|(_, rest)| rest.split_once('['))
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .ok_or("the root's [workspace] lists no members")?;
    Ok(list.split(',').filter_map(quoted).map(str::to_owned).collect())
}

/// The root's `[workspace.dependencies]`: the package each key names.
fn inherited(root: &str) -> Result<BTreeMap<String, String>, String> {
    let mut packages = BTreeMap::new();
    for (table, lines) in tables(root) {
        if table == "workspace.dependencies" {
            for line in lines {
                let entry =
                    entry(line).ok_or_else(|| format!("Cargo.toml: an entry the check does not read: {line}"))?;
                packages.insert(entry.key.to_owned(), entry.package.to_owned());
            }
        } else if table.contains("dependencies") {
            return Err(format!("Cargo.toml: a table the check does not read: [{table}]"));
        }
    }
    Ok(packages)
}

fn member(directory: &str, source: &str, inherited: &BTreeMap<String, String>) -> Result<Member, String> {
    let mut name = None;
    let mut dependencies = Vec::new();
    for (table, lines) in tables(source) {
        if table == "package" {
            name = lines
                .iter()
                .find_map(|line| line.strip_prefix("name").and_then(|rest| rest.trim_start().strip_prefix('=')))
                .and_then(quoted)
                .or(name);
        } else if table.ends_with("dependencies") {
            for line in lines {
                let entry = entry(line)
                    .ok_or_else(|| format!("{directory}/Cargo.toml: a dependency the check does not read: {line}"))?;
                let package = if entry.inherits {
                    inherited
                        .get(entry.key)
                        .map(String::as_str)
                        .ok_or_else(|| format!("{directory}/Cargo.toml: {} is not a workspace dependency", entry.key))?
                } else {
                    entry.package
                };
                dependencies.push(package.to_owned());
            }
        } else if table.contains("dependencies") {
            return Err(format!("{directory}/Cargo.toml: a table the check does not read: [{table}]"));
        }
    }
    let name = name.ok_or_else(|| format!("{directory}/Cargo.toml: no package name"))?;
    Ok(Member { directory: directory.to_owned(), name: name.to_owned(), dependencies })
}

/// The workspace's members, from the root manifest and `manifest`, which
/// reads a member's own by its directory.
///
/// # Errors
/// A manifest is unreadable, or a dependency fails to resolve through the root.
pub fn read<F, S>(root: &str, manifest: F) -> Result<Vec<Member>, String>
where
    F: Fn(&str) -> Result<S, String>,
    S: AsRef<str>,
{
    let inherited = inherited(root)?;
    members(root)?.iter().map(|directory| member(directory, manifest(directory)?.as_ref(), &inherited)).collect()
}

/// Direct workspace dependencies outside the repository step's kit
/// (tools/repository-step/design.md, 3), including every kind and target.
///
/// # Errors
/// Returns a diagnostic for unreadable Cargo metadata or a missing step package.
pub fn step_dependency_breaches(metadata: &str) -> Result<Vec<String>, String> {
    const STEP: &str = "fabrig-boundary";
    const KIT: [&str; 5] = ["jig-boundary", "skein-codec", "skein-codegen", "skein-scratch", "skein-shell"];

    let metadata: Value = serde_json::from_str(metadata).map_err(|why| format!("metadata: {why}"))?;
    let members = metadata["workspace_members"].as_array().ok_or("metadata: no workspace_members array")?;
    let mut missing = members
        .iter()
        .map(|member| member.as_str().ok_or("metadata: invalid workspace member"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut directories = BTreeMap::new();
    let mut step = None;
    for package in metadata["packages"].as_array().ok_or("metadata: no packages array")? {
        let id = package["id"].as_str().ok_or("metadata: no package id")?;
        if !missing.remove(id) {
            continue;
        }
        let name = package["name"].as_str().ok_or("metadata: no package name")?;
        let manifest = package["manifest_path"].as_str().ok_or_else(|| format!("{name}: no manifest_path"))?;
        let directory = Path::new(manifest).parent().ok_or_else(|| format!("{name}: no manifest directory"))?;
        directories.insert(directory, name);
        if name == STEP {
            step = Some(package);
        }
    }

    if !missing.is_empty() {
        return Err("metadata: workspace member missing from packages".to_owned());
    }
    let step = step.ok_or("metadata: fabrig-boundary is not a workspace member")?;
    let dependencies = step["dependencies"].as_array().ok_or("fabrig-boundary: no dependencies array")?;
    let mut breaches = BTreeSet::new();
    for dependency in dependencies {
        // A registry or git crate may share a member's name. Only a path
        // to the member's directory is a dependency on that member.
        if let Some(path) = dependency["path"].as_str()
            && let Some(&name) = directories.get(Path::new(path))
            && !KIT.contains(&name)
        {
            breaches.insert(format!("{STEP} depends on {name}, outside its kit (tools/repository-step/design.md, 3)"));
        }
    }
    Ok(breaches.into_iter().collect())
}

/// Each dependency on another tree's package that its row does not name.
#[must_use]
pub fn breaches(members: &[Member]) -> Vec<String> {
    let trees: BTreeMap<&str, &str> =
        members.iter().filter_map(|member| Some((member.name.as_str(), tree(&member.directory)?.0))).collect();
    let mut breaches = Vec::new();
    for member in members {
        let Some((own, allowed)) = tree(&member.directory) else { continue };
        for dependency in &member.dependencies {
            if let Some(&name) = trees.get(dependency.as_str())
                && name != own
                && !allowed.contains(&name)
            {
                breaches
                    .push(format!("{} ({}) depends on {dependency}, a {name} package", member.name, member.directory));
            }
        }
    }
    breaches
}

/// Each member naming a restricted package outside the directory its row permits.
#[must_use]
pub fn package_breaches(members: &[Member]) -> Vec<String> {
    let mut breaches = Vec::new();
    for member in members {
        for (package, prefix) in PACKAGE_DIRECTORIES {
            if !member.directory.starts_with(prefix)
                && member.dependencies.iter().any(|dependency| dependency == package)
            {
                breaches.push(format!(
                    "{} ({}) depends on {package}, which only a package under {prefix} may name",
                    member.name, member.directory
                ));
            }
        }
    }
    breaches
}
