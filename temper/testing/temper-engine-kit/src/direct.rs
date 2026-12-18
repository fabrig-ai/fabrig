//! What a direct change adds to the kit: the land job's conflict.
use crate::D;
use crate::agents::live;
use crate::script::{Need, NeedKind};
use jig_domain_contract::ops::Op;
use jig_domain_core::documents::{ContractLine, Document};
use jig_domain_core::reads::{Answer, Read};
use jig_domain_people as people;
use std::collections::BTreeSet;

impl D {
    /// The files a member's squash onto `below` cannot take: those both the member and `below` changed since
    /// their common ancestor, to different bytes. The land job answers a conflict where there are some.
    pub(crate) fn land_conflicts(&self, below: u64, head: u64) -> Vec<Box<[u8]>> {
        let fake = &self.world.fake;
        let bound = self.world.fake_env.limits.limits.commits;
        let mut pending = BTreeSet::from([head]);
        let mut common = None;
        for _ in 0..bound {
            let Some(commit) = pending.pop_last() else { break };
            if fake.is_ancestor(commit, below) {
                common = Some(commit);
                break;
            }
            let object = fake.object(commit).expect("fetched head ancestry");
            pending.extend(object.parent);
            pending.extend(object.merge_parent);
        }
        let common = common.expect("a common ancestor within the fake's commit bound");
        let before = &fake.object(common).expect("merge base").tree;
        let after = &fake.object(head).expect("member head").tree;
        let tree = &fake.object(below).expect("prefix below").tree;
        let paths: BTreeSet<_> = before.iter().chain(after.iter()).map(|(path, _)| path.clone()).collect();
        paths
            .into_iter()
            .filter(|path| before.get(path) != after.get(path))
            .filter(|path| tree.get(path) != before.get(path) && tree.get(path) != after.get(path))
            .map(|path| path.as_ref().into())
            .collect()
    }
}
