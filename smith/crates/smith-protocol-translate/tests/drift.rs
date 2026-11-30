//! This crate's generated translations (skein/docs/design/data/codec/README.md, 2).

#[cfg(test)]
mod drift {
    use skein_codegen::check_translation;

    const REGENERATE: &str = "SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-protocol-translate --test drift";

    #[test]
    fn channel_translations_match_their_maps() {
        check("channel", smith_channel::CHANNEL_SCHEMA);
    }

    #[test]
    fn charter_translation_matches_generated_code() {
        check("charter", smith_charter::SCHEMA);
    }

    #[test]
    fn transcript_translation_matches_generated_code() {
        check("transcript", smith_transcript::SCHEMA);
    }

    fn check(stem: &str, schema: &'static str) {
        let root = skein_scratch::paths::package();
        check_translation(
            &root.join("schema").join(stem).with_extension("maps"),
            &root.join("src/generated").join(stem).with_extension("rs"),
            schema,
            REGENERATE,
        );
    }
}
