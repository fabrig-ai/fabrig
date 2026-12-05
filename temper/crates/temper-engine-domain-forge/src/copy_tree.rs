//! Copy trees kept in memory (temper/docs/design/domain/copies/ways.md, 2).
use skein_forge::api::{Commit, Repository};
use skein_lib::Env;
use temper_protocol_temper_dir::Reading;

use crate::{Domain, Limits};

pub(crate) const KEPT: u32 = 8;

/// The immutable tree named by a copy's repository and saved head.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CopyTree {
    pub repository: Repository,
    pub commit: Commit,
}

impl Domain {
    /// Start the same whole-tree read as the check before landing.
    #[must_use]
    pub fn begin_copy_tree(&self, env: &Env<Limits>, key: CopyTree) -> Option<Reading> {
        crate::workflows::temper_reading(self, env, key.repository, key.commit)
    }

    /// Take evidence for a new judgement without changing the kept tree, and renew its use.
    pub fn kept_copy_tree(&mut self, key: CopyTree) -> Option<Reading> {
        Some(self.copy_trees.get(key)?.evidence())
    }

    /// Keep a completed read, without its judgement.
    ///
    /// # Panics
    /// The caller must pass the completed read at the key's commit.
    pub fn keep_copy_tree(&mut self, key: CopyTree, tree: Reading) {
        assert!(tree.head() == key.commit && tree.next().is_none(), "only the completed tree at this commit is kept");
        let _evicted = self.copy_trees.insert(key, tree);
    }
}
