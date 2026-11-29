//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use fabrig_boundary::formats::{Files, check};

const BOX: &str = "temper/docs/examples/formats/temper-toml/1/box.toml";
const ENGINE: &str = "temper/docs/examples/formats/temper-toml/1/engine.toml";
const NEXT_BOX: &str = "temper/docs/examples/formats/temper-toml/2/box.toml";
const OUTSIDE: &str = "temper/docs/examples/formats-other/box.toml";
const KEPT_BYTES: &[u8] = b"# fixture\x80\n";
const CHANGED_BYTES: &[u8] = b"# fixture\x81\n";

fn files(entries: &[(&str, &[u8])]) -> Files {
    entries.iter().map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec())).collect()
}

#[test]
fn changing_one_byte_of_a_released_fixture_is_refused() {
    let failures = check(&files(&[(BOX, KEPT_BYTES)]), &files(&[(BOX, CHANGED_BYTES)]));
    assert_eq!(
        failures,
        [
            "temper/docs/examples/formats/temper-toml/1/box.toml: changed since its release; a format's fixtures are never edited"
        ]
    );
}

#[test]
fn removing_a_released_fixture_is_refused() {
    let failures = check(&files(&[(BOX, KEPT_BYTES)]), &Files::new());
    assert_eq!(
        failures,
        [
            "temper/docs/examples/formats/temper-toml/1/box.toml: removed since its release; a format's fixtures are never edited"
        ]
    );
}

#[test]
fn additions_and_changes_outside_released_fixtures_pass() {
    let kept = (BOX, KEPT_BYTES);
    for (case, base, tree) in [
        ("file added", files(&[kept]), files(&[kept, (ENGINE, KEPT_BYTES)])),
        ("directory added", files(&[kept]), files(&[kept, (NEXT_BOX, KEPT_BYTES)])),
        ("outside file edited", files(&[kept, (OUTSIDE, KEPT_BYTES)]), files(&[kept, (OUTSIDE, CHANGED_BYTES)])),
    ] {
        let failures = check(&base, &tree);
        assert!(failures.is_empty(), "{case}: {}", failures.join("\n"));
    }
}
