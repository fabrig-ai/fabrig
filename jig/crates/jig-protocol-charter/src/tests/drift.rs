//! Channel and charter translation drift (jig/docs/design/protocol/channel/testing.md, 1).

use alloc::collections::BTreeSet;
use skein_codegen::{drift, translate, values};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-charter --lib \
                     -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let generated = root.join("src/generated");
    let channel = generated.join("channel.rs");
    let charter = generated.join("charter.rs");
    let channel_maps = std::fs::read_to_string(root.join("schema/channel.maps")).expect("read schema/channel.maps");
    let charter_maps = std::fs::read_to_string(root.join("schema/charter.maps")).expect("read schema/charter.maps");
    let channel_code =
        translate(&values(smith_channel::CHANNEL_SCHEMA).schema, &channel_maps).expect("translate schema/channel.maps");
    let charter_code =
        translate(&values(smith_charter::SCHEMA).schema, &charter_maps).expect("translate schema/charter.maps");
    #[expect(
        clippy::disallowed_methods,
        reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files"
    )]
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    drift::check_text(&channel, &channel_code, write, AGAIN);
    drift::check_text(&charter, &charter_code, write, AGAIN);
    assert_eq!(
        drift::entries(&generated),
        BTreeSet::from([channel, charter]),
        "only the checked files belong in src/generated"
    );
}
