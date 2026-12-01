//! Fixture writers find the checkout when they run (skein's testing-strategy.md, 8).
//! The text check includes comments and strings, and ignores whitespace around
//! the manifest macro. Its own matcher examples are excluded, as in outward.rs.
//! Kits find binaries without the caller's Cargo variables (tools/crates/design.md, 3.2).
//! Codec golden bytes stay with every (skein's data/codec/golden.md, 1).

/// Whether a fixture writer names a compile-time manifest path, even in comments and strings.
#[must_use]
pub fn compiled_fixture_path(source: &str) -> bool {
    has_rewrite_switch(source) && has_compiled_manifest_path(source)
}

fn has_rewrite_switch(source: &str) -> bool {
    ["SKEIN_CODEGEN_WRITE", "temper_test_env::rewrite"].iter().any(|switch| source.contains(switch))
}

fn has_compiled_manifest_path(source: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::{compiled_fixture_path, has_compiled_manifest_path, has_rewrite_switch};

    #[test]
    fn writer_prefilter_agrees_with_always_compacting_the_source() {
        for (source, expected) in [
            (r#"env!("CARGO_MANIFEST_DIR")"#, false),
            ("// SKEIN_CODEGEN_WRITE", false),
            (r#"// SKEIN_CODEGEN_WRITE env !( "CARGO_MANIFEST_DIR" )"#, true),
            (r##"r#"temper_test_env::rewrite env!("CARGO_MANIFEST_DIR")"#"##, true),
            (r#""temper_test_env::rewrite"; "env!(\"CARGO_MANIFEST_DIR\")""#, false),
            (r#"if SKEIN_CODEGEN_WRITE { env!("CARGO_MANIFEST_DIR"); }"#, true),
        ] {
            let full_scan = has_compiled_manifest_path(source) && has_rewrite_switch(source);
            assert_eq!(full_scan, expected, "{source:?}");
            assert_eq!(compiled_fixture_path(source), full_scan, "{source:?}");
        }
    }
}
