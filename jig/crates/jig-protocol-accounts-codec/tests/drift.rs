//! Records and bounds drift (skein/docs/design/data/codec/golden.md, 1).
#![cfg(test)]

use jig_protocol_accounts_codec::{SCHEMA, v1};
use skein_codegen::{
    bounds_text,
    drift::{check_text, entries},
    generate, values,
};
use skein_scratch::paths;

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let directory = package.join("src/generated");
    let records = directory.join("moved.rs");
    let again = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-accounts-codec --test drift -E 'test(=generated_code_has_no_drift)'";
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");

    let output = generate(&values(SCHEMA).schema);
    check_text(&records, &output.records, write, again);
    let bounds = bounds_text(v1::DECLARATIONS, v1::CEILINGS.values().as_slice());
    check_text(&package.join("bounds/moved.bounds"), &bounds, write, again);
    assert_eq!(entries(&directory), [records].into(), "{}: generated files", directory.display());
}
