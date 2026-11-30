//! Checking generated files and rewriting them on request (skein/docs/design/data/codec/golden.md, 1).

use std::{fs, path::Path};

use crate::{translate, values};

/// Compares one generated artifact byte for byte, or rewrites it if `SKEIN_CODEGEN_WRITE=1`.
#[expect(clippy::disallowed_methods, reason = "SKEIN_CODEGEN_WRITE is the codegen rewrite switch")]
pub fn check_drift(path: &Path, expected: &[u8], regenerate: &str) {
    if std::env::var_os("SKEIN_CODEGEN_WRITE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::create_dir_all(path.parent().expect("artifact directory")).expect("create artifact directory");
        fs::write(path, expected).expect("write generated artifact");
    }
    assert!(fs::read(path).ok().as_deref() == Some(expected), "{} drifted; run {regenerate}", path.display());
}

/// Regenerates a translation from its schema and maps, then checks the committed output.
#[expect(clippy::panic, reason = "report invalid author-owned maps with their path and error")]
pub fn check_translation(maps_path: &Path, output_path: &Path, schema: &'static str, regenerate: &str) {
    let maps = fs::read_to_string(maps_path).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
    let output =
        translate(&values(schema).schema, &maps).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
    check_drift(output_path, output.as_bytes(), regenerate);
}
