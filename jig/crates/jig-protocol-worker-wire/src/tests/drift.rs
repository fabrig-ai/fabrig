//! Worker wire records and bounds drift (jig/docs/design/protocol/channel/testing.md, 1).

use alloc::collections::BTreeSet;
use skein_codegen::{bounds_text, drift, generate, values};

use crate::{SCHEMA, v22};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-worker-wire --lib \
                     -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let generated = root.join("src/generated");
    let path = generated.join("worker_wire.rs");
    let output = generate(&values(SCHEMA).schema);
    let bounds = bounds_text(v22::DECLARATIONS, v22::CEILINGS.values().as_slice());
    #[expect(
        clippy::disallowed_methods,
        reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files"
    )]
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    drift::check_text(&path, &output.records, write, AGAIN);
    drift::check_text(&root.join("bounds/worker_wire.bounds"), &bounds, write, AGAIN);
    assert_eq!(drift::entries(&generated), BTreeSet::from([path]), "only the checked files belong in src/generated");
}
