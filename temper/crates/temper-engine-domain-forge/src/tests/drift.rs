//! The committed translations (skein/docs/design/data/codec/maps.md, 9).

use skein_scratch::paths;
use temper_test_env::check_generated;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-engine-domain-forge --lib -E 'test(drift)'";

#[expect(clippy::disallowed_macros, reason = "the translation drift test reads its own maps")]
const PUBLIC_MAPS: &str = include_str!("../../schema/public.maps");

#[test]
fn generated_translations_match_their_maps() {
    let schema = &skein_codegen::values(temper_client_protocol_wire::PUBLIC_SCHEMA).schema;
    let text = skein_codegen::translate(schema, PUBLIC_MAPS).expect("valid public maps");
    check_generated(&paths::package().join("src/generated/public.rs"), &text, AGAIN);
}
