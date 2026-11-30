//! The committed records and bounds (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod tests {
    use skein_scratch::paths;
    use temper_protocol_store_codec::{SCHEMA, v25};
    use temper_test_env::check_generated;

    const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p temper-protocol-store-codec --test drift";

    #[test]
    fn schema_matches_generated_records_and_bounds() {
        let root = paths::package();
        let schema = &skein_codegen::values(SCHEMA).schema;
        let output = skein_codegen::generate(schema);
        check_generated(&root.join("src/generated/store.rs"), &output.records, AGAIN);
        let bounds = skein_codegen::bounds_text(v25::DECLARATIONS, v25::CEILINGS.values().as_slice());
        check_generated(&root.join("bounds/store.bounds"), &bounds, AGAIN);
    }
}
