//! Lint exceptions use expectations.

use super::Inventory;
use crate::{Files, files::text};
use std::{io, path::Path};

const PATTERNS: [&str; 2] = [concat!("#", "![allow"), concat!("#", "[allow")];

pub(crate) fn source_files<'a>(files: &Files<'a>) -> Vec<&'a Path> {
    let kit = Path::new("jig");
    let mut paths: Vec<_> = files
        .under(kit)
        .filter(|path| {
            let relative = path.strip_prefix(kit).expect("source is under kit root");
            relative.extension().is_some_and(|ext| ext == "rs")
                && relative.parent().expect("file has a parent").iter().all(|dir| dir != "target" && dir != "generated")
        })
        .collect();
    paths.sort_unstable();
    paths
}

pub(crate) fn breaches(path: &Path, source: &str) -> Vec<String> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| PATTERNS.iter().any(|pattern| line.contains(pattern)))
        .map(|(line, _)| format!("{}:{}: lint exception must use expect", path.display(), line + 1))
        .collect()
}

pub(crate) fn byte_breaches(path: &Path, bytes: &[u8]) -> Result<Vec<String>, &'static io::Error> {
    if PATTERNS.iter().any(|pattern| bytes.windows(pattern.len()).any(|window| window == pattern.as_bytes())) {
        Ok(breaches(path, text(bytes)?))
    } else {
        // A file without an attribute must still be readable as UTF-8.
        if !bytes.is_ascii() {
            text(bytes)?;
        }
        Ok(Vec::new())
    }
}

pub fn kit_lint_exceptions_use_expect(input: &Inventory<'_>) {
    let failures: Vec<_> = source_files(&input.files)
        .into_iter()
        .flat_map(|path| {
            let bytes = input.files.bytes(path).expect("source is readable");
            byte_breaches(path.strip_prefix("jig").expect("source is under kit root"), bytes)
                .expect("source is readable")
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
