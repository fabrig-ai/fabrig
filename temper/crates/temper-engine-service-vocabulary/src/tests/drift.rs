//! The committed translations (skein/docs/design/data/codec/maps.md, 9).

use skein_scratch::paths;
use temper_test_env::check_generated;

const AGAIN: &str =
    "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-engine-service-vocabulary --lib -E 'test(drift)'";

#[expect(clippy::disallowed_macros, reason = "the translation drift test reads its own maps")]
const CLIENT_WIRE_MAPS: &str = include_str!("../../schema/client_wire.maps");

#[expect(clippy::disallowed_macros, reason = "the translation drift test reads its own maps")]
const WORKER_WIRE_MAPS: &str = include_str!("../../schema/worker_wire.maps");

#[test]
fn generated_translations_match_their_maps() {
    let root = paths::package();
    for (source, maps, generated) in [
        (temper_client_protocol_wire::CLIENT_SCHEMA, CLIENT_WIRE_MAPS, "src/generated/client_wire.rs"),
        (temper_protocol_worker_wire::SCHEMA, WORKER_WIRE_MAPS, "src/generated/worker_wire.rs"),
    ] {
        let schema = &skein_codegen::values(source).schema;
        let text = match skein_codegen::translate(schema, maps) {
            Ok(text) => text,
            Err(problem) => panic!("{generated}: {problem}"),
        };
        check_generated(&root.join(generated), &text, AGAIN);
    }
}
