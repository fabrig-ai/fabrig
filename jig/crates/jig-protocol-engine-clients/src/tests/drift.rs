//! The engine's wire translations match their maps (skein/docs/design/data/codec/golden.md, 1).

use alloc::collections::BTreeSet;
use std::fs;

use jig_client_protocol_wire::{CLIENT_SCHEMA, PUBLIC_SCHEMA};
use jig_protocol_engine_clients_codec::SCHEMA;
use skein_codegen::{drift, translate, values};
use skein_scratch::paths;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-engine-clients --lib -E 'test(=component::tests::drift::generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let generated = package.join("src/generated");
    let maps = package.join("schema");
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let mut expected = BTreeSet::new();
    for (stem, source) in [("cursor", SCHEMA), ("client", CLIENT_SCHEMA), ("public", PUBLIC_SCHEMA)] {
        let maps_path = maps.join(stem).with_extension("maps");
        let maps = fs::read_to_string(&maps_path).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
        let output =
            translate(&values(source).schema, &maps).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
        let path = generated.join(stem).with_extension("rs");
        drift::check_text(&path, &output, write, AGAIN);
        let _: bool = expected.insert(path);
    }
    assert_eq!(drift::entries(&generated), expected, "{}: {AGAIN}", generated.display());
}
