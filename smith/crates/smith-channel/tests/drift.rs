//! This family's generated records and bounds (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod drift {
    use skein_codegen::{bounds_text, check_drift, generate, values};
    use smith_channel::{CHANNEL_SCHEMA, v14};

    const REGENERATE: &str = "SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-channel --test drift";

    #[test]
    fn channel_schema_matches_generated_code() {
        let root = skein_scratch::paths::package();
        let schema = &values(CHANNEL_SCHEMA).schema;
        assert_eq!(schema.version, smith_channel::wire::VERSION, "current family version");
        let output = generate(schema);
        check_drift(&root.join("src/generated/channel.rs"), output.records.as_bytes(), REGENERATE);
        let bounds = bounds_text(v14::DECLARATIONS, v14::CEILINGS.values().as_slice());
        check_drift(&root.join("bounds/channel.bounds"), bounds.as_bytes(), REGENERATE);
    }
}
