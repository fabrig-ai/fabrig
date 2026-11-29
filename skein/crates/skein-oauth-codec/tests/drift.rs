//! The kept record's schema, generated code and bounds (skein/docs/design/data/codec/golden.md, 1).

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use skein_oauth_codec::{SCHEMA, v3};
    use skein_scratch::{Scratch, paths};

    const GENERATED: &str = "src/generated/oauth.rs";
    const BOUNDS: &str = "bounds/oauth.bounds";
    const REGENERATE: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p skein-oauth-codec --test drift -E 'test(=tests::the_saved_token_schema_has_no_drift)'";

    fn compare<'a>(path: &'a Path, bytes: &[u8]) -> Result<(), &'a Path> {
        if fs::read(path).ok().as_deref() == Some(bytes) { Ok(()) } else { Err(path) }
    }

    fn check(path: &Path, bytes: &[u8], write: bool) {
        if write {
            fs::create_dir_all(path.parent().expect("output has a parent")).expect("output directory");
            fs::write(path, bytes).expect("write generated output");
        } else if let Err(path) = compare(path, bytes) {
            #[expect(clippy::disallowed_macros, reason = "Cargo provides the integration test scratch directory")]
            let made = Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join("oauth-drift")
                .join(path.file_name().expect("output has a name"));
            fs::create_dir_all(made.parent().expect("output parent")).expect("failure directory");
            fs::write(&made, bytes).expect("write generated output for inspection");
            panic!("{} drifted; output at {}; {REGENERATE}", path.display(), made.display());
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "skein's round: reads SKEIN_CODEGEN_WRITE, the codegen rewrite switch"
    )]
    fn the_saved_token_schema_has_no_drift() {
        let schema = &skein_codegen::values(SCHEMA).schema;
        let output = skein_codegen::generate(schema);
        let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
        let codec = paths::package();
        check(&codec.join(GENERATED), output.records.as_bytes(), write);
        let bounds = skein_codegen::bounds_text(v3::DECLARATIONS, v3::CEILINGS.values().as_slice());
        check(&codec.join(BOUNDS), bounds.as_bytes(), write);
    }

    #[test]
    fn one_changed_byte_names_the_drifted_generated_file() {
        let scratch = Scratch::new("oauth-drift");
        let path = scratch.path().join("oauth.rs");
        let generated = fs::read(paths::package().join(GENERATED)).expect("read generated code");
        fs::write(&path, &generated).expect("copy generated code into scratch");
        assert_eq!(compare(&path, &generated), Ok(()));

        let mut changed = generated.clone();
        *changed.first_mut().expect("generated code has a first byte") ^= 1;
        fs::write(&path, changed).expect("write one changed byte into the copy");
        assert_eq!(compare(&path, &generated), Err(path.as_path()));
    }
}
