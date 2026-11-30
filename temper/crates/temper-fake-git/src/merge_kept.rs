//! The fake's file-level model of a kept merge (temper/docs/design/protocol/git-operations.md, 1.7).
use skein_fake_checkout::git::{Remote, Tree};
use std::collections::BTreeSet;

fn ancestors(remote: &impl Remote, mut pending: Vec<u64>) -> BTreeSet<u64> {
    let mut seen = BTreeSet::new();
    while let Some(commit) = pending.pop() {
        if seen.insert(commit) {
            pending.extend(remote.parent(commit));
            pending.extend(remote.merge_parent(commit));
        }
    }
    seen
}

pub(crate) fn bases(remote: &impl Remote, first: u64, second: u64) -> Vec<u64> {
    let left = ancestors(remote, vec![first]);
    let right = ancestors(remote, vec![second]);
    let shared: BTreeSet<_> = left.intersection(&right).copied().collect();
    let parents =
        shared.iter().flat_map(|&commit| remote.parent(commit).into_iter().chain(remote.merge_parent(commit)));
    let older = ancestors(remote, parents.collect());
    shared.difference(&older).copied().collect()
}

/// The base to compare, only if the parents have exactly one best common ancestor.
#[must_use]
pub fn one_base(remote: &impl Remote, first: u64, second: u64) -> Option<u64> {
    match bases(remote, first, second).as_slice() {
        [base] => Some(*base),
        _ => None,
    }
}

/// Paths the second parent's tree changed that the proposed tree holds as the base does.
#[must_use]
pub fn drops(base: &Tree, theirs: &Tree, proposed: &Tree) -> Vec<Vec<u8>> {
    let paths: BTreeSet<_> = base.keys().chain(theirs.keys()).collect();
    paths
        .into_iter()
        .filter(|path| base.get(*path) != theirs.get(*path) && base.get(*path) == proposed.get(*path))
        .cloned()
        .collect()
}
