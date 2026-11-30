//! The committed translations (skein/docs/design/data/codec/maps.md, 9).

use skein_scratch::paths;
use temper_test_env::check_generated;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-protocol-store --lib -E 'test(drift)'";

#[expect(clippy::disallowed_macros, reason = "the translation drift test reads its own maps")]
const STORE_MAPS: &str = include_str!("../../schema/store.maps");

#[test]
fn generated_translations_match_their_maps() {
    let schema = &skein_codegen::values(temper_protocol_store_codec::SCHEMA).schema;
    let text = skein_codegen::translate(schema, STORE_MAPS).expect("valid store maps");
    check_generated(&paths::package().join("src/generated/store.rs"), &text, AGAIN);
}
