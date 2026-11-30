//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use fabrig_boundary::formats::{FORMATS, Files, check};

const BOX: &str = "temper-toml/1/box.toml";
const ENGINE: &str = "temper-toml/1/engine.toml";
const NEXT_BOX: &str = "temper-toml/2/box.toml";
const KEPT_BYTES: &[u8] = b"# fixture\x80\n";
const CHANGED_BYTES: &[u8] = b"# fixture\x81\n";

fn files(entries: &[(&str, &[u8])]) -> Files {
    entries.iter().map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec())).collect()
}

#[test]
fn changing_one_byte_of_a_released_fixture_is_refused() {
    let path = format!("{}{BOX}", FORMATS[0]);
    let failures = check(&files(&[(&path, KEPT_BYTES)]), &files(&[(&path, CHANGED_BYTES)]));
    assert_eq!(failures, [format!("{path}: changed since its release; a format's fixtures are never edited")]);
}

#[test]
fn removing_a_released_fixture_is_refused() {
    let path = format!("{}{BOX}", FORMATS[0]);
    let failures = check(&files(&[(&path, KEPT_BYTES)]), &Files::new());
    assert_eq!(failures, [format!("{path}: removed since its release; a format's fixtures are never edited")]);
}

#[test]
fn additions_and_changes_outside_released_fixtures_pass() {
    let root = FORMATS[0];
    let config = format!("{root}{BOX}");
    let added = format!("{root}{ENGINE}");
    let next = format!("{root}{NEXT_BOX}");
    let outside = format!("{}-other/{BOX}", root.trim_end_matches('/'));
    let kept = (config.as_str(), KEPT_BYTES);
    for (case, base, tree) in [
        ("file added", files(&[kept]), files(&[kept, (&added, KEPT_BYTES)])),
        ("directory added", files(&[kept]), files(&[kept, (&next, KEPT_BYTES)])),
        ("outside file edited", files(&[kept, (&outside, KEPT_BYTES)]), files(&[kept, (&outside, CHANGED_BYTES)])),
    ] {
        let failures = check(&base, &tree);
        assert!(failures.is_empty(), "{case}: {}", failures.join("\n"));
    }
}

#[test]
fn the_second_root_freezes_base_fixtures_but_allows_additions() {
    let root = FORMATS[1];
    let changed = format!("{root}charters/1/common.md");
    let removed = format!("{root}settings/1/sets.json");
    let added = format!("{root}settings/2/sets.json");
    let base = files(&[(&changed, KEPT_BYTES), (&removed, KEPT_BYTES)]);
    let tree = files(&[(&changed, CHANGED_BYTES), (&added, KEPT_BYTES)]);
    assert_eq!(
        check(&base, &tree),
        [
            format!("{changed}: changed since its release; a format's fixtures are never edited"),
            format!("{removed}: removed since its release; a format's fixtures are never edited"),
        ]
    );
}
