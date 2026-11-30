//! The family's generated code and bounds cannot drift (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use skein_scratch::paths;
    use skein_ui_example_view_codec::{
        SCHEMA,
        records::{CEILINGS, DECLARATIONS},
    };

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "skein's round: reads SKEIN_CODEGEN_WRITE, the codegen rewrite switch"
    )]
    fn records_match_their_generated_code() {
        let schema = &skein_codegen::values(SCHEMA).schema;
        let output = skein_codegen::generate(schema);
        let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
        let root = paths::package();
        check(&root.join("src/generated/notes.rs"), output.records.as_bytes(), write);
        let bounds = skein_codegen::bounds_text(DECLARATIONS, CEILINGS.values().as_slice());
        check(&root.join("bounds/notes.bounds"), bounds.as_bytes(), write);
    }

    fn check(path: &Path, bytes: &[u8], write: bool) {
        if write {
            fs::create_dir_all(path.parent().expect("output has a parent")).expect("output directory");
            fs::write(path, bytes).expect("write generated output");
        } else {
            assert!(
                fs::read(path).ok().as_deref() == Some(bytes),
                "{} drifted: run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p skein-ui-example-view-codec --test drift -E 'test(=tests::records_match_their_generated_code)'",
                path.display()
            );
        }
    }
}
