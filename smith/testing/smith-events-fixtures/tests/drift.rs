//! The frozen event lines and their typed sources (smith/docs/design/protocol/events.md, section 8).

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use skein_scratch::paths;
use smith_events::{Limits, read_with_ceiling, write, write_with_ceiling};
use smith_events_fixtures::{SMALL, golden, samples};

const REGENERATE: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-events-fixtures --test drift -E 'test(=event_records_and_every_listed_value_match_frozen_version_four_goldens)'";

#[test]
fn version_four_inventory_is_sorted_unique_and_looked_up_by_stem() {
    for ((left, _), (right, _)) in golden::V4.iter().zip(golden::V4.iter().skip(1)) {
        assert!(left < right, "golden stems are not strictly sorted: {left} and {right}");
    }
    let path = paths::package().join("golden/v4/failure_phase_head.jsonl");
    let text = fs::read_to_string(path).expect("read the frozen failure phase golden");
    assert_eq!(golden::v4("failure_phase_head"), text);
}

#[test]
fn version_four_lookup_names_a_missing_stem() {
    assert_eq!(golden::find_v4("absent"), None, "no golden should have the stem absent");
    let stem = "failure_phase_head";
    assert_eq!(golden::find_v4(stem), Some(golden::v4(stem)));
}

#[test]
fn event_records_and_every_listed_value_match_frozen_version_four_goldens() {
    let root = paths::package().join("golden/v4");
    check_directory(&root);
    let limits = Limits { items: 8, ..SMALL };
    let rewrite = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let mut remaining: BTreeSet<_> = golden::V4.iter().map(|(stem, _)| *stem).collect();
    for (stem, record, capture) in samples::samples() {
        assert!(remaining.remove(stem), "event sample {stem} is repeated or has no golden; {REGENERATE}");
        let path = root.join(format!("{stem}.jsonl"));
        if rewrite {
            let encoded = write(&record, &capture, &limits)
                .unwrap_or_else(|error| panic!("encode event {stem}: {error:?}; {REGENERATE}"))
                .unwrap_or_else(|| panic!("no event {stem}; {REGENERATE}"));
            fs::write(&path, encoded).unwrap_or_else(|error| panic!("write golden {stem}: {error}; {REGENERATE}"));
        }
        let frozen = fs::read(&path).unwrap_or_else(|error| panic!("read golden {stem}: {error}; {REGENERATE}"));
        let ceiling = u32::try_from(frozen.len()).unwrap_or_else(|_| panic!("golden {stem} is too long; {REGENERATE}"));
        let encoded = write_with_ceiling(&record, &capture, &limits, ceiling)
            .unwrap_or_else(|error| panic!("encode event {stem} at frozen length: {error:?}; {REGENERATE}"))
            .unwrap_or_else(|| panic!("no event {stem}; {REGENERATE}"));
        assert_eq!(encoded.as_ref(), frozen, "event {stem} drifted; {REGENERATE}");
        let decoded = read_with_ceiling(&frozen, &limits, ceiling)
            .unwrap_or_else(|error| panic!("decode golden {stem}: {error:?}; {REGENERATE}"))
            .unwrap_or_else(|| panic!("golden {stem} is not a known record; {REGENERATE}"));
        let rewritten = write_with_ceiling(&decoded, &capture, &limits, ceiling)
            .unwrap_or_else(|error| panic!("re-encode golden {stem}: {error:?}; {REGENERATE}"))
            .unwrap_or_else(|| panic!("no decoded event {stem}; {REGENERATE}"));
        assert_eq!(rewritten.as_ref(), frozen, "golden {stem} did not read back; {REGENERATE}");
    }
    assert!(remaining.is_empty(), "goldens without samples: {remaining:?}; {REGENERATE}");
}

fn check_directory(root: &Path) {
    let mut files: BTreeSet<_> = fs::read_dir(root)
        .unwrap_or_else(|error| panic!("read {}: {error}; {REGENERATE}", root.display()))
        .map(|entry| {
            let entry = entry.unwrap_or_else(|error| panic!("read golden directory entry: {error}; {REGENERATE}"));
            let path = entry.path();
            let kind =
                entry.file_type().unwrap_or_else(|error| panic!("read {}: {error}; {REGENERATE}", path.display()));
            assert!(kind.is_file(), "not a golden file: {}; {REGENERATE}", path.display());
            entry.file_name()
        })
        .collect();
    for (stem, _) in golden::V4 {
        let name = format!("{stem}.jsonl");
        assert!(files.remove(OsStr::new(&name)), "missing golden file {name}; {REGENERATE}");
    }
    assert!(files.is_empty(), "golden files absent from V4: {files:?}; {REGENERATE}");
}
