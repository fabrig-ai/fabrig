//! Rules for binary layout, plumbing and manifests (skein/docs/foundation/cli.md, 2, 3 and 9),
//! and the gate on jig's core access (tools/repository-step/design.md, 3).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use memchr::memmem::Finder;
use serde_json::Value;

use crate::{rust_paths, snapshot::Snapshot};

/// What a check excepts, and when it stops doing so (skein/docs/foundation/cli.md, 9).
pub struct Exception {
    pub what: &'static str,
    pub until: &'static str,
}

/// The `until` value for permanent fuzz-target exceptions (skein/docs/foundation/cli.md, 9).
pub const FUZZ_TARGET_UNTIL: &str = "never: a fuzz target";

/// The findings no exception names, and the exceptions that name no
/// finding, as one failure message; `None` when there is no failure.
/// Unmatched fuzz-target exceptions pass until the HTTP world's targets are built.
#[must_use]
pub fn judged(check: &str, findings: &[String], exceptions: &[Exception]) -> Option<String> {
    let mut failures = Vec::new();
    for finding in findings {
        if !exceptions.iter().any(|exception| exception.what == finding) {
            failures.push(format!("{check}: {finding}"));
        }
    }
    for exception in exceptions {
        // Remove the `until` guard when the HTTP world's targets are built (skein/docs/foundation/cli.md, 9).
        if exception.until != FUZZ_TARGET_UNTIL && !findings.iter().any(|finding| finding == exception.what) {
            failures.push(format!(
                "{check}: {} (until {}): remove it: the check's exceptions only shrink",
                exception.what, exception.until
            ));
        }
    }
    (!failures.is_empty()).then(|| failures.join("\n"))
}

/// A bin target, and whether its package has no library and no other bin.
#[derive(Debug)]
pub struct Binary {
    pub package: String,
    pub name: String,
    pub path: String,
    pub alone: bool,
}

/// Cargo preserves `..` in target paths; resolve them without leaving the workspace.
///
/// # Errors
/// `source` does not name a path within `root`.
pub fn source_path(root: &Path, source: &str) -> Result<String, String> {
    let relative =
        Path::new(source).strip_prefix(root).map_err(|why| format!("{source}: outside workspace_root: {why}"))?;
    let mut path = PathBuf::new();
    for part in relative.components() {
        match part {
            Component::Normal(part) => path.push(part),
            Component::ParentDir if path.pop() => (),
            Component::CurDir => (),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("{source}: not a source within workspace_root"));
            }
        }
    }
    if path.as_os_str().is_empty() {
        return Err(format!("{source}: not a source within workspace_root"));
    }
    Ok(path.to_string_lossy().into_owned())
}

/// The bin targets in `cargo metadata`, with each package's layout marked.
///
/// # Errors
/// The metadata or a target path cannot be read.
pub fn binaries(metadata: &str) -> Result<Vec<Binary>, String> {
    let metadata: Value = serde_json::from_str(metadata).map_err(|why| format!("metadata: {why}"))?;
    let root = metadata["workspace_root"].as_str().ok_or("metadata: no workspace_root string")?;
    let root = Path::new(root);
    if !root.is_absolute() {
        return Err("metadata: workspace_root is not absolute".to_owned());
    }
    let packages = metadata["packages"].as_array().ok_or("metadata: no packages array")?;
    let mut binaries = Vec::new();
    for package in packages {
        let package_name = package["name"].as_str().ok_or("metadata: no package name string")?;
        let targets = package["targets"].as_array().ok_or_else(|| format!("{package_name}: no targets array"))?;
        let mut bins = Vec::new();
        let mut library = false;
        for target in targets {
            let name = target["name"].as_str().ok_or_else(|| format!("{package_name}: no target name string"))?;
            let context = format!("{package_name} {name}");
            let kind = target["kind"].as_array().ok_or_else(|| format!("{context}: no kind array"))?;
            let kind = kind
                .iter()
                .map(|kind| kind.as_str().ok_or_else(|| format!("{context}: a kind is not a string")))
                .collect::<Result<Vec<_>, _>>()?;
            let source = target["src_path"].as_str().ok_or_else(|| format!("{context}: no src_path string"))?;
            let path = source_path(root, source).map_err(|why| format!("{context}: {why}"))?;
            library |=
                kind.iter().any(|kind| ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"].contains(kind));
            if kind.contains(&"bin") {
                bins.push(Binary { package: package_name.to_owned(), name: name.to_owned(), path, alone: false });
            }
        }
        let alone = bins.len() == 1 && !library;
        for mut bin in bins {
            bin.alone = alone;
            binaries.push(bin);
        }
    }
    Ok(binaries)
}

/// Binaries that do not have the required package and source layout.
#[must_use]
pub fn layout_findings(binaries: &[Binary]) -> Vec<String> {
    binaries
        .iter()
        .filter(|binary| {
            !binary.alone
                || binary.package != binary.name
                || !["skein", "smith", "jig", "temper", "hearth"]
                    .iter()
                    .any(|tree| binary.path == format!("{tree}/bin/{}/main.rs", binary.name))
        })
        .map(|binary| format!("{} {}", binary.package, binary.name))
        .collect()
}

/// Binaries whose source exceeds 30 lines.
///
/// # Errors
/// `read` could not supply a binary's source.
pub fn main_findings<'a, F>(binaries: &[Binary], read: F) -> Result<Vec<String>, String>
where
    F: Fn(&Binary) -> Result<&'a str, String>,
{
    let mut findings = Vec::new();
    for binary in binaries {
        let source =
            read(binary).map_err(|why| format!("{} {}: {}: {why}", binary.package, binary.name, binary.path))?;
        if source.lines().count() > 30 {
            findings.push(format!("{} {}", binary.package, binary.name));
        }
    }
    Ok(findings)
}

// Spell the word in pieces so the checker does not itself name the module.
const ACCESS: &str = concat!("test_", "access");

/// Where the snapshot's listed Rust sources name jig's core access outside test paths.
/// Only files whose bytes contain the name are scanned as text.
///
/// # Errors
/// Names a Rust source that cannot be read or a file with the name that is not UTF-8.
pub fn snapshot_test_access_findings(snapshot: &Snapshot) -> Result<Vec<String>, String> {
    let mut findings = Vec::new();
    let finder = Finder::new(ACCESS.as_bytes());
    for path in rust_paths(snapshot) {
        let file = Path::new(path);
        let bytes = snapshot.bytes(file).map_err(|why| format!("{path}: {why}"))?;
        if finder.find(bytes).is_some() {
            let source = snapshot.text(file).map_err(|why| format!("{path}: {why}"))?;
            findings.extend(test_access_findings(path, source));
        }
    }
    Ok(findings)
}

/// Where a tracked Rust source names jig's core access outside a test path.
#[must_use]
pub fn test_access_findings(path: &str, source: &str) -> Vec<String> {
    const CORE_SRC: &str = "jig/crates/jig-domain-core/src";
    let (directory, file) = path.rsplit_once('/').unwrap_or(("", path));
    if (directory == CORE_SRC && (file == "lib.rs" || file.strip_suffix(".rs") == Some(ACCESS)))
        || file == "tests.rs"
        || directory.split('/').any(|part| part == "tests")
        || (crate::direction::tree(directory).is_some() && directory.split('/').nth(1) == Some("testing"))
    {
        return Vec::new();
    }
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| line.split(|ch: char| !ch.is_alphanumeric() && ch != '_').any(|word| word == ACCESS))
        .map(|(index, _)| format!("{path}:{}: only test sources may name {ACCESS}", index + 1))
        .collect()
}

/// A manifest's tables with blank lines and comments left out.
fn tables(source: &str) -> Result<Vec<(&str, Vec<&str>)>, String> {
    let mut tables = vec![("", Vec::new())];
    for line in source.lines().map(without_comment).map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let line = parts(line, '\0')?.first().copied().ok_or("no table header")?;
            tables.push((line.trim_matches(['[', ']']), Vec::new()));
        } else if let Some((_, lines)) = tables.last_mut() {
            lines.push(line);
        }
    }
    Ok(tables)
}

fn without_comment(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (at, ch) in line.char_indices() {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if delimiter == '"' && ch == '\\' {
                escaped = true;
            } else if ch == delimiter {
                quote = None;
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
        } else if ch == '#' {
            return &line[..at];
        }
    }
    line
}

/// Split outside strings, arrays and inline tables. Unsupported or incomplete
/// expressions fail, so a dependency line is never silently left unread.
fn parts(text: &str, separator: char) -> Result<Vec<&str>, String> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut brackets = Vec::new();
    for (at, ch) in text.char_indices() {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if delimiter == '"' && ch == '\\' {
                escaped = true;
            } else if ch == delimiter {
                quote = None;
            }
        } else if ch == '#' {
            if !brackets.is_empty() {
                return Err(format!("an expression the check does not read: {text}"));
            }
            result.push(text[start..at].trim());
            return Ok(result);
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
        } else if ch == '[' || ch == '{' {
            brackets.push(ch);
        } else if ch == ']' || ch == '}' {
            let expected = if ch == ']' { '[' } else { '{' };
            if brackets.pop() != Some(expected) {
                return Err(format!("an expression the check does not read: {text}"));
            }
        } else if ch == separator && brackets.is_empty() {
            result.push(text[start..at].trim());
            start = at + ch.len_utf8();
        }
    }
    if quote.is_some() || !brackets.is_empty() {
        return Err(format!("an expression the check does not read: {text}"));
    }
    result.push(text[start..].trim());
    Ok(result)
}

fn quoted(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|quote| *quote == '"' || *quote == '\'')?;
    text.strip_prefix(quote)?.strip_suffix(quote).filter(|text| !text.contains([quote, '\\']))
}

fn key(text: &str) -> Result<&str, String> {
    let text = text.trim();
    let name = quoted(text).unwrap_or(text);
    if name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
        return Err(format!("a key the check does not read: {text}"));
    }
    Ok(name)
}

/// The members the root manifest lists, without silently dropping an unread entry.
///
/// # Errors
/// The manifest has no readable workspace member list.
pub fn members(root: &str) -> Result<Vec<String>, String> {
    let (_, lines) =
        tables(root)?.into_iter().find(|(table, _)| *table == "workspace").ok_or("the root has no [workspace]")?;
    let start = lines
        .iter()
        .position(|line| line.split_once('=').is_some_and(|(name, _)| key(name) == Ok("members")))
        .ok_or("the root's [workspace] lists no members")?;
    let text = lines[start..].join("\n");
    let list = text
        .split_once('=')
        .and_then(|(_, rest)| rest.split_once('['))
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .ok_or("the root's [workspace] lists no members")?;
    parts(list, ',')?
        .into_iter()
        .filter(|item| !item.is_empty())
        .map(|item| quoted(item).map(str::to_owned).ok_or_else(|| format!("a member the check does not read: {item}")))
        .collect()
}

const DEPENDENCY_TABLES: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

#[derive(Default)]
struct Dependency {
    path: bool,
    workspace: bool,
    switches: bool,
}

fn feature_forms<'a>(table: &'a toml::Table, parents: &mut Vec<&'a str>, findings: &mut BTreeSet<&'a str>) {
    for (name, value) in table {
        match (parents.as_slice(), name.as_str()) {
            ([], "features") if value.is_table() => {
                findings.insert("[features]");
            }
            // Keep the existing dependency-name diagnostic for switches on dependencies.
            ([kind, dependency] | ["target", _, kind, dependency], "optional" | "default-features" | "features")
                if DEPENDENCY_TABLES.contains(kind) =>
            {
                findings.insert(dependency);
            }
            (_, "required-features" | "default-features" | "features") => {
                findings.insert(name);
            }
            _ => {}
        }
        parents.push(name);
        nested_feature_forms(value, parents, findings);
        let _parent = parents.pop();
    }
}

fn nested_feature_forms<'a>(value: &'a toml::Value, parents: &mut Vec<&'a str>, findings: &mut BTreeSet<&'a str>) {
    if let Some(table) = value.as_table() {
        feature_forms(table, parents, findings);
    } else if let Some(items) = value.as_array() {
        for item in items {
            nested_feature_forms(item, parents, findings);
        }
    }
}

fn attribute(dependency: &mut Dependency, line: &str) -> Result<(), String> {
    let (name, value) = line.split_once('=').ok_or_else(|| format!("an attribute the check does not read: {line}"))?;
    let name = key(name)?;
    if parts(value, ',')?.len() != 1 || value.trim().is_empty() {
        return Err(format!("an attribute the check does not read: {line}"));
    }
    dependency.path |= name == "path";
    dependency.workspace |= name == "workspace" && value.trim() == "true";
    dependency.switches |= ["optional", "default-features", "features"].contains(&name);
    Ok(())
}

fn dependency_line(dependencies: &mut BTreeMap<String, Dependency>, line: &str) -> Result<(), String> {
    let (name, value) = line.split_once('=').ok_or_else(|| format!("a dependency the check does not read: {line}"))?;
    let names = parts(name, '.')?;
    let name = key(names.first().ok_or("no dependency key")?)?;
    let dependency = dependencies.entry(name.to_owned()).or_default();
    if let [_, field] = names.as_slice() {
        return attribute(dependency, &format!("{field}={value}"));
    }
    if names.len() != 1 {
        return Err(format!("a dependency the check does not read: {line}"));
    }
    let values = parts(value, ',')?;
    let value = values.first().copied().ok_or("no dependency value")?;
    if values.len() != 1 {
        return Err(format!("a dependency the check does not read: {line}"));
    }
    if let Some(fields) = value.strip_prefix('{').and_then(|value| value.strip_suffix('}')) {
        for field in parts(fields, ',')?.into_iter().filter(|field| !field.is_empty()) {
            attribute(dependency, field)?;
        }
    } else if quoted(value).is_none() {
        return Err(format!("a dependency the check does not read: {line}"));
    }
    Ok(())
}

/// Feature switches and dependencies that neither name a path nor inherit.
///
/// # Errors
/// A table or entry is malformed or of a form the check cannot read.
pub fn manifest_findings(manifest: &str, source: &str, root: bool) -> Result<Vec<String>, String> {
    let mut findings = BTreeSet::new();
    for (table, lines) in tables(source).map_err(|why| format!("{manifest}: {why}"))? {
        let names = parts(table, '.').map_err(|why| format!("{manifest}: {why}"))?;
        let names: Vec<_> = names.into_iter().map(|name| quoted(name).unwrap_or(name)).collect();
        let dependency_at = names.iter().position(|name| DEPENDENCY_TABLES.contains(name));
        let Some(at) = dependency_at else { continue };
        let prefix = &names[..at];
        let permitted = if root {
            prefix == ["workspace"]
        } else {
            prefix.is_empty() || (prefix.len() == 2 && prefix.first() == Some(&"target"))
        };
        if !permitted {
            return Err(format!("{manifest}: a table the check does not read: [{table}]"));
        }
        let mut dependencies = BTreeMap::new();
        let tail = &names[at + 1..];
        let read = match tail {
            [] => lines.into_iter().try_for_each(|line| dependency_line(&mut dependencies, line)),
            [name] => {
                let name = key(name).map_err(|why| format!("{manifest}: {why}"))?;
                let dependency = dependencies.entry(name.to_owned()).or_default();
                lines.into_iter().try_for_each(|line| attribute(dependency, line))
            }
            _ => Err(format!("a table the check does not read: [{table}]")),
        };
        read.map_err(|why| format!("{manifest}: {why}"))?;
        for (name, dependency) in dependencies {
            if !root && !dependency.path && !dependency.workspace {
                findings.insert(format!("{manifest}: {name} is not inherited"));
            }
            if root && dependency.switches && dependency.path {
                findings.insert(format!("{manifest}: {name}"));
            }
        }
    }
    if !root {
        let table: toml::Table = source.parse().map_err(|why| format!("{manifest}: {why}"))?;
        let mut forms = BTreeSet::new();
        feature_forms(&table, &mut Vec::new(), &mut forms);
        findings.extend(forms.into_iter().map(|form| format!("{manifest}: {form}")));
    }
    Ok(findings.into_iter().collect())
}
