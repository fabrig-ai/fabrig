//! The cursor records and bounds match their schema (skein/docs/design/data/codec/golden.md, 1).
#![cfg(test)]

extern crate alloc;
use alloc::collections::BTreeSet;

use jig_protocol_engine_clients_codec::{SCHEMA, cursor_v2};
use skein_codegen::{bounds_text, drift, generate, values};
use skein_scratch::paths;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-engine-clients-codec --test drift -E 'test(=generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let generated = package.join("src/generated");
    let records_path = generated.join("cursor.rs");
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let output = generate(&values(SCHEMA).schema);
    drift::check_text(&records_path, &output.records, write, AGAIN);
    let bounds = bounds_text(cursor_v2::DECLARATIONS, cursor_v2::CEILINGS.values().as_slice());
    drift::check_text(&package.join("bounds/cursor.bounds"), &bounds, write, AGAIN);
    assert_eq!(drift::entries(&generated), BTreeSet::from([records_path]), "{}: {AGAIN}", generated.display());
}
