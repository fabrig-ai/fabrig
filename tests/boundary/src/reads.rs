//! Reads outside a package's directory (tools/repository-step/design.md, 4).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

use toml::{
    Spanned,
    de::{DeTable, DeValue},
};

use crate::{Package, Token, located_tokens, snapshot::Snapshot, string};

pub const COUNTS_FILE: &str = "tests/boundary/reads-outside.txt";
const EXEMPT: &str = "fabrig-boundary";

#[derive(Default)]
struct Scan {
    reads: BTreeMap<String, Vec<String>>,
}

/// Scan member manifests and listed Rust files, then compare to the counts text.
/// The snapshot root and the member directories are absolute.
///
/// # Errors
/// Returns a diagnostic naming an unreadable source or an unreadable or invalid manifest.
pub fn findings(snapshot: &Snapshot, members: &[Package], recorded: &str) -> Result<Vec<String>, String> {
    let scan = scan(snapshot, members)?;
    let (counts, failures) = read_counts(members, snapshot, recorded);
    Ok(scan.compare(&counts, failures))
}

impl Scan {
    fn compare(&self, counts: &BTreeMap<&str, (usize, usize)>, mut failures: Vec<String>) -> Vec<String> {
        let keys: BTreeSet<_> = self.reads.keys().map(String::as_str).chain(counts.keys().copied()).collect();
        for key in keys {
            let reads = self.reads.get(key).map_or(&[][..], Vec::as_slice);
            let count = reads.len();
            let (recorded, line) = counts.get(key).copied().unwrap_or_default();
            if count > recorded {
                failures.push(format!("reads outside: {key}: {count}, recorded {recorded} ({COUNTS_FILE})"));
                failures.extend_from_slice(reads);
            } else if count == 0 && recorded > 0 {
                failures.push(format!(
                    "reads outside: {key} fell to 0 from {recorded}: remove its line ({COUNTS_FILE}:{line})"
                ));
            } else if count < recorded {
                failures.push(format!(
                    "reads outside: {key} fell to {count} from {recorded}: write \"{key} {count}\" in {COUNTS_FILE}"
                ));
            }
        }
        failures
    }
}

fn read_counts<'a>(
    members: &[Package],
    snapshot: &Snapshot,
    text: &'a str,
) -> (BTreeMap<&'a str, (usize, usize)>, Vec<String>) {
    let mut counts = BTreeMap::new();
    let mut failures = Vec::new();
    let mut previous = None;
    for (index, text) in text.lines().enumerate() {
        if text.starts_with('#') && previous.is_none() {
            continue;
        }
        let line = index + 1;
        let problem = |why| format!("{COUNTS_FILE}:{line}: {why}: {text}");
        let Some((key, count)) = count_line(text) else {
            failures.push(problem("expected KEY COUNT with a positive count"));
            continue;
        };
        if previous.is_some_and(|last| last >= key) {
            failures.push(problem("keys must be strictly sorted"));
        }
        previous = Some(key);
        if key == EXEMPT
            || (!members.iter().any(|member| member.name == key)
                && snapshot.paths().binary_search_by(|path| path.as_str().cmp(key)).is_err())
        {
            failures.push(problem("not a package or tracked file that can be counted"));
        } else {
            counts.entry(key).or_insert((count, line));
        }
    }
    (counts, failures)
}

fn count_line(text: &str) -> Option<(&str, usize)> {
    let (key, count) = text.split_once(' ')?;
    if key.is_empty() || key.chars().any(char::is_whitespace) || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let count = count.parse().ok()?;
    (count > 0).then_some((key, count))
}

fn scan(snapshot: &Snapshot, members: &[Package]) -> Result<Scan, String> {
    let root = snapshot.root();
    let workspace = root.join("Cargo.toml");
    let source = read(snapshot, &workspace)?;
    let workspace = manifest(&workspace, source)?;
    let inherited = child(workspace.get_ref(), "workspace").and_then(|workspace| child(workspace, "package"));
    let mut scan = Scan::default();
    for member in members.iter().filter(|member| member.name != EXEMPT) {
        let file = member.directory.join("Cargo.toml");
        let source = read(snapshot, &file)?;
        let manifest = manifest(&file, source)?;
        let sites = manifest_paths(manifest.get_ref(), root, &member.directory, inherited);
        scan.add(root, &file, source, Some(member), sites);
    }
    let by_directory: BTreeMap<_, _> = members.iter().map(|member| (member.directory.as_path(), member)).collect();
    for relative in snapshot.paths().iter().filter(|path| Path::new(path).extension().is_some_and(|ext| ext == "rs")) {
        let file = root.join(relative);
        let directory = file.parent().expect("Rust file has a directory");
        let owner = directory.ancestors().find_map(|dir| by_directory.get(dir).copied());
        if owner.is_some_and(|member| member.name == EXEMPT) {
            continue;
        }
        let source = read(snapshot, &file)?;
        // A loose file has no manifest of its own. Use its directory to name
        // manifest-relative sites; ownership is still the file itself.
        let base = owner.map_or(directory, |member| member.directory.as_path());
        let sites = rust_paths(source, base, directory);
        scan.add(root, &file, source, owner, sites);
    }
    Ok(scan)
}

impl Scan {
    fn add(
        &mut self,
        root: &Path,
        file: &Path,
        source: &str,
        owner: Option<&Package>,
        mut sites: Vec<(usize, PathBuf)>,
    ) {
        sites.sort_by_key(|(offset, _)| *offset);
        let file = relative_path(root, file);
        let key = owner.map_or_else(|| file.to_string_lossy(), |member| member.name.as_str().into());
        for (offset, path) in sites {
            let path = normalize(&path);
            if owner.is_some_and(|member| path.starts_with(&member.directory)) {
                continue;
            }
            let line = source.as_bytes()[..offset].split(|byte| *byte == b'\n').count();
            let path = relative_path(root, &path);
            self.reads.entry(key.to_string()).or_default().push(format!(
                "{}:{line}: {}",
                file.display(),
                path.display()
            ));
        }
    }
}

fn read<'a>(snapshot: &'a Snapshot, file: &Path) -> Result<&'a str, String> {
    snapshot.text(file).map_err(|why| format!("{}: {why}", file.display()))
}

fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => (),
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => result.push(part),
        }
    }
    result
}

/// Use stable workspace-relative names even for paths that leave the checkout.
fn relative_path(root: &Path, path: &Path) -> PathBuf {
    let mut relative = PathBuf::new();
    for ancestor in root.ancestors() {
        if let Ok(tail) = path.strip_prefix(ancestor) {
            relative.push(tail);
            return if relative.as_os_str().is_empty() { PathBuf::from(".") } else { relative };
        }
        relative.push("..");
    }
    path.to_path_buf()
}

fn manifest<'a>(file: &Path, source: &'a str) -> Result<Spanned<DeTable<'a>>, String> {
    DeTable::parse(source).map_err(|why| format!("{}: {why}", file.display()))
}

fn field<'a, 's>(table: &'a DeTable<'s>, name: &str) -> Option<(usize, &'a DeValue<'s>)> {
    table.iter().find_map(|(key, value)| (key.get_ref().as_ref() == name).then(|| (key.span().start, value.get_ref())))
}

fn child<'a, 's>(table: &'a DeTable<'s>, name: &str) -> Option<&'a DeTable<'s>> {
    let (_, DeValue::Table(child)) = field(table, name)? else { return None };
    Some(child)
}

fn manifest_paths(
    manifest: &DeTable<'_>,
    root: &Path,
    directory: &Path,
    inherited: Option<&DeTable<'_>>,
) -> Vec<(usize, PathBuf)> {
    let mut paths = Vec::new();
    let mut target = |table| {
        if let Some((at, DeValue::String(value))) = field(table, "path") {
            paths.push((at, directory.join(value.as_ref())));
        }
    };
    if let Some(lib) = child(manifest, "lib") {
        target(lib);
    }
    for kind in ["bin", "test", "bench", "example"] {
        if let Some((_, DeValue::Array(tables))) = field(manifest, kind) {
            for table in tables {
                if let DeValue::Table(table) = table.get_ref() {
                    target(table);
                }
            }
        }
    }
    if let Some(package) = child(manifest, "package") {
        for name in ["build", "readme", "license-file"] {
            match field(package, name) {
                Some((at, DeValue::String(value))) => paths.push((at, directory.join(value.as_ref()))),
                Some((_, DeValue::Table(inherit))) if name != "build" => {
                    if let Some((at, DeValue::Boolean(true))) = field(inherit, "workspace")
                        && let Some((_, DeValue::String(value))) = inherited.and_then(|table| field(table, name))
                    {
                        paths.push((at, root.join(value.as_ref())));
                    }
                }
                _ => (),
            }
        }
    }
    paths
}

type Tokens<'a> = [(usize, Token<'a>)];

fn rust_paths(source: &str, base: &Path, directory: &Path) -> Vec<(usize, PathBuf)> {
    // Match the source identifiers, not the contents of the decoded env! argument.
    if source.contains("include") || (source.contains("env") && (source.contains("concat") || source.contains("Path")))
    {
        scan_rust_paths(source, base, directory)
    } else {
        Vec::new()
    }
}

fn scan_rust_paths(source: &str, base: &Path, directory: &Path) -> Vec<(usize, PathBuf)> {
    let tokens = located_tokens(source);
    let mut paths = Vec::new();
    let mut at = 0;
    while let Some((offset, token)) = tokens.get(at) {
        let rest = &tokens[at..];
        let path = match token {
            Token::Word("include" | "include_str" | "include_bytes") => {
                if let Some((args, tail)) = macro_args(rest)
                    && let Some(path) =
                        literal_arg(args).map(|literal| directory.join(literal)).or_else(|| concat(args, base))
                {
                    paths.push((*offset, path));
                    // An embed's concat is one site, not an additional run-time path.
                    at = tokens.len() - tail.len();
                    continue;
                }
                None
            }
            Token::Word("concat") => concat_prefix(rest, base).map(|(path, _)| path),
            Token::Word("Path" | "PathBuf") => path_chain(rest, base),
            Token::Word(_) | Token::String(_) | Token::Literal | Token::Symbol(_) => None,
        };
        if let Some(path) = path {
            paths.push((*offset, path));
        }
        at += 1;
    }
    paths
}

fn group<'a, 's>(tokens: &'a Tokens<'s>) -> Option<(&'a Tokens<'s>, &'a Tokens<'s>)> {
    let ((_, Token::Symbol(open)), body) = tokens.split_first()? else { return None };
    let close = match open {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let mut depth = 1;
    for (index, (_, token)) in body.iter().enumerate() {
        if *token == Token::Symbol(*open) {
            depth += 1;
        } else if *token == Token::Symbol(close) {
            depth -= 1;
            if depth == 0 {
                return Some((&body[..index], &body[index + 1..]));
            }
        }
    }
    None
}

fn macro_args<'a, 's>(tokens: &'a Tokens<'s>) -> Option<(&'a Tokens<'s>, &'a Tokens<'s>)> {
    let [(_, Token::Word(_)), (_, Token::Symbol(b'!')), rest @ ..] = tokens else { return None };
    group(rest)
}

fn without_trailing_comma<'a, 's>(tokens: &'a Tokens<'s>) -> &'a Tokens<'s> {
    match tokens {
        [head @ .., (_, Token::Symbol(b','))] => head,
        _ => tokens,
    }
}

fn literal_arg(tokens: &Tokens<'_>) -> Option<String> {
    let [(_, token)] = without_trailing_comma(tokens) else { return None };
    string(token)
}

fn manifest_dir<'a, 's>(tokens: &'a Tokens<'s>) -> Option<&'a Tokens<'s>> {
    let Some((_, Token::Word("env"))) = tokens.first() else { return None };
    let (args, tail) = macro_args(tokens)?;
    (literal_arg(args).as_deref() == Some("CARGO_MANIFEST_DIR")).then_some(tail)
}

fn concat(tokens: &Tokens<'_>, base: &Path) -> Option<PathBuf> {
    let (path, tail) = concat_prefix(without_trailing_comma(tokens), base)?;
    tail.is_empty().then_some(path)
}

fn concat_prefix<'a, 's>(tokens: &'a Tokens<'s>, base: &Path) -> Option<(PathBuf, &'a Tokens<'s>)> {
    let Some((_, Token::Word("concat"))) = tokens.first() else { return None };
    let (args, tail) = macro_args(tokens)?;
    let mut suffixes = manifest_dir(without_trailing_comma(args))?;
    if suffixes.is_empty() {
        return None;
    }
    let mut path = base.as_os_str().to_os_string();
    while !suffixes.is_empty() {
        let [(_, Token::Symbol(b',')), (_, literal), rest @ ..] = suffixes else { return None };
        path.push(string(literal)?);
        suffixes = rest;
    }
    Some((path.into(), tail))
}

// A build script gets the same base from env::var_os as env! would at compile time.
fn runtime_manifest_dir(tokens: &Tokens<'_>) -> Option<()> {
    let tokens = match tokens {
        [(_, Token::Word("std")), (_, Token::Symbol(b':')), (_, Token::Symbol(b':')), rest @ ..] => rest,
        _ => tokens,
    };
    let [
        (_, Token::Word("env")),
        (_, Token::Symbol(b':')),
        (_, Token::Symbol(b':')),
        (_, Token::Word("var" | "var_os")),
        rest @ ..,
    ] = tokens
    else {
        return None;
    };
    let (arg, rest) = call_args(rest)?;
    if literal_arg(arg).as_deref() != Some("CARGO_MANIFEST_DIR") {
        return None;
    }
    let (method, arg, tail) = method_call(rest)?;
    (tail.is_empty() && matches!((method, arg), ("unwrap", []) | ("expect", _))).then_some(())
}

fn call_args<'a, 's>(tokens: &'a Tokens<'s>) -> Option<(&'a Tokens<'s>, &'a Tokens<'s>)> {
    if !matches!(tokens.first(), Some((_, Token::Symbol(b'(')))) {
        return None;
    }
    group(tokens)
}

fn method_call<'a, 's>(tokens: &'a Tokens<'s>) -> Option<(&'s str, &'a Tokens<'s>, &'a Tokens<'s>)> {
    let [(_, Token::Symbol(b'.')), (_, Token::Word(method)), call @ ..] = tokens else { return None };
    let (arg, tail) = call_args(call)?;
    Some((method, arg, tail))
}

fn path_chain(tokens: &Tokens<'_>, base: &Path) -> Option<PathBuf> {
    let [(_, name), (_, Token::Symbol(b':')), (_, Token::Symbol(b':')), (_, constructor), rest @ ..] = tokens else {
        return None;
    };
    if !matches!(
        (name, constructor),
        (Token::Word("Path"), Token::Word("new")) | (Token::Word("PathBuf"), Token::Word("from"))
    ) {
        return None;
    }
    let (arg, mut rest) = call_args(rest)?;
    let arg = without_trailing_comma(arg);
    if !manifest_dir(arg).is_some_and(<[_]>::is_empty) {
        runtime_manifest_dir(arg)?;
    }
    let mut path = base.to_path_buf();
    let mut built = false;
    while let Some((method, arg, tail)) = method_call(rest) {
        match (method, arg) {
            ("join", _) => {
                let Some(literal) = literal_arg(arg) else { break };
                path.push(literal);
                built = true;
            }
            ("parent", []) => {
                path.push("..");
                built = true;
            }
            ("unwrap" | "as_path" | "to_path_buf" | "to_owned", []) | ("expect", _) => (),
            _ => break,
        }
        rest = tail;
    }
    built.then_some(path)
}

#[cfg(test)]
mod tests {
    use super::{rust_paths, scan_rust_paths};
    use std::path::Path;

    #[test]
    fn outside_read_prefilter_agrees_with_the_full_tokenizer() {
        let base = Path::new("a");
        let directory = Path::new("a/src");
        for source in [
            "fn example() {}",
            r#"env!("CARGO_MANIFEST_DIR");"#,
            r#"concat!("hello", "world"); Path::new("../b");"#,
            r#"// include_str!("../../b/x.txt");"#,
            r##"r#"concat!(env!("CARGO_MANIFEST_DIR"), "/../b")"#"##,
            r#""include_str!(\"../../b/x.txt\")""#,
            r##"include_str!(r#"../../b/x.txt"#);"##,
            r#"include_bytes!("../../b/\x78.txt");"#,
            r#"include!("../../b/x.rs");"#,
            r#"concat!(env!("CARGO_MANIFEST_\x44IR"), "/../b");"#,
            r#"Path::new(env!("CARGO_MANIFEST_\x44IR")).join("../b");"#,
            r#"PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../b");"#,
        ] {
            assert_eq!(rust_paths(source, base, directory), scan_rust_paths(source, base, directory), "{source:?}");
        }
    }
}
