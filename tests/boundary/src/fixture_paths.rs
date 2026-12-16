//! Code finds its paths when it runs (tools/repository-step/design.md, 3).
//! Codec golden bytes stay with every (skein's data/codec/golden.md, 1).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use crate::{
    Package, Token, Trees, located_tokens, rust_paths,
    snapshot::{Snapshot, Stored},
    string,
};

/// The 1-based line of each macro name that compiles in a Cargo path, in source order.
#[must_use]
pub fn compiled_path_lines(source: &str) -> Vec<usize> {
    if !source.contains("env") || !source.contains('!') {
        return Vec::new();
    }
    compiled_path_lines_unfiltered(source)
}

/// The fixture's reference scan without the byte prefilter.
#[must_use]
pub fn compiled_path_lines_unfiltered(source: &str) -> Vec<usize> {
    let mut previous = 0;
    let mut line = 1;
    located_tokens(source)
        .windows(5)
        .filter_map(|window| match window {
            [
                (at, Token::Word("env" | "option_env")),
                (_, Token::Symbol(b'!')),
                (_, Token::Symbol(open)),
                (_, name @ Token::String(_)),
                (_, Token::Symbol(end)),
            ] if matches!((open, end), (b'(', b')' | b',') | (b'[', b']' | b',') | (b'{', b'}' | b','))
                && string(name).is_some_and(|name| cargo_path(&name)) =>
            {
                line += source[previous..*at].bytes().filter(|byte| *byte == b'\n').count();
                previous = *at;
                Some(line)
            }
            _ => None,
        })
        .collect()
}

fn cargo_path(name: &str) -> bool {
    matches!(name, "CARGO_MANIFEST_DIR" | "CARGO_MANIFEST_PATH" | "CARGO_TARGET_TMPDIR")
        || name.starts_with("CARGO_BIN_EXE_")
}

/// The absolute source paths reached from workspace custom-build targets.
///
/// # Errors
/// Reports module-tree failures instead of silently omitting sources from the exemption.
pub fn build_script_sources(trees: &mut Trees<'_>, packages: &[Package]) -> Result<BTreeSet<PathBuf>, String> {
    let mut sources = BTreeSet::new();
    let mut failures = Vec::new();
    for package in packages {
        for target in &package.targets {
            if target.kinds.iter().any(|kind| kind == "custom-build") {
                let tree = trees.tree(&package.directory, &target.root);
                sources.extend(tree.files.into_keys());
                failures.extend(tree.failures);
            }
        }
    }
    if failures.is_empty() { Ok(sources) } else { Err(failures.join("\n")) }
}

/// Read a tracked source as Git stores it, without following a symlink.
///
/// # Errors
/// Names a path that cannot be read or decoded as UTF-8.
pub fn tracked_source<'a>(snapshot: &'a Snapshot, name: &str) -> Result<&'a str, String> {
    let path = Path::new(name);
    let bytes = match snapshot.stored(path).map_err(|why| format!("{name}: {why}"))? {
        Stored::File(bytes) | Stored::Symlink(bytes) => bytes,
        Stored::Other => snapshot.bytes(path).map_err(|why| format!("{name}: {why}"))?,
    };
    std::str::from_utf8(bytes).map_err(|why| format!("{name}: {why}"))
}

/// Report `FILE:LINE` for each compiled-in path outside build scripts and the rule's own examples.
///
/// # Errors
/// Names a source that cannot be read or decoded as UTF-8.
pub fn compiled_path_findings(snapshot: &Snapshot, build_sources: &BTreeSet<PathBuf>) -> Result<Vec<String>, String> {
    let mut findings = Vec::new();
    for path in rust_paths(snapshot) {
        if matches!(
            path,
            "tests/boundary/src/fixture_paths.rs"
                | "tests/boundary/tests/fixture_paths.rs"
                | "tests/boundary/tests/repository/fixture_paths.rs"
        ) || build_sources.contains(&snapshot.root().join(path))
        {
            continue;
        }
        let source = tracked_source(snapshot, path)?;
        findings.extend(compiled_path_lines(source).into_iter().map(|line| format!("{path}:{line}")));
    }
    Ok(findings)
}

/// Whether a codec golden path is outside the kept set.
#[must_use]
pub fn codec_golden_outside_kept_places(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    let Some((name, directories)) = parts.split_last() else {
        return false;
    };
    let codec_name = (name.starts_with("record_") || name.starts_with("enum_"))
        && (name.ends_with("_smallest.bin") || name.ends_with("_full.bin"));
    if !codec_name || !directories.contains(&"golden") {
        return false;
    }
    !directories.starts_with(&["skein", "tests", "codec", "golden"])
}
