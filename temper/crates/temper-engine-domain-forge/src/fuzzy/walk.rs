//! A flat-path oracle for the paged tree walk (temper/docs/design/domain/forge/tree-walk.md, 7).
#![expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "ordinary Rust flat comparison oracle")]

use crate::{
    tests::walk::{LEFT, Pages, RIGHT, ROOM, Trees, blob, drive, folder, walk, walked},
    walk::Bounds,
};
use alloc::{boxed::Box, collections::BTreeMap, vec::Vec};
use skein_forge::api::{Commit, TreeEntry};
use skein_lib::Rng;
use temper_protocol_reaches::matches;

type Flat = BTreeMap<Box<[u8]>, TreeEntry>;
const PATTERNS: &[&[u8]] = &[
    b"docs/*.md",
    b"**/x.rs",
    b"a/*/x.rs",
    b".temper/**",
    b"**/a/**/*.md",
    b"a/**",
    b"*/x.rs",
    b"**/readme.*",
    b"a/b",
];
const ROOTS: &[&[u8]] = &[b".temper", b"docs", b"a", b"src", b"\xfe"];
const BELOW: &[&[u8]] = &[b"readme.md", b"x.rs", b"b/x.rs", b"b/a/plan.md", b"c/d/e/x.rs"];

fn leaf(path: &[u8], rng: &mut Rng) -> TreeEntry {
    let mode = if rng.chance(200) { 0o100_755 } else { 0o100_644 };
    blob(path, u8::try_from(rng.below(3)).expect("three contents"), mode)
}

fn flat(rng: &mut Rng) -> Flat {
    let mut flat = BTreeMap::new();
    for &root in ROOTS {
        if rng.chance(200) {
            assert!(flat.insert(root.into(), leaf(root, rng)).is_none());
        } else {
            for &below in BELOW {
                if rng.chance(500) {
                    let path = [root, b"/", below].concat().into_boxed_slice();
                    let name = parts(&path).1;
                    let entry = leaf(name, rng);
                    assert!(flat.insert(path, entry).is_none());
                }
            }
        }
    }
    flat
}

fn parts(path: &[u8]) -> (&[u8], &[u8]) {
    if let Some(slash) = path.iter().rposition(|byte| *byte == b'/') {
        (path.get(..slash).expect("parent"), path.get(slash.saturating_add(1)..).expect("name"))
    } else {
        (b"", path)
    }
}

fn tree(trees: &mut Trees, commit: Commit, flat: &Flat) {
    let mut folders: BTreeMap<&[u8], Vec<TreeEntry>> = BTreeMap::from([(b"".as_slice(), Vec::new())]);
    for (path, entry) in flat {
        folders.entry(parts(path).0).or_default().push(entry.clone());
    }
    // Children sort after their parents, so build objects from the bottom up.
    for _ in 0..ROOM.reads {
        let (path, entries) = folders.pop_last().expect("root left to build");
        if path.is_empty() {
            trees.put(commit, entries.into_boxed_slice());
            return;
        }
        let (parent, name) = parts(path);
        let id = trees.intern(entries.into_boxed_slice());
        folders.entry(parent).or_default().push(folder(name, id));
    }
    unreachable!("bounded fixture depth and width");
}

#[test]
fn seeded_walk_agrees_with_a_flat_comparison_or_is_unknown() {
    for seed in 0..128_u64 {
        let mut rng = Rng::new(seed);
        let left = flat(&mut rng);
        let right = flat(&mut rng);
        let mut trees = Trees::new();
        tree(&mut trees, LEFT, &left);
        tree(&mut trees, RIGHT, &right);
        let oracle: Vec<&[u8]> = left
            .keys()
            .chain(right.keys())
            .filter(|path| left.get(*path) != right.get(*path))
            .map(Box::as_ref)
            .collect::<alloc::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let styles = [Pages::Forgejo, Pages::GitHub];
        let style = if rng.chance(500) { styles[0] } else { styles[1] };
        let mut all = walk(&[b"**"], ROOM);
        let (_, exact) = drive(&mut all, &trees, style);
        let full = walked(&mut all);
        assert!(full.whole && full.temper_whole, "seed {seed}");
        assert_eq!(full.paths.iter().map(Box::as_ref).collect::<Vec<_>>(), oracle, "seed {seed}");

        let mut patterns = Vec::new();
        for _ in 0..rng.below(4).saturating_add(1) {
            let index = usize::try_from(rng.below(u64::try_from(PATTERNS.len()).expect("small table"))).expect("index");
            patterns.push(*PATTERNS.get(index).expect("index in table"));
        }
        let limited = Bounds {
            reads: u32::try_from(rng.between(0, u64::from(exact.reads))).expect("bounded reads"),
            bytes: rng.between(0, exact.bytes),
        };
        for (patterns, bounds) in
            [(&[b"**".as_slice()][..], limited), (patterns.as_slice(), ROOM), (patterns.as_slice(), limited)]
        {
            let mut candidate = walk(patterns, bounds);
            let (_, used) = drive(&mut candidate, &trees, style);
            assert!(used.reads <= bounds.reads, "seed {seed}");
            let result = walked(&mut candidate);
            let actual: Vec<&[u8]> = result.paths.iter().map(Box::as_ref).collect();
            assert!(actual.windows(2).all(|pair| pair.first() < pair.last()), "seed {seed}");
            assert!(actual.iter().all(|path| oracle.binary_search(path).is_ok()), "seed {seed}: no invented paths");
            if bounds.reads == ROOM.reads && bounds.bytes == ROOM.bytes {
                assert!(result.whole && result.temper_whole, "seed {seed}");
            }
            for expected in &oracle {
                if (result.whole && patterns.iter().any(|pattern| matches(pattern, expected)))
                    || (result.temper_whole && (*expected == b".temper" || expected.starts_with(b".temper/")))
                {
                    assert!(actual.binary_search(expected).is_ok(), "seed {seed}: missing {expected:?}");
                }
            }
        }
    }
}
