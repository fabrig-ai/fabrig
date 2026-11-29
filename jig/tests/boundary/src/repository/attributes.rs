//! Lint exceptions use expectations.

use std::{
    fs,
    path::{Path, PathBuf},
};

fn source_files(root: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("source directory is readable") {
        let entry = entry.expect("directory entry is readable");
        let path = entry.path();
        if entry.file_type().expect("entry has a file type").is_dir() {
            if entry.file_name() != "target" && entry.file_name() != "generated" {
                source_files(&path, files);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

pub(crate) fn breaches(path: &Path, source: &str) -> Vec<String> {
    let patterns = [["#", "![allow"].concat(), ["#", "[allow"].concat()];
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| patterns.iter().any(|pattern| line.contains(pattern)))
        .map(|(line, _)| format!("{}:{}: lint exception must use expect", path.display(), line + 1))
        .collect()
}

pub fn kit_lint_exceptions_use_expect(root: &Path) {
    let kit = root.join("jig");
    let mut files = Vec::new();
    source_files(&kit, &mut files);
    files.sort();
    let failures: Vec<_> = files
        .iter()
        .flat_map(|path| {
            let source = fs::read_to_string(path).expect("source is readable");
            breaches(path.strip_prefix(&kit).expect("source is under kit root"), &source)
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
