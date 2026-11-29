//! Rules for normal dependency closures (temper/docs/design/protocol/binaries.md, 4).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A tree's package patterns to permit or forbid.
#[derive(Debug)]
pub enum Rule {
    Only(&'static [&'static str]),
    Not(&'static [&'static str]),
}

/// One binary's package, its rules by tree, and its named exceptions with reasons.
#[derive(Debug)]
pub struct Row {
    pub package: &'static str,
    pub rules: &'static [(&'static str, Rule)],
    pub exceptions: &'static [(&'static str, &'static str)],
}

/// A breach of a binary's closure rule.
#[derive(Debug, PartialEq, Eq)]
pub enum Finding<'a> {
    Empty,
    LacksPackage,
    Excluded(&'a str),
    MissingException(&'a str),
    NeedlessException(&'a str),
}

fn pattern_matches(pattern: &str, name: &str) -> bool {
    if pattern.ends_with('-') { name.starts_with(pattern) } else { name == pattern }
}

fn excluded(row: &Row, name: &str, tree: Option<&str>) -> bool {
    row.rules.iter().any(|(ruled_tree, rule)| {
        tree == Some(*ruled_tree)
            && match rule {
                Rule::Only(patterns) => !patterns.iter().any(|pattern| pattern_matches(pattern, name)),
                Rule::Not(patterns) => patterns.iter().any(|pattern| pattern_matches(pattern, name)),
            }
    })
}

/// The rule and exception breaches in one binary's closure.
#[must_use]
pub fn findings<'a>(row: &'a Row, closure: &'a [(String, Option<String>)]) -> Vec<Finding<'a>> {
    let mut findings = Vec::new();
    if closure.is_empty() {
        findings.push(Finding::Empty);
    }
    if !closure.iter().any(|(name, _)| name == row.package) {
        findings.push(Finding::LacksPackage);
    }
    for (name, tree) in closure {
        if excluded(row, name, tree.as_deref()) && !row.exceptions.iter().any(|(exception, _)| name == exception) {
            findings.push(Finding::Excluded(name));
        }
    }
    for &(name, _) in row.exceptions {
        match closure.iter().find(|(package, _)| package == name) {
            None => findings.push(Finding::MissingException(name)),
            Some((_, tree)) => {
                if !excluded(row, name, tree.as_deref()) {
                    findings.push(Finding::NeedlessException(name));
                }
            }
        }
    }
    findings
}

/// The packages in one root's `cargo tree` output, with their workspace trees if any.
#[must_use]
pub fn closure(root: &Path, output: &str) -> Vec<(String, Option<String>)> {
    let mut packages: Vec<_> = output
        .lines()
        .map(|line| {
            let name = line.split_whitespace().next().expect("cargo tree package name").to_owned();
            let tree = line
                .split_once(" (")
                .and_then(|(_, tail)| tail.split_once(')'))
                .and_then(|(path, _)| Path::new(path).strip_prefix(root).ok())
                .and_then(|path| path.components().next())
                .map(|tree| tree.as_os_str().to_string_lossy().into_owned());
            (name, tree)
        })
        .collect();
    packages.sort();
    packages.dedup();
    packages
}

/// The packages in a closure and their workspace trees, if any.
pub type Closure = Vec<(String, Option<String>)>;

/// Workspace feature unification gives each selected root the same resolution as
/// selecting it alone. Cargo deduplicates across roots: retain edges by package
/// and feature set, then follow them from each root.
///
/// # Errors
/// The tree is unreadable or has distinct expansions with the same printed
/// identity; the caller must read the roots separately rather than merge them.
pub fn closures<'a>(root: &Path, output: &'a str) -> Result<BTreeMap<&'a str, Closure>, String> {
    let mut nodes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut roots = BTreeMap::new();
    let mut parents: Vec<(&str, bool)> = Vec::new();
    let mut expanded = BTreeSet::new();
    for line in output.lines().filter(|line| !line.is_empty()) {
        let end = line.find(|ch: char| !ch.is_ascii_digit()).ok_or_else(|| format!("tree: no package in {line:?}"))?;
        let depth: usize = line[..end].parse().map_err(|why| format!("tree: invalid depth in {line:?}: {why}"))?;
        if depth > parents.len() {
            return Err(format!("tree: depth skips a parent in {line:?}"));
        }
        let printed = &line[end..];
        let repeated = printed.strip_suffix(" (*)");
        let key = repeated.unwrap_or(printed);
        let ambiguous = repeated.is_none() && !expanded.insert(key);
        if ambiguous && nodes.get(key).is_some_and(|children| !children.is_empty()) {
            return Err(format!("tree: distinct expansions of {key}"));
        }
        let (package, _) = key.rsplit_once('|').ok_or_else(|| format!("tree: no features in {line:?}"))?;
        let (name, _) = package.split_once(" v").ok_or_else(|| format!("tree: invalid package in {line:?}"))?;
        parents.truncate(depth);
        nodes.entry(key).or_default();
        if let Some(&(parent, ambiguous)) = parents.last() {
            if ambiguous {
                return Err(format!("tree: distinct expansions of {parent}"));
            }
            nodes.entry(parent).or_default().insert(key);
        } else if roots.insert(name, key).is_some() {
            return Err(format!("tree: repeated root {name}"));
        }
        parents.push((key, ambiguous));
    }
    if roots.is_empty() {
        return Err("tree: no roots".to_owned());
    }
    let mut result = BTreeMap::new();
    for (name, key) in roots {
        let mut pending = vec![key];
        let mut seen = BTreeSet::new();
        while let Some(key) = pending.pop() {
            if seen.insert(key) {
                pending.extend(nodes.get(key).expect("every occurrence has a node"));
            }
        }
        let packages = seen
            .iter()
            .map(|key| key.rsplit_once('|').expect("package and features were read").0)
            .collect::<Vec<_>>()
            .join("\n");
        result.insert(name, closure(root, &packages));
    }
    Ok(result)
}
