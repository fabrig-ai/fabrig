//! Rules for installing the fail-stop hook (skein/docs/foundation/programming-model.md, 2).

use std::path::Path;

use serde_json::Value;

use crate::cli::{Exception, judged, source_path};

/// A bin target: its package, its name and its source's path from the workspace's root.
#[derive(Debug, PartialEq, Eq)]
pub struct Binary {
    pub package: String,
    pub name: String,
    pub path: String,
}

/// The bin targets in `cargo metadata`'s output, in its order: a `path` from its
/// `workspace_root`; a package or target of another shape is an error.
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
            if kind.contains(&"bin") {
                binaries.push(Binary { package: package_name.to_owned(), name: name.to_owned(), path });
            }
        }
    }
    Ok(binaries)
}

/// Python's `\s`, including its four additional ASCII control separators.
fn whitespace(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// The script's `(?:\s+|//[^\n]*|(?:use|const)\s[^;]*;)*` followed by the call.
/// The states coexist: a comment may end before its newline, as regex backtracking permits.
fn hook_first(mut source: &str) -> bool {
    let mut prefix = true;
    let mut comment = false;
    let mut item = false;
    let mut dispatched = false;
    while let Some(ch) = source.chars().next() {
        prefix |= comment;
        if prefix
            && !dispatched
            && let Some(rest) = source.strip_prefix("skein_shell::helper::dispatch();")
        {
            dispatched = true;
            source = rest;
            continue;
        }
        if prefix && source.starts_with("skein_fail_stop::install();") {
            return true;
        }
        if prefix && let Some(rest) = source.strip_prefix("//") {
            comment = true;
            prefix = false;
            source = rest;
            continue;
        }
        if prefix
            && ["use", "const"].iter().any(|keyword| {
                source.strip_prefix(keyword).and_then(|rest| rest.chars().next()).is_some_and(whitespace)
            })
        {
            item = true;
        }
        prefix = (prefix && whitespace(ch)) || (item && ch == ';');
        item &= ch != ';';
        comment &= ch != '\n';
        source = &source[ch.len_utf8()..];
    }
    false
}

/// Whether `source` has a `fn main()` and each one installs the hook first.
#[must_use]
pub fn installs_first(mut source: &str) -> bool {
    let mut found = false;
    while let Some((before, after)) = source.split_once("fn main()") {
        source = after;
        if before.chars().next_back().is_some_and(|ch| ch.is_alphanumeric() || ch == '_') {
            continue;
        }
        let Some((_, body)) = after.split_once('{') else { break };
        found = true;
        if !hook_first(body) {
            return false;
        }
        source = body;
    }
    found
}

/// Unexcepted breaches as `PACKAGE BINARY: PATH: why`, followed by any unused exceptions.
#[must_use]
pub fn breaches<'a, F>(binaries: &[Binary], exceptions: &[Exception], read: F) -> Vec<String>
where
    F: Fn(&Binary) -> Result<&'a str, String>,
{
    let mut failures = Vec::new();
    let mut excepted = Vec::new();
    for binary in binaries {
        let why = match read(binary) {
            Ok(source) if installs_first(source) => continue,
            Ok(_) => "main does not install skein_fail_stop's hook first".to_owned(),
            Err(why) => format!("cannot read source: {why}"),
        };
        let name = format!("{} {}", binary.package, binary.name);
        if exceptions.iter().any(|exception| exception.what == name) {
            excepted.push(name);
        } else {
            failures.push(format!("{name}: {}: {why}", binary.path));
        }
    }
    // These names are already excepted, so judged only reports unused exceptions.
    failures.extend(judged("fail-stop", &excepted, exceptions));
    failures
}
