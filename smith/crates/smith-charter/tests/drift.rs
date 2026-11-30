//! This family's generated records and bounds (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod drift {
    use skein_codegen::{bounds_text, check_drift, generate, values};
    use smith_charter::{SCHEMA, v5};

    const REGENERATE: &str = "SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-charter --test drift";

    #[test]
    fn charter_schema_matches_generated_code() {
        let root = skein_scratch::paths::package();
        let schema = &values(SCHEMA).schema;
        assert_eq!(schema.version, 5, "current family version");
        let output = generate(schema);
        check_drift(&root.join("src/generated/charter.rs"), output.records.as_bytes(), REGENERATE);
        let bounds = bounds_text(v5::DECLARATIONS, v5::CEILINGS.values().as_slice());
        check_drift(&root.join("bounds/charter.bounds"), bounds.as_bytes(), REGENERATE);
    }
}
