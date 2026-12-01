//! Scripted tree answers at the walk's boundary (temper/docs/design/domain/forge/tree-walk.md, 7).
#![expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "the small fixture is a tree oracle")]

use crate::walk::{Bounds, Outcome, Walk, Walked};
use alloc::{boxed::Box, collections::BTreeMap, vec::Vec};
use skein_forge::{
    api::{Answer, Bound, Commit, Error, Excess, Read, TreeEntry, TreeEntryKind},
    measure,
};

pub(crate) const LEFT: Commit = [1; 32];
pub(crate) const RIGHT: Commit = [2; 32];
pub(crate) const ROOM: Bounds = Bounds { reads: 256, bytes: 32_768 };
const FILE: u32 = 0o100_644;
const DIR: u32 = 0o040_000;

pub(crate) fn blob(name: &[u8], id: u8, mode: u32) -> TreeEntry {
    TreeEntry { name: name.into(), object: [id; 32], kind: TreeEntryKind::Blob, mode }
}

pub(crate) fn folder(name: &[u8], object: Commit) -> TreeEntry {
    TreeEntry { name: name.into(), object, kind: TreeEntryKind::Tree, mode: DIR }
}

#[derive(Clone, Copy)]
pub(crate) enum Pages {
    Whole,
    Forgejo,
    GitHub,
}

#[derive(Debug)]
pub(crate) struct Trees(BTreeMap<Commit, Box<[TreeEntry]>>);

impl Trees {
    pub(crate) fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub(crate) fn put(&mut self, object: Commit, mut entries: Box<[TreeEntry]>) {
        git_order(&mut entries);
        assert!(self.0.insert(object, entries).is_none());
    }

    pub(crate) fn intern(&mut self, mut entries: Box<[TreeEntry]>) -> Commit {
        git_order(&mut entries);
        for (id, known) in &self.0 {
            if entries == *known && *id != LEFT && *id != RIGHT {
                return *id;
            }
        }
        let mut id = [0; 32];
        id[0] = u8::try_from(self.0.len().saturating_add(3)).expect("small fixture");
        assert!(self.0.insert(id, entries).is_none());
        id
    }

    pub(crate) fn answer(&self, read: &Read, pages: Pages) -> Answer {
        let Read::Tree { object, page } = *read else {
            unreachable!("only tree reads, got {read:?}");
        };
        let entries = self.0.get(&object).expect("unexpected object read");
        let chunk = match pages {
            Pages::Whole => entries.len().max(1),
            // Forgejo serves only two rows despite a request for three, and
            // marks every nonempty page truncated once the tree spans pages.
            Pages::Forgejo | Pages::GitHub => 2,
        };
        let start = usize::try_from(page.saturating_sub(1)).expect("test page").saturating_mul(chunk);
        let end = start.saturating_add(chunk).min(entries.len());
        let selected = entries.get(start..end).unwrap_or_default();
        let more = match pages {
            Pages::Whole | Pages::GitHub => end < entries.len(),
            Pages::Forgejo => entries.len() > chunk && !selected.is_empty(),
        };
        Answer::Tree { entries: selected.into(), more }
    }
}

fn git_order(entries: &mut [TreeEntry]) {
    entries.sort_by(|left, right| left.name.iter().chain(suffix(left)).cmp(right.name.iter().chain(suffix(right))));
}

fn suffix(entry: &TreeEntry) -> &[u8] {
    if entry.kind == TreeEntryKind::Tree { b"/" } else { b"" }
}

pub(crate) fn walk(patterns: &[&[u8]], bounds: Bounds) -> Walk {
    Walk::new(LEFT, RIGHT, patterns.iter().copied().map(Box::from).collect(), bounds)
}

pub(crate) fn walked(walk: &mut Walk) -> &Walked {
    assert_eq!(walk.next(), None, "no more reads after completion");
    let Some(Outcome::Walked(walked)) = walk.outcome() else {
        unreachable!("expected a walk result, got {:?}", walk.outcome());
    };
    walked
}

pub(crate) fn drive(walk: &mut Walk, trees: &Trees, pages: Pages) -> (Vec<Read>, Bounds) {
    let mut trace = Vec::new();
    let mut measured = Bounds { reads: 0, bytes: 0 };
    for _ in 0..ROOM.reads {
        let Some(read) = walk.next() else {
            break;
        };
        assert!(walk.outcome().is_none(), "a pending read is not a result");
        assert_eq!(walk.next(), None, "one read in flight");
        let answer = trees.answer(&read, pages);
        trace.push(read);
        measured.reads = measured.reads.saturating_add(1);
        measured.bytes = measured.bytes.saturating_add(measure::answer(&answer).expect("small answer"));
        walk.answered(Ok(answer));
    }
    (trace, measured)
}

fn page(object: Commit, page: u32) -> Read {
    Read::Tree { object, page }
}

fn paths(walk: &mut Walk, expected: &[&[u8]], temper_whole: bool, whole: bool) {
    let result = walked(walk);
    let actual: Vec<&[u8]> = result.paths.iter().map(Box::as_ref).collect();
    assert_eq!(actual, expected);
    assert_eq!((result.temper_whole, result.whole), (temper_whole, whole));
}

#[test]
fn compares_leaf_kind_mode_and_object_by_raw_name() {
    let mut trees = Trees::new();
    let old = trees.intern(Box::new([blob(b"old", 44, FILE)]));
    let new = trees.intern(Box::new([blob(b"new", 45, FILE)]));
    let turned = trees.intern(Box::new([blob(b"child", 46, FILE)]));
    let equal = trees.intern(Box::new([blob(b"same", 47, FILE)]));
    let submodule = TreeEntry {
        name: b"submodule".as_slice().into(),
        object: [88; 32],
        kind: TreeEntryKind::Commit,
        mode: 0o160_000,
    };
    trees.put(
        LEFT,
        Box::new([
            blob(b"one", 21, FILE),
            folder(b"gone", old),
            blob(b"before", 23, FILE),
            blob(b"turned", 24, FILE),
            blob(b"turned.md", 25, FILE),
            blob(b"mode", 26, FILE),
            blob(b"symlink", 27, 0o120_000),
            submodule.clone(),
            folder(b".temper", equal),
            blob(b"\xff", 28, FILE),
            blob(b"type", 88, submodule.mode),
        ]),
    );
    trees.put(
        RIGHT,
        Box::new([
            blob(b"one", 31, FILE),
            folder(b"added", new),
            blob(b"after", 23, FILE),
            folder(b"turned", turned),
            blob(b"turned.md", 25, FILE),
            blob(b"mode", 26, 0o100_755),
            blob(b"symlink", 37, 0o120_000),
            TreeEntry { object: [89; 32], ..submodule.clone() },
            folder(b".temper", equal),
            blob(b"\xff", 38, FILE),
            TreeEntry { name: b"type".as_slice().into(), ..submodule },
        ]),
    );
    let mut all = walk(&[b"**"], ROOM);
    let (reads, _) = drive(&mut all, &trees, Pages::Whole);
    assert_eq!(reads, [page(LEFT, 1), page(RIGHT, 1), page(new, 1), page(old, 1), page(turned, 1)]);
    paths(
        &mut all,
        &[
            b"added/new",
            b"after",
            b"before",
            b"gone/old",
            b"mode",
            b"one",
            b"submodule",
            b"symlink",
            b"turned",
            b"turned/child",
            b"type",
            b"\xff",
        ],
        true,
        true,
    );

    let mut only_temper = walk(&[], ROOM);
    assert_eq!(drive(&mut only_temper, &trees, Pages::Whole).0, [page(LEFT, 1), page(RIGHT, 1)]);
    paths(&mut only_temper, &[], true, true);
}

#[test]
fn finishes_temper_before_opening_only_relevant_folders() {
    let mut trees = Trees::new();
    let docs = trees.intern(Box::new([blob(b"guide.md", 15, FILE)]));
    let src = trees.intern(Box::new([blob(b"x.rs", 16, FILE)]));
    let early = trees.intern(Box::new([blob(b"x.rs", 17, FILE)]));
    let deep = trees.intern(Box::new([blob(b"x.rs", 18, FILE)]));
    let temper = trees.intern(Box::new([folder(b"nested", deep)]));
    trees.put(LEFT, Box::new([]));
    trees.put(
        RIGHT,
        Box::new([folder(b".temper", temper), folder(b"!early", early), folder(b"docs", docs), folder(b"src", src)]),
    );
    let first = [page(LEFT, 1), page(RIGHT, 1), page(temper, 1), page(deep, 1)];
    for (patterns, rest, expected) in [
        (&[][..], &[][..], &[b".temper/nested/x.rs".as_slice()][..]),
        (
            &[b"docs/*.md".as_slice()][..],
            &[page(docs, 1)][..],
            &[b".temper/nested/x.rs".as_slice(), b"docs/guide.md"][..],
        ),
        (
            &[b"**/x.rs".as_slice()][..],
            &[page(early, 1), page(docs, 1), page(src, 1)][..],
            &[b"!early/x.rs".as_slice(), b".temper/nested/x.rs", b"docs/guide.md", b"src/x.rs"][..],
        ),
    ] {
        let mut walk = walk(patterns, ROOM);
        assert_eq!(drive(&mut walk, &trees, Pages::Whole).0, first.iter().chain(rest).cloned().collect::<Vec<_>>());
        paths(&mut walk, expected, true, true);
    }
}

#[test]
fn follows_more_on_full_pages_and_short_forgejo_pages() {
    let mut trees = Trees::new();
    let old = trees.intern(Box::new([blob(b"e", 10, FILE)]));
    let new = trees.intern(Box::new([
        blob(b"a", 11, FILE),
        blob(b"b", 12, FILE),
        blob(b"c", 13, FILE),
        blob(b"d", 14, FILE),
        blob(b"e", 10, FILE),
        blob(b"f", 15, FILE),
    ]));
    trees.put(LEFT, Box::new([folder(b"docs", old)]));
    trees.put(RIGHT, Box::new([folder(b"docs", new)]));
    for (style, last) in [(Pages::Forgejo, 4), (Pages::GitHub, 3)] {
        let mut walk = walk(&[b"docs/**"], ROOM);
        let (reads, _) = drive(&mut walk, &trees, style);
        let mut expected = Vec::from([page(LEFT, 1), page(RIGHT, 1), page(old, 1)]);
        for at in 1..=last {
            expected.push(page(new, at));
        }
        assert_eq!(reads, expected);
        paths(&mut walk, &[b"docs/a", b"docs/b", b"docs/c", b"docs/d", b"docs/f"], true, true);
    }
}

fn temper_and_docs() -> (Trees, Commit, Commit) {
    let mut trees = Trees::new();
    let temper = trees.intern(Box::new([blob(b"ci.toml", 70, FILE)]));
    let docs = trees.intern(Box::new([blob(b"guide.md", 71, FILE)]));
    trees.put(LEFT, Box::new([]));
    trees.put(RIGHT, Box::new([folder(b".temper", temper), folder(b"docs", docs)]));
    (trees, temper, docs)
}

#[test]
fn a_page_and_its_measured_bytes_fit_at_the_bound_not_one_short() {
    let (trees, _, _) = temper_and_docs();
    let patterns = &[b"docs/*.md".as_slice()];
    let mut roomy = walk(patterns, ROOM);
    let (_, exact) = drive(&mut roomy, &trees, Pages::Whole);
    for bounds in
        [exact, Bounds { reads: exact.reads, bytes: ROOM.bytes }, Bounds { reads: ROOM.reads, bytes: exact.bytes }]
    {
        let mut walk = walk(patterns, bounds);
        let (_, used) = drive(&mut walk, &trees, Pages::Whole);
        assert_eq!((used.reads, used.bytes), (exact.reads, exact.bytes));
        paths(&mut walk, &[b".temper/ci.toml", b"docs/guide.md"], true, true);
    }
    for (bounds, issued) in [
        (Bounds { reads: exact.reads.saturating_sub(1), bytes: exact.bytes }, exact.reads.saturating_sub(1)),
        (Bounds { reads: exact.reads, bytes: exact.bytes.saturating_sub(1) }, exact.reads),
    ] {
        let mut walk = walk(patterns, bounds);
        assert_eq!(drive(&mut walk, &trees, Pages::Whole).1.reads, issued);
        paths(&mut walk, &[b".temper/ci.toml"], true, false);
    }
    let mut none = walk(patterns, Bounds { reads: 0, bytes: exact.bytes });
    paths(&mut none, &[], false, false);
}

#[test]
fn an_error_or_wrong_answer_fails_even_after_temper_is_whole() {
    let (trees, temper, docs) = temper_and_docs();
    for answer in [Err(Error::Forbidden), Ok(Answer::Done)] {
        let mut walk = walk(&[b"**"], ROOM);
        for next in [page(LEFT, 1), page(RIGHT, 1), page(temper, 1)] {
            assert_eq!(walk.next(), Some(next.clone()));
            walk.answered(Ok(trees.answer(&next, Pages::Whole)));
        }
        assert_eq!(walk.next(), Some(page(docs, 1)));
        walk.answered(answer);
        assert!(matches!(walk.outcome(), Some(Outcome::Failed)));
        assert_eq!(walk.next(), None);
    }
}

#[test]
fn too_large_leaves_the_unread_part_unknown_and_keeps_walking() {
    let (trees, temper, docs) = temper_and_docs();
    for (patterns, whole, rest) in [(&[b"docs/*.md".as_slice()][..], true, Some(page(docs, 1))), (&[][..], false, None)]
    {
        let mut walk = walk(patterns, ROOM);
        for next in [page(LEFT, 1), page(RIGHT, 1)] {
            assert_eq!(walk.next(), Some(next.clone()));
            walk.answered(Ok(trees.answer(&next, Pages::Whole)));
        }
        assert_eq!(walk.next(), Some(page(temper, 1)));
        walk.answered(Err(Error::TooLarge(Excess::at_least(Bound::Forge, 100, 101))));
        if let Some(next) = rest {
            assert_eq!(walk.next(), Some(next.clone()));
            walk.answered(Ok(trees.answer(&next, Pages::Whole)));
            paths(&mut walk, &[b"docs/guide.md"], false, whole);
        } else {
            paths(&mut walk, &[], false, whole);
        }
    }
}
