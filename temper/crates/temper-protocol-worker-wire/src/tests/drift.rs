//! The committed records and bounds (skein/docs/design/data/codec/golden.md, 1).

use crate::{SCHEMA, v1};
use skein_scratch::paths;
use temper_test_env::check_generated;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-protocol-worker-wire --lib -E 'test(drift)'";

#[test]
fn schema_matches_generated_records_and_bounds() {
    let root = paths::package();
    let schema = &skein_codegen::values(SCHEMA).schema;
    let output = skein_codegen::generate(schema);
    check_generated(&root.join("src/generated/worker_wire.rs"), &output.records, AGAIN);
    let bounds = skein_codegen::bounds_text(v1::DECLARATIONS, v1::CEILINGS.values().as_slice());
    check_generated(&root.join("bounds/worker_wire.bounds"), &bounds, AGAIN);
}
