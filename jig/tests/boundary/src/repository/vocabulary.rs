//! Vocabulary of the kit and the workspace entries it inherits.

use super::Inventory;
use crate::Files;
use crate::files::text;
use crate::manifest::{quoted_value, source_files, workspace_manifest};
use crate::names::{Scan, scan};
use std::path::Path;

pub(crate) const PARTS: usize = 16;

pub(crate) fn vocabulary_breaches(path: &Path, source: &str, words: &[String]) -> Vec<String> {
    scan(path, source, words, Scan::Vocabulary)
}

#[derive(Clone, Copy)]
enum Mode {
    Vocabulary,
    Names,
}

pub(crate) struct Source<'a> {
    pub(crate) path: &'a Path,
    pub(crate) bytes: &'a [u8],
    mode: Mode,
}

pub(crate) type SourceParts<'a> = [Vec<Source<'a>>; PARTS];

pub(crate) fn source_parts<'a>(files: &Files<'a>) -> SourceParts<'a> {
    let mut paths = source_files(files, Path::new("jig"), &[".rs", "Cargo.toml", ".schema"]);
    paths.retain(|path| {
        !path.ancestors().any(|parent| {
            parent.file_name().is_some_and(|name| name == "generated")
                && parent.parent().is_some_and(|parent| parent.file_name().is_some_and(|name| name == "src"))
        }) && (path.extension().is_none_or(|extension| extension != "schema")
            || path.parent().is_some_and(|parent| parent.file_name().is_some_and(|name| name == "schema")))
    });
    paths.sort_unstable();
    let sources: Vec<_> = paths
        .into_iter()
        .map(|path| {
            let bytes = files.bytes(path).expect("source is readable");
            let mode = if path.extension().is_some_and(|ext| ext == "rs" || ext == "schema") {
                Mode::Names
            } else {
                Mode::Vocabulary
            };
            Source { path, bytes, mode }
        })
        .collect();
    let total = sources.iter().map(|source| source.bytes.len()).sum::<usize>().max(1);
    let mut before = 0;
    let mut parts: SourceParts<'a> = std::array::from_fn(|_| Vec::new());
    for source in sources {
        let part = (before * PARTS / total).min(PARTS - 1);
        before += source.bytes.len();
        parts[part].push(source);
    }
    parts
}

pub(crate) fn vocabulary_part(input: &Inventory<'_>, part: usize) -> Vec<String> {
    let mut failures = Vec::new();
    for Source { path, bytes, mode } in &input.source_parts()[part] {
        let source = text(bytes).expect("source is readable");
        // Only a workspace manifest omits its dependency sources.
        let workspace;
        let source = if path.file_name().is_some_and(|name| name == "Cargo.toml") && workspace_manifest(source) {
            workspace = workspace_vocabulary(source);
            &workspace
        } else {
            source
        };
        let mode = match mode {
            Mode::Vocabulary => Scan::Vocabulary,
            Mode::Names => Scan::KitNames(input.schemas()),
        };
        failures.extend(scan(&input.files.root().join(path), source, &input.words, mode));
    }
    failures
}

fn kit_vocabulary(input: &Inventory<'_>, part: usize) {
    let failures = vocabulary_part(input, part);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn kit_sources_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 0);
}

pub fn kit_sources_part_02_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 1);
}

pub fn kit_sources_part_03_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 2);
}

pub fn kit_sources_part_04_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 3);
}

pub fn kit_sources_part_05_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 4);
}

pub fn kit_sources_part_06_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 5);
}

pub fn kit_sources_part_07_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 6);
}

pub fn kit_sources_part_08_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 7);
}

pub fn kit_sources_part_09_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 8);
}

pub fn kit_sources_part_10_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 9);
}

pub fn kit_sources_part_11_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 10);
}

pub fn kit_sources_part_12_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 11);
}

pub fn kit_sources_part_13_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 12);
}

pub fn kit_sources_part_14_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 13);
}

pub fn kit_sources_part_15_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 14);
}

pub fn kit_sources_part_16_keep_the_kit_vocabulary(input: &Inventory<'_>) {
    kit_vocabulary(input, 15);
}

pub fn the_workspace_share_keeps_the_kit_vocabulary(input: &Inventory<'_>) {
    let (path, share) = input.workspace_share();
    let failures = vocabulary_breaches(path, &workspace_vocabulary(share), &input.words);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn name_fixture_reports_each_file_line_and_breach(input: &Inventory<'_>) {
    let source =
        input.files.text(Path::new("jig/tests/boundary/fixtures/names.txt")).expect("names fixture is readable");
    let failures = scan(Path::new("fixture/names.rs"), source, &[], Scan::KitNames(input.schemas()));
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
