//! View record and bounds drift (skein/docs/design/data/codec/golden.md, 1).

extern crate alloc;

use alloc::collections::BTreeSet;
use jig_client_view_codec::{SCHEMA, records_v1};
use skein_codegen::{bounds_text, drift, generate, values};
use skein_scratch::paths;

#[test]
#[expect(
    clippy::tests_outside_test_module,
    reason = "the package's drift test lives at the root of its own test binary"
)]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let again = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-client-view-codec --test drift -E 'test(=generated_code_has_no_drift)'";
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let package = paths::package();
    let generated = package.join("src/generated");
    let records = generated.join("records.rs");
    let output = generate(&values(SCHEMA).schema);
    drift::check_text(&records, &output.records, write, again);
    let bounds = bounds_text(records_v1::DECLARATIONS, records_v1::CEILINGS.values().as_slice());
    drift::check_text(&package.join("bounds/records.bounds"), &bounds, write, again);
    assert_eq!(drift::entries(&generated), BTreeSet::from([records]), "{}: {again}", generated.display());
}
