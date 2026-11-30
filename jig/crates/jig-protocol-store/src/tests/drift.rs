//! Store translation drift (jig/docs/design/contracts.md, 2).
use alloc::collections::BTreeSet;
use jig_protocol_store_families::OPENINGS_SCHEMA;
use skein_codegen::{
    drift::{check_text, entries},
    parse, translate,
};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-store --lib -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let generated = root.join("src/generated");
    let path = generated.join("openings.rs");
    let schema = parse(OPENINGS_SCHEMA).expect("openings schema");
    let maps_path = root.join("schema/openings.maps");
    let maps = std::fs::read_to_string(&maps_path).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
    let output = translate(&schema, &maps).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
    check_text(&path, &output, write, AGAIN);
    assert_eq!(entries(&generated), BTreeSet::from([path]), "{}: generated files", generated.display());
}
