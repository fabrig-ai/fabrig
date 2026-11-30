//! Store translation drift (jig/docs/design/contracts.md, 2).
use alloc::collections::BTreeSet;
use jig_protocol_store_core::SCHEMA as CORE_SCHEMA;
use jig_protocol_store_families::{ACCOUNTS_SCHEMA, COMPONENT_SCHEMA, NOTES_SCHEMA};
use jig_protocol_store_people::SCHEMA as PEOPLE_SCHEMA;
use jig_protocol_store_settings::SCHEMA as SETTINGS_SCHEMA;
use jig_protocol_store_tasks::SCHEMA as TASKS_SCHEMA;
use skein_codegen::{
    drift::{check_text, entries},
    parse, translate,
};

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-store-records --lib -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
#[expect(clippy::disallowed_macros, reason = "the test formats drift file paths from their stems")]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let generated = root.join("src/generated");
    let mut expected = BTreeSet::new();
    for (stem, source) in [
        ("accounts", ACCOUNTS_SCHEMA),
        ("component", COMPONENT_SCHEMA),
        ("core", CORE_SCHEMA),
        ("notes", NOTES_SCHEMA),
        ("people", PEOPLE_SCHEMA),
        ("settings", SETTINGS_SCHEMA),
        ("tasks", TASKS_SCHEMA),
    ] {
        let path = generated.join(format!("{stem}.rs"));
        let schema = parse(source).unwrap_or_else(|error| panic!("{stem} schema: {error}"));
        let maps_path = root.join("schema").join(format!("{stem}.maps"));
        let maps =
            std::fs::read_to_string(&maps_path).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
        let output = translate(&schema, &maps).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
        check_text(&path, &output, write, AGAIN);
        expected.insert(path);
    }
    assert_eq!(entries(&generated), expected, "{}: generated files", generated.display());
}
