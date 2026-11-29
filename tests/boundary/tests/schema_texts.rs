//! Current family texts are embedded only by their public owner constants
//! (skein/docs/design/data/codec/golden.md, section 1).

use std::path::{Path, PathBuf};

use fabrig_boundary::schema_texts::{inspect, owners};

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
