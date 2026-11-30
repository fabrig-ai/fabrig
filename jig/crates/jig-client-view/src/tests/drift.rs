//! View record translation drift (skein/docs/design/data/codec/golden.md, 1).

use alloc::collections::BTreeSet;
use skein_codegen::{drift, translate, values};
use skein_scratch::paths;
use std::fs;

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let again = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-client-view --lib -E 'test(=tests::drift::generated_code_has_no_drift)'";
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let package = paths::package();
    let maps_path = package.join("schema/records.maps");
    let maps = fs::read_to_string(&maps_path).expect("view record translation maps");
    let code = translate(&values(crate::SCHEMA).schema, &maps).expect("translate view records");
    let generated = package.join("src/generated");
    let records = generated.join("records.rs");
    drift::check_text(&records, &code, write, again);
    assert_eq!(drift::entries(&generated), BTreeSet::from([records]), "{}: {again}", generated.display());
}
