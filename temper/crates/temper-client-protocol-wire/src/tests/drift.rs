//! The committed records and bounds (skein/docs/design/data/codec/golden.md, 1).

use crate::{CLIENT_SCHEMA, PUBLIC_SCHEMA, public_v1, v1};
use skein_scratch::paths;
use temper_test_env::check_generated;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-client-protocol-wire --lib -E 'test(drift)'";

#[test]
fn schema_matches_generated_records_and_bounds() {
    let root = paths::package();
    for (source, records, bounds, declarations, ceilings) in [
        (
            CLIENT_SCHEMA,
            "src/generated/client_wire.rs",
            "bounds/client_wire.bounds",
            v1::DECLARATIONS,
            v1::CEILINGS.values(),
        ),
        (
            PUBLIC_SCHEMA,
            "src/generated/public.rs",
            "bounds/public.bounds",
            public_v1::DECLARATIONS,
            public_v1::CEILINGS.values(),
        ),
    ] {
        let schema = &skein_codegen::values(source).schema;
        let output = skein_codegen::generate(schema);
        check_generated(&root.join(records), &output.records, AGAIN);
        let text = skein_codegen::bounds_text(declarations, ceilings.as_slice());
        check_generated(&root.join(bounds), &text, AGAIN);
    }
}
