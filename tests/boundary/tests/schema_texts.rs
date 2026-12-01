//! Current family texts are embedded only by their public owner constants
//! (skein/docs/design/data/codec/golden.md, section 1).

use std::{
    fs,
    path::{Path, PathBuf},
};

use fabrig_boundary::{
    schema_texts::{findings, inspect, owners, try_findings},
    snapshot::Snapshot,
};
use skein_scratch::Scratch;

fn tree(files: &[(&str, impl AsRef<[u8]>)]) -> (Scratch, Snapshot) {
    let scratch = Scratch::new("schema-texts");
    let list = scratch.path().join("tools/merge");
    fs::create_dir_all(&list).expect("codec list directory");
    fs::write(list.join("codecs.txt"), "owner/src/generated/people.rs owner/schema/people-v1.schema\n")
        .expect("codec list");
    for (name, source) in files {
        let file = scratch.path().join(name);
        fs::create_dir_all(file.parent().expect("fixture source directory")).expect("fixture directory");
        fs::write(file, source).expect("fixture source");
    }
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture sources");
    (scratch, snapshot)
}

#[test]
fn schema_includes_are_confined_to_the_owner_constant() {
    let owners = owners(
        "owner/src/generated/current.rs owner/schema/current-v1.schema owner/schema/current-v1-part1.schema owner/schema/current.maps",
    );
    assert_eq!(owners.len(), 2, "maps are not schema texts");
    let owner = Path::new("owner/src/lib.rs");
    let good = r#"pub const SCHEMA: &str = concat!(include_str!("../schema/current-v1.schema"), include_str!("../schema/current-v1-part1.schema"));"#;
    let (seen, failures) = inspect(owner, good, &owners);
    assert_eq!(seen.len(), 2);
    assert!(failures.is_empty(), "{failures:?}");
    let bad = r##"// include_str!("../owner/schema/current-v1.schema")
const TEXT: &str = r#"include_str!("../owner/schema/current-v1.schema")"#;
fn fixture() { family!(
 include_str! {"../owner/schema/current-v1.schema"}); }"##;
    let (_, failures) = inspect(Path::new("tests/fixture.rs"), bad, &owners);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with("tests/fixture.rs:4:"), "{failures:?}");
    for source in [
        "const SCHEMA: &str = include_str!(\"../schema/current-v1.schema\");",
        "pub const WRONG: &str = include_str!(\"../schema/current-v1.schema\");",
        "fn fixture() { include_str!(\"../schema/current-v1.schema\"); }",
    ] {
        assert_eq!(inspect(owner, source, &owners).1.len(), 1, "{source}");
    }
    let (_, failures) = inspect(Path::new("other/src/lib.rs"), good, &owners);
    assert!(failures.is_empty(), "unlisted texts are outside this check");

    let shared_owners = self::owners(
        "a-codec/src/generated/x.rs owner/schema/x-v1.schema\n\
         owner/src/generated/x.rs owner/schema/x-v1.schema owner/schema/x.maps",
    );
    let source = r#"pub const SCHEMA: &str = include_str!("../../owner/schema/x-v1.schema");"#;
    let (seen, failures) = inspect(Path::new("a-codec/src/lib.rs"), source, &shared_owners);
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(seen, [PathBuf::from("owner/schema/x-v1.schema")]);

    let (seen, failures) = inspect(Path::new("b-codec/src/lib.rs"), source, &shared_owners);
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(
        failures,
        ["b-codec/src/lib.rs:1: owner/schema/x-v1.schema must be embedded only in its owner's public schema constant"]
    );
}

#[test]
fn owned_literal_prefilter_agrees_with_the_full_scan() {
    let files = [
        ("owner/src/lib.rs", r#"pub const SCHEMA: &str = include_str!("../schema/peo\x70le-v1.sche\x6da");"#),
        ("tests/bad.rs", r##"fn bad() { family!(include_str!{r#"../owner/schema/people-v1.schema"#}); }"##),
        ("tests/comment.rs", "// include_str!(\"../owner/schema/people-v1.schema\")"),
        ("tests/raw.rs", r##"const TEXT: &str = r#"include_str!("../owner/schema/people-v1.schema")"#;"##),
        ("tests/escaped.rs", r#"const TEXT: &str = "include_str!(\"../owner/schema/peo\x70le-v1.schema\")";"#),
        ("tests/unowned.rs", r#"const OTHER: &str = include_str!("../owner/schema/other-v1.schema");"#),
    ];
    let (_scratch, snapshot) = tree(&files);
    let owners = owners(snapshot.text(Path::new("tools/merge/codecs.txt")).expect("codec list"));
    let mut matching_embeds = Vec::new();
    let mut unfiltered = Vec::new();
    for (path, source) in files {
        let (seen, failures) = inspect(Path::new(path), source, &owners);
        matching_embeds.extend(seen);
        unfiltered.extend(failures);
    }
    assert_eq!(matching_embeds, [PathBuf::from("owner/schema/people-v1.schema")]);
    assert_eq!(unfiltered.len(), 1, "{unfiltered:?}");
    assert_eq!(findings(&snapshot), unfiltered);
}

fn assert_invalid_utf8(snapshot: &Snapshot) {
    let error = try_findings(snapshot).expect_err("the schema scan must refuse invalid UTF-8");
    assert!(
        error.contains(
            r#"tracked Rust source: Error { kind: InvalidData, message: "stream did not contain valid UTF-8" }"#
        ),
        "{error}"
    );
}

#[test]
fn invalid_utf8_with_a_schema_marker_fails() {
    let (_scratch, snapshot) = tree(&[("invalid.rs", b"include_str!(\"people-v1.schema\"); \xff")]);
    assert_invalid_utf8(&snapshot);
}

#[test]
fn invalid_utf8_without_a_schema_marker_fails() {
    let (_scratch, snapshot) = tree(&[("invalid.rs", b"\xff")]);
    assert_invalid_utf8(&snapshot);
}
