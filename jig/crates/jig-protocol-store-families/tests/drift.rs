//! Store records and bounds drift (jig/docs/design/contracts.md, 2).
#![cfg(test)]
extern crate alloc;

use alloc::collections::BTreeSet;
use jig_protocol_store_families::{
    ACCOUNTS_SCHEMA, COMPONENT_SCHEMA, NOTES_SCHEMA, OPENINGS_SCHEMA, REGISTRY_SCHEMA, SECRETS_SCHEMA, accounts_v2,
    component_v3, notes_v1, openings_v3, registry_v1, secrets_v1,
};
use skein_codegen::{
    bounds_text,
    drift::{check_text, entries},
    generate, parse,
};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-store-families --test drift -E 'test(=generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
#[expect(clippy::disallowed_macros, reason = "the test formats drift file paths from their stems")]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let generated = root.join("src/generated");
    let mut expected = BTreeSet::new();
    for (stem, source, declarations, ceilings) in [
        ("accounts", ACCOUNTS_SCHEMA, accounts_v2::DECLARATIONS, accounts_v2::CEILINGS.values()),
        ("component", COMPONENT_SCHEMA, component_v3::DECLARATIONS, component_v3::CEILINGS.values()),
        ("notes", NOTES_SCHEMA, notes_v1::DECLARATIONS, notes_v1::CEILINGS.values()),
        ("openings", OPENINGS_SCHEMA, openings_v3::DECLARATIONS, openings_v3::CEILINGS.values()),
        ("registry", REGISTRY_SCHEMA, registry_v1::DECLARATIONS, registry_v1::CEILINGS.values()),
        ("secrets", SECRETS_SCHEMA, secrets_v1::DECLARATIONS, secrets_v1::CEILINGS.values()),
    ] {
        let path = generated.join(format!("{stem}.rs"));
        let schema = parse(source).unwrap_or_else(|error| panic!("{stem} schema: {error}"));
        check_text(&path, &generate(&schema).records, write, AGAIN);
        let bounds = bounds_text(declarations, ceilings.as_slice());
        check_text(&root.join("bounds").join(format!("{stem}.bounds")), &bounds, write, AGAIN);
        expected.insert(path);
    }
    assert_eq!(entries(&generated), expected, "{}: generated files", generated.display());
}
