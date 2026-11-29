//! Committed tree listings for both faces of fake git.
use skein_fake_checkout::{
    Checkout,
    git::{self, Tree},
};
use std::collections::BTreeSet;

/// The name-status letter for a path in a two-tree comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Deleted,
    Modified,
    TypeChanged,
}

impl Change {
    #[must_use]
    pub const fn word(self) -> u8 {
        match self {
            Self::Added => b'A',
            Self::Deleted => b'D',
            Self::Modified => b'M',
            Self::TypeChanged => b'T',
        }
    }
}

/// List differing paths in git's recursive order; the flattened tree carries leaf names.
#[must_use]
pub fn changed<'a>(
    old: &'a Tree,
    old_links: &BTreeSet<Vec<u8>>,
    new: &'a Tree,
    new_links: &BTreeSet<Vec<u8>>,
) -> Vec<(Change, &'a [u8])> {
    let paths: BTreeSet<_> = old.keys().chain(new.keys()).collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let change = match (old.get(path), new.get(path)) {
                (None, Some(_)) => Change::Added,
                (Some(_), None) => Change::Deleted,
                (Some(_), Some(_)) if old_links.contains(path) != new_links.contains(path) => Change::TypeChanged,
                (Some(old), Some(new)) if old != new => Change::Modified,
                (Some(_), Some(_)) => return None,
                (None, None) => unreachable!("union of the two trees"),
            };
            Some((change, path.as_slice()))
        })
        .collect()
}

fn modes_path(checkout: &Checkout, at: &[u8], commit: u64) -> Vec<u8> {
    let directory = git::directory(checkout, at);
    [directory.as_slice(), b"/temper-tree-links/", commit.to_string().as_bytes()].concat()
}

/// Fixture: mark a blob containing the link target as a symlink in this local object.
/// The fake forge's flat byte trees do not carry modes.
pub fn mark_link(checkout: &mut Checkout, at: &[u8], commit: u64, path: &[u8]) {
    assert!(git::object_present(checkout, at, commit), "only a local object can have a mode fixture");
    checkout.write(&[modes_path(checkout, at, commit).as_slice(), b"/", path].concat(), b"");
}

#[must_use]
pub fn links(checkout: &Checkout, at: &[u8], commit: u64) -> BTreeSet<Vec<u8>> {
    checkout.tree(&modes_path(checkout, at, commit)).into_keys().collect()
}
