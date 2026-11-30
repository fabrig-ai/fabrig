//! Test client record and bounds drift (jig/docs/design/contracts.md, 2).
#![cfg(test)]

use jig_client_test_protocol_wire_codec::{SCHEMA, v2};
use skein_codegen::{bounds_text, drift, generate, values};
use skein_scratch::paths;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-client-test-protocol-wire-codec --test drift -E 'test(=generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "reads the codegen rewrite switch")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let directory = package.join("src/generated");
    let records = directory.join("test_client.rs");
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");

    let output = generate(&values(SCHEMA).schema);
    drift::check_text(&records, &output.records, write, AGAIN);
    let bounds = bounds_text(v2::DECLARATIONS, v2::CEILINGS.values().as_slice());
    drift::check_text(&package.join("bounds/test_client.bounds"), &bounds, write, AGAIN);
    assert_eq!(drift::entries(&directory), [records].into(), "{}: {AGAIN}", directory.display());
}
