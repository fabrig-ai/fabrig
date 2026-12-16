//! Shared metadata and module-tree readers (tools/crates/design.md, 2.1 and 3).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;
use snapshot::Snapshot;

pub mod binaries;
pub mod check_counts;
pub mod cli;
pub mod cli_names;
pub mod client_layouts;
pub mod client_releases;
pub mod codec_arrays;
pub mod codec_impls;
pub mod codecs;
pub mod decoders;
pub mod direction;
pub mod fail_stop;
pub mod features;
pub mod fixture_paths;
pub mod formats;
pub mod generated_tests;
pub mod github;
pub mod host_tools;
pub mod layers;
pub mod outward;
pub mod reads;
pub mod schema_texts;
pub mod shared_test_code;
pub mod sizes;
pub mod skein_worlds;
pub mod smith;
pub mod snapshot;
pub mod temper_process;

// Git's `*.rs` matches the suffix exactly, including nested paths and a file named `.rs`.
#[expect(clippy::case_sensitive_file_extension_comparisons, reason = "match Git's case-sensitive pathspec")]
fn rust_paths(snapshot: &snapshot::Snapshot) -> impl Iterator<Item = &str> {
    snapshot.paths().iter().map(String::as_str).filter(|path| path.ends_with(".rs"))
}

/// The destination commit supplied by the landing gate. Local runs choose their own Git base.
#[must_use]
pub fn gate_landing_base() -> Option<String> {
    let value = std::env::var_os("CI_GATE_LANDING_BASE")?;
    let commit = value.into_string().expect("gate landing base is a hexadecimal commit ID");
    assert!(
        matches!(commit.len(), 40 | 64) && commit.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid gate landing base: {commit:?}"
    );
    eprintln!("historical comparison uses gate landing base {commit}");
    Some(commit)
}

/// One Cargo target, including whether Cargo builds its test binary (section 2.4).
#[derive(Debug)]
pub struct Target {
    pub name: String,
    pub kinds: Vec<String>,
    pub root: PathBuf,
    pub test: bool,
}

/// A workspace member and all its targets.
#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub directory: PathBuf,
    pub targets: Vec<Target>,
}

fn normalized(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => assert!(result.pop(), "{} leaves its root", path.display()),
            Component::CurDir => (),
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => result.push(part),
        }
    }
    result
}

/// Read every workspace member and target from Cargo's metadata JSON.
///
/// # Errors
/// Returns a diagnostic for malformed JSON, missing workspace members, or
/// unreadable fields. Package-field diagnostics name the package.
pub fn packages(metadata: &str) -> Result<Vec<Package>, String> {
    let metadata: Value = serde_json::from_str(metadata).map_err(|why| format!("metadata: {why}"))?;
    let members = metadata["workspace_members"].as_array().ok_or("metadata: no workspace_members array")?;
    let members = members
        .iter()
        .map(|member| member.as_str().ok_or("metadata: invalid workspace member"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut missing = members.clone();
    let mut packages = Vec::new();
    for package in metadata["packages"].as_array().ok_or("metadata: no packages array")? {
        let id = package["id"].as_str().ok_or("metadata: no package id")?;
        if !members.contains(id) {
            continue;
        }
        missing.remove(id);
        let name = package["name"].as_str().ok_or("metadata: no package name")?;
        let manifest = package["manifest_path"].as_str().ok_or_else(|| format!("{name}: no manifest_path"))?;
        let directory = Path::new(manifest).parent().ok_or_else(|| format!("{name}: no manifest directory"))?;
        let mut targets = Vec::new();
        for target in package["targets"].as_array().ok_or_else(|| format!("{name}: no targets array"))? {
            let kinds = target["kind"].as_array().ok_or_else(|| format!("{name}: no target kind array"))?;
            let kinds = kinds
                .iter()
                .map(|kind| kind.as_str().map(str::to_owned).ok_or_else(|| format!("{name}: invalid target kind")))
                .collect::<Result<Vec<_>, _>>()?;
            let target_name = target["name"].as_str().ok_or_else(|| format!("{name}: no target name"))?;
            let source = target["src_path"].as_str().ok_or_else(|| format!("{name}: no target src_path"))?;
            let test = target["test"].as_bool().ok_or_else(|| format!("{name}: no target test flag"))?;
            targets.push(Target { name: target_name.to_owned(), kinds, root: normalized(Path::new(source)), test });
        }
        packages.push(Package { name: name.to_owned(), directory: normalized(directory), targets });
    }
    if !missing.is_empty() {
        return Err("metadata: workspace member missing from packages".to_owned());
    }
    Ok(packages)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'a> {
    Word(&'a str),
    String(&'a str),
    Symbol(u8),
    Literal,
}

/// A byte scan, not a Rust parse. Checks decode only the string tokens they need.
fn tokens(source: &str) -> Vec<Token<'_>> {
    located_tokens(source).into_iter().map(|(_, token)| token).collect()
}

/// First line naming an identifier outside comments and literals.
#[must_use]
pub fn identifier_line(source: &str, identifier: &str) -> Option<usize> {
    located_tokens(source)
        .into_iter()
        .find(|(_, token)| *token == Token::Word(identifier))
        .map(|(at, _)| source[..at].bytes().filter(|byte| *byte == b'\n').count() + 1)
}

// The non-ASCII members of Rust's Pattern_White_Space set, in UTF-8.
fn non_ascii_whitespace(bytes: &[u8]) -> usize {
    match bytes {
        [0xc2, 0x85, ..] => 2,
        [0xe2, 0x80, 0x8e | 0x8f | 0xa8 | 0xa9, ..] => 3,
        _ => 0,
    }
}

fn located_tokens(source: &str) -> Vec<(usize, Token<'_>)> {
    let bytes = source.as_bytes();
    let mut result = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let rest = &bytes[at..];
        if rest[0].is_ascii_whitespace() || rest[0] == b'\x0b' {
            at += 1;
        } else if rest[0] >= 128
            && let length = non_ascii_whitespace(rest)
            && length > 0
        {
            at += length;
        } else if rest.starts_with(b"//") {
            at += rest.iter().position(|byte| *byte == b'\n').unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            at += 2;
            let mut depth = 1;
            while at < bytes.len() && depth > 0 {
                if bytes[at..].starts_with(b"/*") {
                    depth += 1;
                    at += 2;
                } else if bytes[at..].starts_with(b"*/") {
                    depth -= 1;
                    at += 2;
                } else {
                    at += 1;
                }
            }
        } else if let Some((length, string)) = literal(rest) {
            result.push((start, if string { Token::String(&source[at..at + length]) } else { Token::Literal }));
            at += length;
        } else if rest[0].is_ascii_alphabetic() || rest[0] == b'_' || rest[0] >= 128 {
            let length = rest
                .iter()
                .enumerate()
                .position(|(index, byte)| {
                    if *byte < 128 {
                        !byte.is_ascii_alphanumeric() && *byte != b'_'
                    } else {
                        non_ascii_whitespace(&rest[index..]) > 0
                    }
                })
                .unwrap_or(rest.len());
            result.push((start, Token::Word(&source[at..at + length])));
            at += length;
        } else {
            result.push((start, Token::Symbol(rest[0])));
            at += 1;
        }
    }
    result
}

/// Literal `include_str!` inputs and their byte offsets, excluding comments and string contents.
#[must_use]
pub fn schema_includes(source: &str) -> Vec<(&str, usize)> {
    let tokens = located_tokens(source);
    tokens
        .windows(5)
        .filter_map(|tokens| match tokens {
            [
                (at, Token::Word("include_str")),
                (_, Token::Symbol(b'!')),
                (_, Token::Symbol(open)),
                (_, Token::String(input)),
                (_, Token::Symbol(close)),
            ] if [(b'(', b')'), (b'[', b']'), (b'{', b'}')].contains(&(*open, *close)) => Some((*input, *at)),
            _ => None,
        })
        .collect()
}

/// Literal scenario arguments to `Exclusion::new` and their source lines,
/// including in macro bodies, but not in comments or literal contents.
#[must_use]
pub fn exclusion_scenarios(source: &str) -> Vec<(String, usize)> {
    if !source.contains("Exclusion") {
        return Vec::new();
    }
    located_tokens(source)
        .windows(7)
        .filter_map(|tokens| match tokens {
            [
                (at, Token::Word("Exclusion")),
                (_, Token::Symbol(b':')),
                (_, Token::Symbol(b':')),
                (_, Token::Word("new")),
                (_, Token::Symbol(b'(')),
                (_, scenario @ Token::String(_)),
                (_, Token::Symbol(b',' | b')')),
            ] => string(scenario).map(|name| (name, source[..*at].bytes().filter(|byte| *byte == b'\n').count() + 1)),
            _ => None,
        })
        .collect()
}

/// Lines implementing the codec traits, including inside macro bodies.
/// Comments and literals are not code; generic bounds are not implementations.
#[must_use]
pub fn codec_implementation_lines(source: &str) -> Vec<usize> {
    if !source.contains("impl") || (!source.contains("Record") && !source.contains("Field")) {
        return Vec::new();
    }
    scan_codec_implementation_lines(source)
}

fn scan_codec_implementation_lines(source: &str) -> Vec<usize> {
    let tokens = located_tokens(source);
    let mut lines = Vec::new();
    for (at, (offset, token)) in tokens.iter().enumerate() {
        if *token != Token::Word("impl") {
            continue;
        }
        let mut header = tokens[at + 1..].iter().map(|(_, token)| *token).peekable();
        skip_generics(&mut header);
        let mut name = None;
        loop {
            match header.peek() {
                Some(Token::Word(_)) => name = header.next(),
                Some(Token::Symbol(b':')) => {
                    header.next();
                    continue;
                }
                Some(Token::String(_) | Token::Literal | Token::Symbol(_)) | None => break,
            }
            if header.peek() != Some(&Token::Symbol(b':')) {
                break;
            }
        }
        skip_generics(&mut header);
        if matches!(name, Some(Token::Word("Record" | "Field"))) && header.next() == Some(Token::Word("for")) {
            lines.push(source[..*offset].bytes().filter(|byte| *byte == b'\n').count() + 1);
        }
    }
    lines
}

fn skip_generics<'a>(tokens: &mut std::iter::Peekable<impl Iterator<Item = Token<'a>>>) {
    if tokens.peek() != Some(&Token::Symbol(b'<')) {
        return;
    }
    let mut depth = 0;
    let mut previous = None;
    for token in tokens.by_ref() {
        match token {
            Token::Symbol(b'<') => depth += 1,
            Token::Symbol(b'>') if previous != Some(Token::Symbol(b'-')) => depth -= 1,
            Token::Word(_) | Token::String(_) | Token::Literal | Token::Symbol(_) => (),
        }
        if depth == 0 {
            break;
        }
        previous = Some(token);
    }
}

/// Returns the entire literal's length, distinguishing strings from byte/C strings
/// and characters. An apostrophe introducing a lifetime is not a character.
fn literal(bytes: &[u8]) -> Option<(usize, bool)> {
    let prefix = usize::from(bytes.starts_with(b"b") || bytes.starts_with(b"c"));
    let rest = &bytes[prefix..];
    if rest.starts_with(b"r") {
        let hashes = rest[1..].iter().take_while(|byte| **byte == b'#').count();
        if rest.get(1 + hashes) == Some(&b'"') {
            let mut at = prefix + hashes + 2;
            while at < bytes.len() {
                if bytes[at] == b'"'
                    && bytes.get(at + 1..at + 1 + hashes).is_some_and(|tail| tail.iter().all(|byte| *byte == b'#'))
                {
                    return Some((at + 1 + hashes, prefix == 0));
                }
                at += 1;
            }
            return Some((bytes.len(), prefix == 0));
        }
    }
    if rest.starts_with(b"\"") {
        let mut at = prefix + 1;
        while at < bytes.len() {
            if bytes[at] == b'"' {
                return Some((at + 1, prefix == 0));
            }
            at += if bytes[at] == b'\\' { 2 } else { 1 };
        }
        return Some((bytes.len(), prefix == 0));
    }
    if rest.starts_with(b"'") {
        let mut at = prefix + 1;
        if bytes.get(at) == Some(&b'\\') {
            at += 2;
            if bytes.get(at - 1) == Some(&b'u') && bytes.get(at) == Some(&b'{') {
                at += bytes[at..].iter().position(|byte| *byte == b'}')? + 1;
            } else if bytes.get(at - 1) == Some(&b'x') {
                at += 2;
            }
        } else {
            let first = *bytes.get(at)?;
            at += if first < 128 {
                1
            } else if first < 224 {
                2
            } else if first < 240 {
                3
            } else {
                4
            };
        }
        if bytes.get(at) == Some(&b'\'') {
            return Some((at + 1, false));
        }
    }
    None
}

/// Whether bracket tokens could contain an array with an element other than `u8`.
/// This conservative prefilter skips comments and literals; candidates still need
/// a Rust parse to distinguish array types from expressions and macro bodies.
#[must_use]
pub fn may_have_counted_arrays(source: &str) -> bool {
    let tokens = tokens(source);
    let mut brackets = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Token::Symbol(b'[') => {
                let fixed = tokens.get(index + 1) == Some(&Token::Word("u8"))
                    && tokens.get(index + 2) == Some(&Token::Symbol(b';'));
                brackets.push(fixed);
            }
            Token::Symbol(b']') => {
                brackets.pop();
            }
            Token::Symbol(b';') if brackets.last() == Some(&false) => return true,
            Token::Word(_) | Token::String(_) | Token::Symbol(_) | Token::Literal => (),
        }
    }
    false
}

/// A record module's family stem, distinguished from glue by the generator's
/// header (tools/crates/design.md, 2.2). Non-Rust files and directories are not records.
///
/// # Errors
/// Returns an error when a Rust file's metadata or source cannot be read.
pub fn record_family<'a>(snapshot: &'a Snapshot, path: &Path) -> Result<Option<String>, &'a std::io::Error> {
    Ok(record_source(snapshot, path)?.map(|_| path.file_stem().expect("Rust file stem").to_string_lossy().into_owned()))
}

/// Read a generated record module once, distinguishing it from glue and maps
/// translations by its header (skein/docs/design/data/codec/maps.md, 4).
/// Translation modules, non-Rust files and directories are not records.
///
/// # Errors
/// Returns an error when a Rust file's metadata or source cannot be read.
pub fn record_source<'a>(snapshot: &'a Snapshot, path: &Path) -> Result<Option<&'a str>, &'a std::io::Error> {
    if path.extension().is_none_or(|extension| extension != "rs") || !snapshot.file(path)? {
        return Ok(None);
    }
    let source = snapshot.text(path)?;
    let header = source.lines().next().unwrap_or_default();
    let records =
        header.starts_with("// Generated by skein-codegen from ") && !header.ends_with(" and its maps. Do not edit.");
    Ok(records.then_some(source))
}

/// Whether generated record code holds `cfg(test)` or `#[test]` outside
/// comments and literals (tools/crates/design.md, 3.4). Whitespace and comments
/// between the tokens do not change the finding.
#[must_use]
pub fn has_test_code(source: &str) -> bool {
    let tokens = tokens(source);
    tokens
        .windows(4)
        .any(|window| window == [Token::Word("cfg"), Token::Symbol(b'('), Token::Word("test"), Token::Symbol(b')')])
        || tokens.windows(4).any(|window| {
            window == [Token::Symbol(b'#'), Token::Symbol(b'['), Token::Word("test"), Token::Symbol(b']')]
        })
}

fn string(token: &Token<'_>) -> Option<String> {
    if let Token::String(text) = token {
        syn::parse_str::<syn::LitStr>(text).ok().map(|literal| literal.value())
    } else {
        None
    }
}

/// An include consumes its whole token group, even when it is unsupported.
fn include_path(tokens: &[Token<'_>], package: &Path, file: &Path) -> Result<Option<PathBuf>, String> {
    let tokens = tokens.strip_suffix(&[Token::Symbol(b',')]).unwrap_or(tokens);
    if tokens.windows(5).any(|window| {
        window.starts_with(&[Token::Word("env"), Token::Symbol(b'!'), Token::Symbol(b'(')])
            && string(&window[3]).as_deref() == Some("OUT_DIR")
            && window[4] == Token::Symbol(b')')
    }) {
        return Ok(None);
    }
    if let [value @ Token::String(_)] = tokens {
        return Ok(Some(file.parent().expect("source directory").join(string(value).expect("string literal"))));
    }
    if let [
        Token::Word("concat"),
        Token::Symbol(b'!'),
        Token::Symbol(b'('),
        Token::Word("env"),
        Token::Symbol(b'!'),
        Token::Symbol(b'('),
        variable,
        Token::Symbol(b')'),
        Token::Symbol(b','),
        suffix,
        Token::Symbol(b')'),
    ] = tokens
        && string(variable).as_deref() == Some("CARGO_MANIFEST_DIR")
        && let Some(suffix) = string(suffix)
        && let Some(relative) = suffix.strip_prefix('/')
    {
        return Ok(Some(package.join(relative)));
    }
    Err(format!("{}: unsupported include! form", file.display()))
}

/// Both directories are needed by the Reference's items.mod.outlined.path rules:
/// top-level path attributes use the file's parent, while default child modules
/// and path attributes inside inline modules use the module's directory.
#[derive(Clone)]
struct Directories {
    module: PathBuf,
    attribute: PathBuf,
}

fn source_modules(
    snapshot: &Snapshot,
    package: &Path,
    file: &Path,
    root: bool,
    source: &str,
) -> (Vec<PathBuf>, Vec<String>) {
    if !source.contains("mod") && !source.contains("include") {
        return (Vec::new(), Vec::new());
    }
    let parent = file.parent().expect("source directory");
    let module = if root || file.file_name().is_some_and(|name| name == "mod.rs") {
        parent.to_path_buf()
    } else {
        parent.join(file.file_stem().expect("source file stem"))
    };
    let mut directories = Directories { module, attribute: parent.to_path_buf() };
    let mut braces = Vec::new();
    let mut path = None;
    let tokens = tokens(source);
    let mut files = Vec::new();
    let mut failures = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        let rest = &tokens[at..];
        if rest.starts_with(&[Token::Symbol(b'#'), Token::Symbol(b'[')]) {
            let start = at + 2;
            at = group_end(&tokens, at + 1, b'[', b']');
            if let [Token::Word("path"), Token::Symbol(b'='), value] = &tokens[start..at - 1] {
                path = string(value);
            }
        } else if let [Token::Word("mod"), Token::Word(name), Token::Symbol(end @ (b';' | b'{')), ..] = rest {
            let explicit = path.take().map(|path| directories.attribute.join(path));
            if *end == b'{' {
                let module = explicit.unwrap_or_else(|| directories.module.join(name));
                braces.push(directories);
                directories = Directories { attribute: module.clone(), module };
            } else if let Some(explicit) = explicit {
                files.push(explicit);
            } else {
                let flat = directories.module.join(format!("{name}.rs"));
                let nested = directories.module.join(name).join("mod.rs");
                let nested_is_file = snapshot.is_file(&nested);
                if snapshot.is_file(&flat) && nested_is_file {
                    failures.push(format!(
                        "{}: mod {name} has both {} and {}",
                        file.display(),
                        flat.display(),
                        nested.display()
                    ));
                } else {
                    files.push(if nested_is_file { nested } else { flat });
                }
            }
            at += 3;
        } else if rest.starts_with(&[Token::Word("include"), Token::Symbol(b'!')]) {
            let start = at + 3;
            let delimiters = match rest.get(2) {
                Some(Token::Symbol(b'(')) => Some((b'(', b')')),
                Some(Token::Symbol(b'[')) => Some((b'[', b']')),
                Some(Token::Symbol(b'{')) => Some((b'{', b'}')),
                Some(Token::Word(_) | Token::String(_) | Token::Symbol(_) | Token::Literal) | None => None,
            };
            let included = if let Some((open, close)) = delimiters {
                at = group_end(&tokens, at + 2, open, close);
                if open == b'(' {
                    include_path(&tokens[start..at - 1], package, file)
                } else {
                    Err(format!("{}: unsupported include! form", file.display()))
                }
            } else {
                at += 2;
                Err(format!("{}: unsupported include! form", file.display()))
            };
            match included {
                Ok(Some(path)) => files.push(path),
                Ok(None) => (),
                Err(why) => failures.push(why),
            }
        } else {
            if rest[0] == Token::Symbol(b'{') {
                braces.push(directories.clone());
            } else if rest[0] == Token::Symbol(b'}') {
                if let Some(previous) = braces.pop() {
                    directories = previous;
                }
                path = None;
            } else if rest[0] == Token::Symbol(b';') {
                path = None;
            }
            at += 1;
        }
    }
    (files, failures)
}

fn group_end(tokens: &[Token<'_>], start: usize, open: u8, close: u8) -> usize {
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        if *token == Token::Symbol(open) {
            depth += 1;
        } else if *token == Token::Symbol(close) {
            depth -= 1;
            if depth == 0 {
                return index + 1;
            }
        }
    }
    tokens.len()
}

/// Source files with their line counts, and every source-reading failure.
#[derive(Debug, Default)]
pub struct Tree {
    pub files: BTreeMap<PathBuf, usize>,
    pub failures: Vec<String>,
}

/// Read a target's sources by tools/crates/design.md, 2.1, including test modules.
/// Unreadable sources and unsupported includes are recorded in `Tree::failures`.
#[must_use]
pub fn module_tree(snapshot: &Snapshot, package: &Path, root: &Path) -> Tree {
    Trees::new(snapshot).tree(package, root)
}

struct Scan {
    lines: Option<usize>,
    children: Vec<PathBuf>,
    failures: Vec<String>,
}

/// One run's module-tree reader (tools/crates/design.md, 3). The snapshot
/// keeps the texts; this reader shares scans by file, root role and package.
/// Read failures remain findings in every tree that reaches the file.
pub struct Trees<'a> {
    snapshot: &'a Snapshot,
    sources: BTreeSet<PathBuf>,
    scans: BTreeMap<(PathBuf, bool, PathBuf), Scan>,
}

impl<'a> Trees<'a> {
    /// Read all sources from one snapshot.
    #[must_use]
    pub fn new(snapshot: &'a Snapshot) -> Self {
        Self { snapshot, sources: BTreeSet::new(), scans: BTreeMap::new() }
    }

    /// Distinct source paths the reader requested, including unreadable ones.
    #[must_use]
    pub fn read(&self) -> usize {
        self.sources.len()
    }

    fn scan(&mut self, package: &Path, file: &Path, root: bool) -> &Scan {
        let key = (file.to_path_buf(), root, package.to_path_buf());
        self.scans.entry(key).or_insert_with(|| {
            self.sources.insert(file.to_path_buf());
            match self.snapshot.text(file) {
                Ok(source) => {
                    let (children, failures) = source_modules(self.snapshot, package, file, root, source);
                    Scan { lines: Some(source.lines().count()), children, failures }
                }
                Err(why) => {
                    Scan { lines: None, children: Vec::new(), failures: vec![format!("{}: {why}", file.display())] }
                }
            }
        })
    }

    /// Read one target's tree by section 2.1, sharing reads and scans with the run.
    /// Unreadable sources and unsupported includes are recorded in `Tree::failures`.
    #[must_use]
    pub fn tree(&mut self, package: &Path, root: &Path) -> Tree {
        let mut tree = Tree::default();
        let mut seen = BTreeSet::new();
        let mut pending = vec![(normalized(root), true)];
        while let Some((file, root)) = pending.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            let scan = self.scan(package, &file, root);
            if let Some(lines) = scan.lines {
                tree.files.insert(file, lines);
            }
            tree.failures.extend(scan.failures.iter().cloned());
            pending.extend(scan.children.iter().map(|path| (normalized(path), false)));
        }
        tree
    }
}
