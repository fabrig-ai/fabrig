//! This family's generated records and bounds (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod drift {
    use skein_codegen::{bounds_text, check_drift, generate, values};
    use smith_transcript::{SCHEMA, v8};

    const REGENERATE: &str = "SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-transcript --test drift";

    #[test]
    fn transcript_schema_matches_generated_code() {
        let root = skein_scratch::paths::package();
        let schema = &values(SCHEMA).schema;
        assert_eq!(schema.version, 8, "current family version");
        let output = generate(schema);
        check_drift(&root.join("src/generated/transcript.rs"), output.records.as_bytes(), REGENERATE);
        let bounds = bounds_text(v8::DECLARATIONS, v8::CEILINGS.values().as_slice());
        check_drift(&root.join("bounds/transcript.bounds"), bounds.as_bytes(), REGENERATE);
    }
}
