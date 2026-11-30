//! The client and public records and bounds match their schemas (skein/docs/design/data/codec/golden.md, 1).

use alloc::collections::BTreeSet;

use crate::{CLIENT_SCHEMA, PUBLIC_SCHEMA, public_v1, v44};
use skein_codegen::{bounds_text, drift, generate, values};
use skein_scratch::paths;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-client-protocol-wire --lib -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let generated = package.join("src/generated");
    let bounds = package.join("bounds");
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let mut expected = BTreeSet::new();
    for (stem, source, bounds_text) in [
        ("client", CLIENT_SCHEMA, bounds_text(v44::DECLARATIONS, v44::CEILINGS.values().as_slice())),
        ("public", PUBLIC_SCHEMA, bounds_text(public_v1::DECLARATIONS, public_v1::CEILINGS.values().as_slice())),
    ] {
        let output = generate(&values(source).schema);
        let records_path = generated.join(stem).with_extension("rs");
        drift::check_text(&records_path, &output.records, write, AGAIN);
        drift::check_text(&bounds.join(stem).with_extension("bounds"), &bounds_text, write, AGAIN);
        let _: bool = expected.insert(records_path);
    }
    assert_eq!(drift::entries(&generated), expected, "{}: {AGAIN}", generated.display());
}
