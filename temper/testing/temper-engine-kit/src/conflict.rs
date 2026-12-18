//! A conflict: the owner moving a branch under a change, the merge job that settles it, and the resolution run
//! that does when the job leaves it.
use crate::palette::OWNER;
use crate::script::{Act, Who};
use crate::{CHANNEL, D};
use jig_domain_host as host;
use skein_fake_forge_domain::{self as fake, api as raw};
use std::collections::BTreeMap;
use temper_engine_domain as engine;

/// What a merge job answers when it merged what it could: the conflicting file is settled.
const SETTLED: &[u8] = br#"{"settled":["file"],"left":[]}"#;
/// What a merge job answers when it leaves the conflict to a resolution.
const LEFT: &[u8] = br#"{"settled":[],"left":["file"]}"#;

impl D {
    /// The owner commits a file on a branch of the home repository, on its tip, and the branch moves to the new
    /// commit: returns it.
    pub fn push(&mut self, branch: &[u8], path: &str, bytes: &str) -> u64 {
        let world = &mut self.world;
        let limits = &mut world.fake_env.limits.limits;
        limits.content_bytes = limits.content_bytes.max(u32::try_from(bytes.len()).expect("a bounded file"));
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", branch, path.as_bytes(), bytes.as_bytes(), OWNER)
            .expect("the owner pushes the file")
    }

    /// The owner merges the pull of the home repository at the tip of its branch, as the forge's Merge does, and the deployment
    /// hears of it.
    pub fn merge_pull(&mut self, pull: u64) {
        let world = &mut self.world;
        let raw::Answer::Pull(read) = world.external(OWNER, raw::Op::Read(raw::Read::Pull { number: pull })) else {
            panic!("the pull to merge")
        };
        let head = world.fake.branch(b"org/repo", &read.head).expect("the pull's branch");
        let merge = raw::Write::Merge { number: pull, head, how: raw::MergeHow::Style };
        assert!(matches!(world.external(OWNER, raw::Op::Write(merge)), raw::Answer::Merged(_)), "the owner merges");
        let change = skein_forge::api::Change::Branch(read.head.clone());
        let hint = skein_forge::api::Hint { repository: temper_engine_forge_world::REPO, change, key: None };
        world.send(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint { hint })));
        self.run_until_quiet();
    }

    /// The tree of the merge of `base` into `head`: both trees, the change's version where both have a file.
    fn merged_tree(&self, head: u64, base: u64) -> Box<[raw::File]> {
        let mut tree = BTreeMap::new();
        for commit in [base, head] {
            for (path, content) in &self.world.fake.object(commit).expect("a commit of the fake forge").tree {
                tree.insert(path.clone(), content.clone());
            }
        }
        tree.into_iter().map(|(path, content)| raw::File { path, content }).collect()
    }

    /// Commit the merge of `base` into the tip of `branch` and push it where the run may push: the branch it is for.
    fn merge_into(
        &mut self,
        attempt: (skein_lib::Token, u64, u64),
        item: &engine::ForgeRepository,
        branch: &[u8],
        base: u64,
    ) {
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let head = self.world.fake.branch(&repository, branch).expect("the branch to merge into");
        let tree = self.merged_tree(head, base);
        let world = &mut self.world;
        let merged = fake::merge_commit(&mut world.fake, &world.fake_env.limits, head, base, tree, b"Resolve merge")
            .expect("the merge has both parents");
        // The checkout pushes to its own branch: a catch-up's is not the goal branch it merges.
        world.worker_push(attempt, item, item.push.as_deref().unwrap_or(branch), merged, 2);
    }

    /// The merge job settles the conflict by pushing a merge, unless the test told it to leave it.
    pub(crate) fn merge(&mut self, job: &host::JobAssignment) {
        let leave = self.script.iter().position(
            |(who, act)| matches!((who, act), (Who::Task(task), Act::Leave) if self.within(job.run.raw(), *task)),
        );
        let result = if let Some(at) = leave {
            self.script.remove(at);
            LEFT
        } else {
            let item = self.world.job_workspaces[&job.run.raw()].repositories[0].clone();
            let engine::ForgeStart::Merge { branch, base } = &item.start else {
                panic!("the merge job's checkout does not start at a merge: {:?}", item.start)
            };
            let base = fake::commit_count(base).expect("the base is a fake commit");
            let attempt = (CHANNEL, job.run.raw(), job.attempt.raw());
            self.merge_into(attempt, &item, branch, base);
            SETTLED
        };
        let end = self.world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Finished { result: result.into(), work: host::Work { left: None, saved: None } },
        );
        self.world.send(end);
    }

    /// A resolution run pushes the merge and finishes with the change.
    pub(crate) fn resolve(&mut self, run: &engine::Assignment) {
        let item = &run.workspace.repositories[0];
        let engine::ForgeStart::Merge { branch, base } = &item.start else { panic!("a resolution starts at a merge") };
        let base = fake::commit_count(base).expect("the base is a fake commit");
        self.merge_into((CHANNEL, run.task, run.attempt), item, branch, base);
        self.finish_with_change(run);
    }
}
