//! The shared worker translation stays in step with its maps.

use skein_scratch::paths;
use temper_test_env::check_generated;

#[expect(clippy::disallowed_macros, reason = "the translation drift test reads its own maps")]
const MAPS: &str = include_str!("../../schema/worker_wire.maps");

#[test]
fn generated_worker_translation_matches_the_parts_maps() {
    let schema = &skein_codegen::values(temper_protocol_worker_wire::SCHEMA).schema;
    let generated = skein_codegen::translate(schema, MAPS).expect("valid worker parts maps");
    let path = paths::package().join("src/generated/worker_wire.rs");
    check_generated(
        &path,
        &generated,
        "run SKEIN_CODEGEN_WRITE=1 cargo test -p temper-service-core --lib -- --test-threads=1 drift",
    );
}
