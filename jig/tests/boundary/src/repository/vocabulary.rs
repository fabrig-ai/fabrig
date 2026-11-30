//! Vocabulary of the kit and the workspace entries it inherits.

use crate::manifest::{quoted_value, source_files, workspace_manifest};
use crate::names::{Scan, scan};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(crate) const PARTS: usize = 16;

pub(crate) fn vocabulary_breaches(path: &Path, source: &str, words: &[String]) -> Vec<String> {
    scan(path, source, words, Scan::Vocabulary)
}

pub(crate) fn vocabulary_files(root: &Path) -> Vec<(PathBuf, u64)> {
    let mut files = Vec::new();
    source_files(root, true, &[".rs", "Cargo.toml", ".schema"], &mut files);
    files.retain(|path| {
        !path.ancestors().any(|parent| {
            parent.file_name().is_some_and(|name| name == "generated")
                && parent.parent().is_some_and(|parent| parent.file_name().is_some_and(|name| name == "src"))
        }) && (path.extension().is_none_or(|extension| extension != "schema")
            || path.parent().is_some_and(|parent| parent.file_name().is_some_and(|name| name == "schema")))
    });
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let bytes = fs::metadata(&path).expect("source has metadata").len();
            (path, bytes)
        })
        .collect()
}

pub(crate) fn vocabulary_part(kit: &Path, files: &[(PathBuf, u64)], part: usize, words: &[String]) -> Vec<String> {
    let total = files.iter().map(|(_, bytes)| bytes).sum::<u64>().max(1);
    let mut before = 0;
    let mut failures = Vec::new();
    for (path, bytes) in files {
        let file_part = (before * u64::try_from(PARTS).expect("part count fits") / total)
            .min(u64::try_from(PARTS - 1).expect("last part fits"));
        before += bytes;
        if file_part != u64::try_from(part).expect("part fits") {
            continue;
        }
        let source = fs::read_to_string(path).expect("source is readable");
        let source = if path.file_name().is_some_and(|name| name == "Cargo.toml") && workspace_manifest(&source) {
            workspace_vocabulary(&source)
        } else {
            source
        };
        let mode = if path.extension().is_some_and(|extension| extension == "rs" || extension == "schema") {
            Scan::KitNames(kit)
        } else {
            Scan::Vocabulary
        };
        failures.extend(scan(path, &source, words, mode));
    }
    failures
}

fn kit_vocabulary(root: &Path, part: usize) {
    let kit = root.join("jig");
    let failures = vocabulary_part(&kit, &vocabulary_files(&kit), part, &forbidden_words());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn kit_sources_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 0);
}

pub fn kit_sources_part_02_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 1);
}

pub fn kit_sources_part_03_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 2);
}

pub fn kit_sources_part_04_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 3);
}

pub fn kit_sources_part_05_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 4);
}

pub fn kit_sources_part_06_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 5);
}

pub fn kit_sources_part_07_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 6);
}

pub fn kit_sources_part_08_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 7);
}

pub fn kit_sources_part_09_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 8);
}

pub fn kit_sources_part_10_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 9);
}

pub fn kit_sources_part_11_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 10);
}

pub fn kit_sources_part_12_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 11);
}

pub fn kit_sources_part_13_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 12);
}

pub fn kit_sources_part_14_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 13);
}

pub fn kit_sources_part_15_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 14);
}

pub fn kit_sources_part_16_keep_the_kit_vocabulary(root: &Path) {
    kit_vocabulary(root, 15);
}

pub fn the_workspace_share_keeps_the_kit_vocabulary(root: &Path) {
    let (path, share) = crate::manifest::workspace_share(&root.join("jig"));
    let failures = vocabulary_breaches(&path, &workspace_vocabulary(&share), &forbidden_words());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn name_fixture_reports_each_file_line_and_breach(root: &Path) {
    let kit = root.join("jig");
    let source = fs::read_to_string(kit.join("tests/boundary/fixtures/names.txt")).expect("names fixture is readable");
    let failures = scan(Path::new("fixture/names.rs"), &source, &[], Scan::KitNames(&kit));
    assert_eq!(
        failures,
        [
            "fixture/names.rs:1: identifier AnswerV2",
            "fixture/names.rs:2: identifier finish_v19",
            "fixture/names.rs:3: identifier TypedCall",
            "fixture/names.rs:4: identifier UntypedCall",
            concat!("fixture/names.rs:5: identifier ", "Leg", "acy", "Call"),
            "fixture/names.rs:6: identifier assign_typed",
            concat!("fixture/names.rs:7: identifier ", "leg", "acy", "_call"),
            concat!("fixture/names.rs:8: comment ", "LEG", "ACY"),
            concat!("fixture/names.rs:10: comment ", "leg", "acy"),
            concat!("fixture/names.rs:12: string ", "leg", "acy"),
            concat!("fixture/names.rs:13: string ", "leg", "acy"),
            concat!("fixture/names.rs:14: string ", "leg", "acy"),
            concat!("fixture/names.rs:15: string ", "leg", "acy"),
        ]
    );
}

fn quoted_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let quote = bytes[start];
    let mut end = start + 1;
    while end < bytes.len() {
        if bytes[end] == quote {
            return end + 1;
        }
        if quote == b'"' && bytes[end] == b'\\' {
            end += 1;
        }
        end += 1;
    }
    bytes.len()
}

fn dependency_source_end(source: &str, key_end: usize) -> Option<usize> {
    let tail = source[key_end..].trim_start_matches([' ', '\t']);
    let value = tail.strip_prefix('=')?.trim_start_matches([' ', '\t']);
    if !value.starts_with(['"', '\'']) {
        return None;
    }
    let start = source.len() - value.len();
    Some(quoted_end(source, start))
}

pub(crate) fn workspace_vocabulary(source: &str) -> String {
    let key = ["g", "it"].concat();
    let mut vocabulary = String::new();
    let mut start = 0;
    while start < source.len() {
        let tail = &source[start..];
        let ch = tail.chars().next().expect("source has remaining text");
        let end = if ch == '#' {
            tail.find('\n').map_or(source.len(), |end| start + end)
        } else if ch == '"' || ch == '\'' {
            quoted_end(source, start)
        } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            start + tail.find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-').unwrap_or(tail.len())
        } else {
            start + ch.len_utf8()
        };
        let token = &source[start..end];
        let is_key = token == key || quoted_value(token) == Some(key.as_str());
        if is_key && let Some(pair_end) = dependency_source_end(source, end) {
            start = pair_end;
        } else {
            vocabulary.push_str(token);
            start = end;
        }
    }
    vocabulary
}

pub(crate) fn forbidden_words() -> Vec<String> {
    [
        vec!["tem", "per"],
        vec!["for", "ge"],
        vec!["for", "gejo"],
        vec!["repo", "sitory"],
        vec!["repo", "sitories"],
        vec!["bra", "nch"],
        vec!["bra", "nches"],
        vec!["pull", " request"],
        vec!["g", "it"],
        vec!["wi", "ki"],
    ]
    .into_iter()
    .map(|parts| parts.concat())
    .collect()
}
