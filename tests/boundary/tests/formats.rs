//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use fabrig_boundary::formats::{FORMATS, Files, FixtureEdit, check, current};
use fabrig_boundary::snapshot::Snapshot;
use skein_scratch::Scratch;
use std::{fs, os::unix::fs::symlink};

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
    let failures = check(&files(&[(&path, KEPT_BYTES)]), &files(&[(&path, CHANGED_BYTES)]), &[]);
    assert_eq!(failures, [format!("{path}: changed since its release; a format's fixtures are never edited")]);
}

#[test]
fn removing_a_released_fixture_is_refused() {
    let path = format!("{}{BOX}", FORMATS[0]);
    let failures = check(&files(&[(&path, KEPT_BYTES)]), &Files::new(), &[]);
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
        let failures = check(&base, &tree, &[]);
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
        check(&base, &tree, &[]),
        [
            format!("{changed}: changed since its release; a format's fixtures are never edited"),
            format!("{removed}: removed since its release; a format's fixtures are never edited"),
        ]
    );
}

const FOLD_BEFORE: &[u8] = b"before\n";
const FOLD_AFTER: &[u8] = b"after\n";
const FOLD_GONE: &[u8] = b"gone\n";
const FOLD: &[FixtureEdit] = &[
    FixtureEdit {
        path: "1/sets.json",
        before: "9160d4be34c8695bd172a76c7c7966587ea5a4d991ad22c87b2b91af54aa9ebb",
        after: Some("7b9a72466d3960eb2aacccfc848939453490db0678bd4725def3f789b891c919"),
    },
    FixtureEdit {
        path: "2/sets.json",
        before: "4b9f2c32577beb1ebc8ab2a1e226faaa9176a81cd4eedbaa22f8a0db919972b5",
        after: None,
    },
];

const FOLLOW_WAY: &[u8] = b"follow way\n";
const FOLLOW_REWRITE: &[FixtureEdit] = &[FixtureEdit {
    path: "1/sets.json",
    // The fold's after digest is this rewrite's before digest.
    before: "7b9a72466d3960eb2aacccfc848939453490db0678bd4725def3f789b891c919",
    after: Some("e5af00438419e210c43217ababc9b19eda2e6b5027081cef89936dfb205ea972"),
}];
const EXCEPTIONS: &[&[FixtureEdit]] = &[FOLD, FOLLOW_REWRITE];

fn settings(path: &str) -> String {
    format!("{}settings/{path}", FORMATS[1])
}

fn fold_paths() -> (String, String) {
    (settings("1/sets.json"), settings("2/sets.json"))
}

#[test]
fn the_whole_pinned_fold_passes() {
    let (rewrite, remove) = fold_paths();
    let base = files(&[(&rewrite, FOLD_BEFORE), (&remove, FOLD_GONE)]);
    let tree = files(&[(&rewrite, FOLD_AFTER)]);
    assert_eq!(check(&base, &tree, &[FOLD]), Vec::<String>::new());
}

#[test]
fn a_partial_fold_exempts_no_edit() {
    let (rewrite, remove) = fold_paths();
    let base = files(&[(&rewrite, FOLD_BEFORE), (&remove, FOLD_GONE)]);
    let tree = files(&[(&rewrite, FOLD_AFTER), (&remove, FOLD_GONE)]);
    assert_eq!(
        check(&base, &tree, &[FOLD]),
        [format!("{rewrite}: changed since its release; a format's fixtures are never edited")]
    );
}

#[test]
fn other_bytes_at_the_pinned_path_exempt_no_edit() {
    let (rewrite, remove) = fold_paths();
    for (before, after) in [(FOLD_BEFORE, CHANGED_BYTES), (CHANGED_BYTES, FOLD_AFTER)] {
        let base = files(&[(&rewrite, before), (&remove, FOLD_GONE)]);
        let tree = files(&[(&rewrite, after)]);
        assert_eq!(
            check(&base, &tree, &[FOLD]),
            [
                format!("{rewrite}: changed since its release; a format's fixtures are never edited"),
                format!("{remove}: removed since its release; a format's fixtures are never edited"),
            ]
        );
    }
}

#[test]
fn the_fold_does_not_exempt_an_unlisted_fixture() {
    let (rewrite, remove) = fold_paths();
    let unlisted = settings("1/overlays.json");
    let base = files(&[(&rewrite, FOLD_BEFORE), (&remove, FOLD_GONE), (&unlisted, KEPT_BYTES)]);
    let tree = files(&[(&rewrite, FOLD_AFTER), (&unlisted, CHANGED_BYTES)]);
    assert_eq!(
        check(&base, &tree, &[FOLD]),
        [format!("{unlisted}: changed since its release; a format's fixtures are never edited")]
    );
}

#[test]
fn the_pinned_fixture_cannot_change_after_the_fold() {
    let (rewrite, _) = fold_paths();
    let base = files(&[(&rewrite, FOLD_AFTER)]);
    let tree = files(&[(&rewrite, CHANGED_BYTES)]);
    assert_eq!(
        check(&base, &tree, &[FOLD]),
        [format!("{rewrite}: changed since its release; a format's fixtures are never edited")]
    );
}

#[test]
fn a_fixture_added_after_the_fold_cannot_be_removed() {
    let (rewrite, _) = fold_paths();
    let added = settings("1/added.json");
    let base = files(&[(&rewrite, FOLD_AFTER), (&added, KEPT_BYTES)]);
    let tree = files(&[(&rewrite, FOLD_AFTER)]);
    assert_eq!(
        check(&base, &tree, &[FOLD]),
        [format!("{added}: removed since its release; a format's fixtures are never edited")]
    );
}

fn check_follow_rewrite(path: &str, before: &[u8], after: &[u8]) -> Vec<String> {
    check(&files(&[(path, before)]), &files(&[(path, after)]), EXCEPTIONS)
}

#[test]
fn the_pinned_follow_rewrite_passes_independently_of_the_fold() {
    let (rewrite, _) = fold_paths();
    assert_eq!(check_follow_rewrite(&rewrite, FOLD_AFTER, FOLLOW_WAY), Vec::<String>::new());
}

#[test]
fn the_follow_rewrite_refuses_other_before_or_after_bytes() {
    let (rewrite, _) = fold_paths();
    for (before, after) in [(CHANGED_BYTES, FOLLOW_WAY), (FOLD_AFTER, CHANGED_BYTES), (FOLLOW_WAY, FOLD_AFTER)] {
        assert_eq!(
            check_follow_rewrite(&rewrite, before, after),
            [format!("{rewrite}: changed since its release; a format's fixtures are never edited")]
        );
    }
}

#[test]
fn the_follow_rewrite_does_not_exempt_another_fixture() {
    let (rewrite, other) = fold_paths();
    let base = files(&[(&rewrite, FOLD_AFTER), (&other, FOLD_GONE)]);
    let tree = files(&[(&rewrite, FOLLOW_WAY), (&other, CHANGED_BYTES)]);
    assert_eq!(
        check(&base, &tree, EXCEPTIONS),
        [format!("{other}: changed since its release; a format's fixtures are never edited")]
    );
}

#[test]
fn a_landed_fixture_under_a_symlinked_directory_is_removed() {
    let scratch = Scratch::new("formats-linked-directory");
    let root = scratch.path();
    let formats = root.join(FORMATS[0]);
    let target = formats.join("target");
    fs::create_dir_all(target.join("1")).expect("create target directory");
    fs::write(target.join("1/box.toml"), KEPT_BYTES).expect("write identical fixture at the target");
    symlink("target", formats.join("temper-toml")).expect("link the landed directory to the target");

    let path = format!("{}{BOX}", FORMATS[0]);
    let base = files(&[(&path, KEPT_BYTES)]);
    let snapshot = Snapshot::walked(root).expect("list fixture");
    assert_eq!(
        check(&base, &current(&snapshot, &base), &[]),
        [format!("{path}: removed since its release; a format's fixtures are never edited")]
    );
}
