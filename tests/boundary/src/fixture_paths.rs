//! Fixture writers find the checkout when they run (skein's testing-strategy.md, 8).
//! The text check includes comments and strings, and ignores whitespace around
//! the manifest macro. Its own matcher examples are excluded, as in outward.rs.
//! Kits find binaries without the caller's Cargo variables (tools/crates/design.md, 3.2).
//! Codec golden bytes stay with every (skein's data/codec/golden.md, 1).

/// Whether a fixture writer names a compile-time manifest path, even in comments and strings.
#[must_use]
pub fn compiled_fixture_path(source: &str) -> bool {
    let rewrites = ["SKEIN_CODEGEN_WRITE", "temper_test_env::rewrite"];
    if !rewrites.iter().any(|switch| source.contains(switch)) {
        return false;
    }
    let compact: String = source.chars().filter(|ch| !ch.is_ascii_whitespace()).collect();
    compact.contains("env!(\"CARGO_MANIFEST_DIR\")")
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
