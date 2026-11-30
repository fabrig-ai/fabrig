//! Store records and bounds drift (jig/docs/design/contracts.md, 2).
#![cfg(test)]
extern crate alloc;

use alloc::collections::BTreeSet;
use jig_protocol_store_people::{SCHEMA, people_v17};
use skein_codegen::{
    bounds_text,
    drift::{check_text, entries},
    generate, parse,
};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-store-people --test drift -E 'test(=generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let generated = root.join("src/generated");
    let path = generated.join("people.rs");
    let schema = parse(SCHEMA).expect("people schema");
    check_text(&path, &generate(&schema).records, write, AGAIN);
    let bounds = bounds_text(people_v17::DECLARATIONS, people_v17::CEILINGS.values().as_slice());
    check_text(&root.join("bounds/people.bounds"), &bounds, write, AGAIN);
    assert_eq!(entries(&generated), BTreeSet::from([path]), "{}: generated files", generated.display());
}
