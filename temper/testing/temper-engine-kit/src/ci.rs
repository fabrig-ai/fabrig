//! The scripted CI: each new branch head of the home repository with no `build` verdict passes, unless a test
//! asked for the heads of a task's branch to fail first.
use crate::D;
use skein_fake_forge_domain::api as raw;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_forge_world::{self as forge_world, translate};

impl D {
    /// The next `heads` heads on the task's branch get a failed `build`; later heads pass. A change's branch is its
    /// row's, a goal's the branch it holds.
    pub fn ci_fails(&mut self, task: u64, heads: u32) {
        self.failing.push((task, heads));
    }

    /// The heads the kit failed, in order.
    #[must_use]
    pub fn failed_ci(&self) -> &[u64] {
        &self.failed
    }

    /// The branch a task's heads go to: a change's own, or the branch a goal holds.
    fn branch_of(&self, task: u64) -> Option<Box<[u8]>> {
        if let Some(row) = self.world.store.change(task) {
            return Some(row.branch);
        }
        self.world.store.rows.values().find_map(|record| match record {
            temper_engine_domain::Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Hold(hold) if hold.task == task => match &hold.name.what {
                    forge_top::What::Branch(parts) => Some(parts.join(&b'/').into()),
                    _ => None,
                },
                _ => None,
            },
            temper_engine_domain::Record::Core(_) => None,
        })
    }

    /// Whether the head about to be judged on `branch` is one a test asked to fail; counts it off.
    fn failing_head(&mut self, branch: &[u8]) -> bool {
        for at in 0..self.failing.len() {
            let (task, left) = self.failing[at];
            if left > 0 && self.branch_of(task).as_deref() == Some(branch) {
                self.failing[at].1 -= 1;
                return true;
            }
        }
        false
    }

    /// Judge the heads not yet judged, in the home repository and the adopted ones. True when any got a verdict.
    pub(crate) fn pass_ci(&mut self) -> bool {
        let mut passed = self.pass_ci_in(b"org/repo", forge_world::REPO);
        for (name, repository) in self.repositories.clone() {
            passed |= self.pass_ci_in(name.as_bytes(), repository);
        }
        passed
    }

    fn pass_ci_in(&mut self, name: &[u8], repository: skein_forge::api::Repository) -> bool {
        let heads: Vec<(Box<[u8]>, u64)> =
            self.world.fake.branches(name).iter().map(|(branch, head)| (branch.clone(), *head)).collect();
        let mut passed = false;
        for (branch, head) in heads {
            if !self.judged.insert(head) {
                continue;
            }
            let answer =
                self.world.fake.inspect(&self.world.fake_env.limits, name, &raw::Read::Statuses { commit: head });
            let judged = matches!(&answer, Ok(raw::Answer::Statuses(statuses)) if statuses.iter().any(|status| status.context.as_ref() == b"build" && status.state != raw::Check::Pending));
            if judged {
                continue;
            }
            let state = if self.failing_head(&branch) {
                self.failed.push(head);
                raw::Check::Failed
            } else {
                raw::Check::Passed
            };
            // A status written as the worker alone sends no fake Actions delivery: hint the commit and the branch.
            let write = raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state,
                description: Box::new([]),
                link: Box::new([]),
            };
            assert_eq!(
                self.world.external_at(name, 1, raw::Op::Write(write)),
                raw::Answer::Done,
                "the status of {head}"
            );
            for change in
                [skein_forge::api::Change::Commit(translate::commit(head)), skein_forge::api::Change::Branch(branch)]
            {
                let hint = skein_forge::api::Hint { repository, change, key: None };
                self.world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
            }
            passed = true;
        }
        passed
    }
}
