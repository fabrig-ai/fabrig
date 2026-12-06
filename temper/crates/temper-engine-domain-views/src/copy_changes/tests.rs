use super::*;
use skein_forge::api::{TreeEntry, TreeEntryKind as Kind};
use skein_lib::{Decimal, bytes};

const BASE: Commit = [1; 32];
const HEAD: Commit = [2; 32];
const BUDGET: u32 = SIDE_BYTES + 4096;

#[expect(clippy::manual_map, reason = "the query owns the scripted path")]
fn start(path: Option<&[u8]>, diff: bool) -> Comparison {
    Comparison::start(
        BASE,
        HEAD,
        CopyChangesQuery {
            since: CopySince::Base,
            path: if let Some(path) = path { Some(path.into()) } else { None },
            diff,
        },
    )
}

fn entry(name: &[u8], kind: Kind, mode: u32, object: u8) -> TreeEntry {
    TreeEntry { name: name.into(), mode, kind, object: [object; 32] }
}

fn blob(name: &[u8], id: u8) -> TreeEntry {
    entry(name, Kind::Blob, 0o100_644, id)
}

fn dir(name: &[u8], id: u8) -> TreeEntry {
    entry(name, Kind::Tree, 0o040_000, id)
}

fn read(comparison: &mut Comparison) -> Read {
    let Step::Read(read) = comparison.next(BUDGET) else { panic!("expected a forge read") };
    read
}

fn tree(comparison: &mut Comparison, object: Commit, page: u32, entries: Box<[TreeEntry]>, more: bool) {
    assert_eq!(read(comparison), Read::Tree { object, page });
    comparison.accept(Answer::Tree { entries, more }).unwrap();
}

fn roots(comparison: &mut Comparison, before: Box<[TreeEntry]>, after: Box<[TreeEntry]>) {
    tree(comparison, BASE, 1, before, false);
    tree(comparison, HEAD, 1, after, false);
}

fn file(comparison: &mut Comparison, head: Commit, path: &[u8], bytes: &[u8], truncated: bool) {
    assert_eq!(read(comparison), Read::File { head, path: path.into(), max_bytes: SIDE_BYTES });
    comparison.accept(Answer::File { head, path: path.into(), bytes: bytes.into(), truncated }).unwrap();
}

fn done(comparison: &mut Comparison) -> CopyChanges {
    let Step::Done(changes) = comparison.next(BUDGET) else { panic!("unexpected forge read") };
    assert_eq!((changes.from, changes.to), (BASE, HEAD));
    *changes
}

fn counted(path: &[u8], change: CopyFileChange, added: u32, removed: u32) -> CopyChangedFile {
    CopyChangedFile { path: path.into(), change, lines: CopyLines::Counted(CopyLineCounts { added, removed }) }
}

#[test]
fn copy_changes_counts_and_diffs_in_git_order() {
    use CopyFileChange::{Added, Modified, Removed};
    let mut comparison = start(None, true);
    let stable = dir(b"stable", 6);
    tree(&mut comparison, BASE, 1, Box::new([blob(b"a.txt", 3), blob(b"gone", 4)]), true);
    tree(
        &mut comparison,
        HEAD,
        1,
        Box::new([
            blob(b"a-b", 7),
            entry(b"a.txt", Kind::Blob, 0o100_755, 3),
            dir(b"a", 8),
            dir(b"src", 9),
            stable.clone(),
        ]),
        false,
    );
    tree(&mut comparison, [8; 32], 1, Box::new([entry(b"x", Kind::Blob, 0o120_000, 10)]), false);
    tree(&mut comparison, BASE, 2, Box::new([dir(b"src", 5), stable]), false);
    tree(&mut comparison, [5; 32], 1, Box::new([blob(b"a.rs", 11)]), false);
    tree(&mut comparison, [9; 32], 1, Box::new([blob(b"a.rs", 12)]), false);
    file(&mut comparison, HEAD, b"a-b", b"added\n", false);
    file(&mut comparison, HEAD, b"a/x", b"../a.txt", false);
    file(&mut comparison, BASE, b"gone", b"gone\n", false);
    file(&mut comparison, BASE, b"src/a.rs", b"a\nb\n", false);
    file(&mut comparison, HEAD, b"src/a.rs", b"a\nB\nc\n", false);
    let changes = done(&mut comparison);
    assert_eq!(
        &*changes.files,
        &[
            counted(b"a-b", Added, 1, 0),
            counted(b"a.txt", Modified, 0, 0),
            counted(b"a/x", Added, 1, 0),
            counted(b"gone", Removed, 0, 1),
            counted(b"src/a.rs", Modified, 2, 1),
        ]
    );
    assert_eq!(changes.cut, None);
    assert_eq!(changes.diff_cut, None);
    assert_eq!(
        &*changes.diff,
        b"\
--- /dev/null\n+++ b/a-b\n@@ -0,0 +1,1 @@\n+added\n\
--- /dev/null\n+++ b/a/x\n@@ -0,0 +1,1 @@\n+../a.txt\n\\ No newline at end of file\n\
--- a/gone\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-gone\n\
--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,3 @@\n a\n-b\n+B\n+c\n"
    );
}

const NESTED_FILES: [&[u8]; 2] = [b"src/deep/leaf/a", b"src/deep/leaf/b"];

fn nested_change_trees(comparison: &mut Comparison) {
    roots(comparison, Box::new([dir(b"src", 3)]), Box::new([dir(b"src", 4)]));
    tree(comparison, [3; 32], 1, Box::new([dir(b"deep", 5)]), false);
    tree(comparison, [4; 32], 1, Box::new([dir(b"deep", 6)]), false);
    tree(comparison, [5; 32], 1, Box::new([dir(b"leaf", 7)]), false);
    tree(comparison, [6; 32], 1, Box::new([dir(b"leaf", 8)]), false);
    tree(comparison, [7; 32], 1, Box::new([blob(b"a", 9), blob(b"b", 10)]), false);
    tree(comparison, [8; 32], 1, Box::new([blob(b"a", 11), blob(b"b", 12)]), false);
}

fn nested_change_sides(comparison: &mut Comparison, path: Option<&[u8]>) {
    for name in NESTED_FILES {
        if path.is_none() || path == Some(name) {
            file(comparison, BASE, name, b"before\n", false);
            file(comparison, HEAD, name, b"after\n", false);
        }
    }
}

#[test]
fn a_kept_walk_diffs_the_same_files_without_reading_trees() {
    let mut counts = start(None, false);
    nested_change_trees(&mut counts);
    nested_change_sides(&mut counts, None);
    assert!(done(&mut counts).diff.is_empty());
    let walked = counts.take_walked().expect("the counts finished a walk");

    for path in [None, Some(b"src/deep/leaf/b".as_slice())] {
        let mut cold = start(path, true);
        let mut kept = Comparison::from_walked(BASE, HEAD, cold.query.clone(), &walked);
        nested_change_trees(&mut cold);
        nested_change_sides(&mut cold, path);
        nested_change_sides(&mut kept, path);
        let actual = done(&mut kept);
        assert_eq!(actual, done(&mut cold));
        assert!(!actual.diff.is_empty());
    }
}

#[test]
fn copy_changes_selects_only_a_listed_path() {
    for (path, diff) in [(b"b".as_slice(), true), (b"b", false), (b"stable", true), (b"missing", true)] {
        let mut comparison = start(Some(path), diff);
        let stable = blob(b"stable", 4);
        roots(&mut comparison, Box::new([stable.clone()]), Box::new([blob(b"a", 5), blob(b"b", 6), stable]));
        let selected = path == b"b";
        if selected {
            file(&mut comparison, HEAD, b"b", b"added\n", false);
        }
        let changes = done(&mut comparison);
        if selected {
            assert_eq!(&*changes.files, &[counted(b"b", CopyFileChange::Added, 1, 0)]);
        } else {
            assert!(changes.files.is_empty());
        }
        let expected: &[u8] = if selected && diff { b"--- /dev/null\n+++ b/b\n@@ -0,0 +1,1 @@\n+added\n" } else { b"" };
        assert_eq!(&*changes.diff, expected);
        assert_eq!((changes.cut, changes.diff_cut), (None, None));
    }
}

#[test]
fn copy_changes_names_binary_and_pairs_exact_renames_in_order() {
    use CopyFileChange::{Added, Modified, Removed, Renamed};
    let before = || {
        Box::new([
            blob(b"binary-before", 3),
            blob(b"edited-old", 4),
            blob(b"old-a", 5),
            blob(b"old-b", 5),
            entry(b"submodule", Kind::Commit, 0o160_000, 6),
        ])
    };
    let after = || {
        Box::new([
            blob(b"binary-after", 7),
            blob(b"binary-before", 8),
            blob(b"edited-new", 9),
            blob(b"new-a", 5),
            blob(b"new-b", 5),
            entry(b"submodule", Kind::Commit, 0o160_000, 10),
        ])
    };
    let renamed = |from: &[u8]| Renamed(CopyFileRename { from: from.into() });
    let mut comparison = start(None, true);
    roots(&mut comparison, before(), after());
    file(&mut comparison, HEAD, b"binary-after", b"x\0y", false);
    let mut probe = [b'x'; BINARY_PROBE];
    *probe.last_mut().unwrap() = 0;
    file(&mut comparison, BASE, b"binary-before", &probe, false);
    file(&mut comparison, HEAD, b"binary-before", b"no zero\n", false);
    file(&mut comparison, HEAD, b"edited-new", b"after\n", false);
    file(&mut comparison, BASE, b"edited-old", b"before\n", false);
    let changes = done(&mut comparison);
    assert_eq!(
        &*changes.files,
        &[
            CopyChangedFile { path: b"binary-after".as_slice().into(), change: Added, lines: CopyLines::Binary },
            CopyChangedFile { path: b"binary-before".as_slice().into(), change: Modified, lines: CopyLines::Binary },
            counted(b"edited-new", Added, 1, 0),
            counted(b"edited-old", Removed, 0, 1),
            counted(b"new-a", renamed(b"old-a"), 0, 0),
            counted(b"new-b", renamed(b"old-b"), 0, 0),
            CopyChangedFile { path: b"submodule".as_slice().into(), change: Modified, lines: CopyLines::Binary },
        ]
    );
    assert_eq!(
        &*changes.diff,
        b"\
--- /dev/null\n+++ b/edited-new\n@@ -0,0 +1,1 @@\n+after\n\
--- a/edited-old\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-before\n"
    );
    for path in [b"old-a", b"new-a"] {
        let mut one = start(Some(path), true);
        roots(&mut one, before(), after());
        let changes = done(&mut one);
        assert_eq!(&*changes.files, &[counted(b"new-a", renamed(b"old-a"), 0, 0)]);
        assert!(changes.diff.is_empty());
    }
}

fn file_path(index: u64) -> Box<[u8]> {
    let prefix: &[u8] = if index < 10 { b"file-0" } else { b"file-" };
    bytes::concat(&[prefix, Decimal::of(index).as_bytes()])
}

fn file_modes(mode: u32, count: u32) -> Box<[TreeEntry]> {
    let mut entries = List::with_capacity(count);
    for index in 0..count {
        entries.push(entry(&file_path(u64::from(index)), Kind::Blob, mode, 3)).unwrap();
    }
    entries.into_boxed()
}

#[test]
fn copy_changes_cuts_the_sixty_fifth_listed_file() {
    for (path, count, listed, cut) in [
        (None, 64, 64, None),
        (None, 65, 64, Some(b"file-64".as_slice())),
        (Some(b"file-64".as_slice()), 65, 0, Some(b"file-64".as_slice())),
    ] {
        let mut comparison = start(path, false);
        roots(&mut comparison, file_modes(0o100_644, count), file_modes(0o100_755, count));
        let changes = done(&mut comparison);
        assert_eq!(changes.files.len(), listed);
        assert_eq!(changes.cut.as_deref(), cut);
        for (index, file) in changes.files.iter().enumerate() {
            assert_eq!(*file, counted(&file_path(skein_lib::len_u64(index)), CopyFileChange::Modified, 0, 0));
        }
    }
}

#[test]
fn copy_changes_stops_at_the_next_tree_page_path() {
    let mut comparison = start(None, false);
    roots(&mut comparison, Box::new([]), Box::new([dir(b"parts", 3)]));
    for page in 1..=254 {
        tree(&mut comparison, [3; 32], page, Box::new([]), true);
    }
    let changes = done(&mut comparison);
    assert_eq!(changes.cut.as_deref(), Some(b"parts".as_slice()));
    assert!(changes.files.is_empty());
}

#[test]
fn copy_changes_marks_truncated_sides_without_diffing_them() {
    for cut_head in [BASE, HEAD] {
        let mut comparison = start(None, true);
        roots(&mut comparison, Box::new([blob(b"x", 3)]), Box::new([blob(b"x", 4)]));
        file(&mut comparison, BASE, b"x", b"before\n", cut_head == BASE);
        file(&mut comparison, HEAD, b"x", b"after\n", cut_head == HEAD);
        let changes = done(&mut comparison);
        assert_eq!(
            &*changes.files,
            &[CopyChangedFile {
                path: b"x".as_slice().into(),
                change: CopyFileChange::Modified,
                lines: CopyLines::Cut,
            }]
        );
        assert!(changes.diff.is_empty());
        assert_eq!((changes.cut, changes.diff_cut), (None, None));
    }
}

#[test]
fn copy_changes_keeps_counts_after_a_whole_line_diff_cut() {
    const LINE: &[u8] = b"one long but not very long line................................\n";
    let mut comparison = start(None, true);
    roots(&mut comparison, Box::new([]), Box::new([blob(b"a", 3), blob(b"b", 4), blob(b"c", 5)]));
    let width = u32::try_from(LINE.len()).unwrap();
    let lines = SIDE_BYTES.checked_div(width).unwrap();
    let mut large = Buffer::with_capacity(SIDE_BYTES);
    for _ in 0..lines {
        large.put(LINE).unwrap();
    }
    file(&mut comparison, HEAD, b"a", b"first\n", false);
    file(&mut comparison, HEAD, b"b", large.as_slice(), false);
    file(&mut comparison, HEAD, b"c", b"last\n", false);
    let changes = done(&mut comparison);
    assert_eq!(
        &*changes.files,
        &[
            counted(b"a", CopyFileChange::Added, 1, 0),
            counted(b"b", CopyFileChange::Added, lines, 0),
            counted(b"c", CopyFileChange::Added, 1, 0),
        ]
    );
    assert_eq!(changes.cut, None);
    assert_eq!(changes.diff_cut.as_deref(), Some(b"b".as_slice()));
    let mut expected = Buffer::with_capacity(DIFF_BYTES);
    expected.put(b"--- /dev/null\n+++ b/a\n@@ -0,0 +1,1 @@\n+first\n--- /dev/null\n+++ b/b\n@@ -0,0 +1,").unwrap();
    expected.put(Decimal::of(u64::from(lines)).as_bytes()).unwrap();
    expected.put(b" @@\n").unwrap();
    let kept = expected.room().checked_div(width.saturating_add(1)).unwrap();
    for _ in 0..kept {
        expected.put(b"+").unwrap();
        expected.put(LINE).unwrap();
    }
    assert_eq!(&*changes.diff, expected.as_slice());
}
