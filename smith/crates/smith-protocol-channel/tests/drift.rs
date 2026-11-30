//! This crate's generated translations (skein/docs/design/data/codec/README.md, 2).

#[cfg(test)]
mod drift {
    use skein_codegen::check_translation;

    const REGENERATE: &str = "SKEIN_CODEGEN_WRITE=1 cargo nextest run -p smith-protocol-channel --test drift";

    #[test]
    fn channel_translations_match_their_maps() {
        let root = skein_scratch::paths::package();
        check_translation(
            &root.join("schema/channel.maps"),
            &root.join("src/generated/channel.rs"),
            smith_channel::CHANNEL_SCHEMA,
            REGENERATE,
        );
    }
}
