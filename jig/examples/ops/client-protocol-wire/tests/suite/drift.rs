//! Ops client record and bounds drift (jig/docs/design/contracts.md, 2).

use jig_ops_client_protocol_wire::{SCHEMA, v1};
use skein_codegen::{bounds_text, drift, generate, values};
use skein_scratch::paths;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-ops-client-protocol-wire --test suite -E 'test(=drift::generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "reads the codegen rewrite switch")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let directory = package.join("src/generated");
    let records = directory.join("ops_client.rs");
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");

    let output = generate(&values(SCHEMA).schema);
    drift::check_text(&records, &output.records, write, AGAIN);
    let bounds = bounds_text(v1::DECLARATIONS, v1::CEILINGS.values().as_slice());
    drift::check_text(&package.join("bounds/ops_client.bounds"), &bounds, write, AGAIN);
    assert_eq!(drift::entries(&directory), [records].into(), "{}: {AGAIN}", directory.display());
}
