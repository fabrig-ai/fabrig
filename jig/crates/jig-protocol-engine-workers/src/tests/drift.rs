//! Worker wire translation drift (jig/docs/design/protocol/channel/testing.md, 1).

use alloc::collections::BTreeSet;
use skein_codegen::{drift, translate, values};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-engine-workers --lib \
                     -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let generated = root.join("src/generated");
    let path = generated.join("worker_wire.rs");
    let maps = std::fs::read_to_string(root.join("schema/worker_wire.maps")).expect("read schema/worker_wire.maps");
    let output =
        translate(&values(jig_protocol_worker_wire::SCHEMA).schema, &maps).expect("translate schema/worker_wire.maps");
    #[expect(
        clippy::disallowed_methods,
        reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files"
    )]
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    drift::check_text(&path, &output, write, AGAIN);
    assert_eq!(drift::entries(&generated), BTreeSet::from([path]), "only the checked files belong in src/generated");
}
