//! This family's generated records and bounds (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod drift {
    use skein_codegen::{bounds_text, check_drift, generate, values};
    use smith_local_protocol::{SCHEMA, local_store_v1};

    const REGENERATE: &str = "SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-local-protocol-codec --test drift";

    #[test]
    fn local_store_schema_matches_generated_code() {
        let root = skein_scratch::paths::package();
        let schema = &values(SCHEMA).schema;
        let output = generate(schema);
        check_drift(&root.join("src/generated/local_store.rs"), output.records.as_bytes(), REGENERATE);
        let bounds = bounds_text(local_store_v1::DECLARATIONS, local_store_v1::CEILINGS.values().as_slice());
        check_drift(&root.join("bounds/local_store.bounds"), bounds.as_bytes(), REGENERATE);
    }
}
