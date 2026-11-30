//! The committed translations (skein/docs/design/data/codec/maps.md, 9).

use skein_scratch::paths;
use temper_test_env::check_generated;

const AGAIN: &str =
    "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-engine-domain-forge-vocabulary --lib -E 'test(drift)'";

#[expect(clippy::disallowed_macros, reason = "the translation drift test reads its own maps")]
const CLIENT_WIRE_MAPS: &str = include_str!("../../schema/client_wire.maps");

#[test]
fn generated_translations_match_their_maps() {
    let schema = &skein_codegen::values(temper_client_protocol_wire::CLIENT_SCHEMA).schema;
    let text = skein_codegen::translate(schema, CLIENT_WIRE_MAPS).expect("valid client_wire maps");
    check_generated(&paths::package().join("src/generated/client_wire.rs"), &text, AGAIN);
}
