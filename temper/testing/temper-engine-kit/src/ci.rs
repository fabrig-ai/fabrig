//! The scripted CI: each new branch head of the home repository with no `build` verdict passes, unless a test
//! asked for the heads of a task's branch to fail first, or to stay queued for a runner.
use crate::D;
use jig_domain_core::documents::Document;
use jig_domain_core::reads::{Answer, EndedValue, Read};
use skein_fake_forge_domain::api as raw;
use skein_forge::api;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_forge_world::{self as forge_world, translate};

impl D {
    /// The next `heads` heads on the task's branch get a failed `build`; later heads pass. A change's branch is its
    /// row's, a goal's the branch it holds.
    pub fn ci_fails(&mut self, task: u64, heads: u32) {
        self.failing.push((task, heads));
    }

    /// The next head on the task's branch is queued: its `build` waits for a runner no runner serves, so the head has
    /// no verdict until a test gives one (`ci_green`). The change holds once it has waited past its bound for one.
    pub fn ci_queued(&mut self, task: u64) {
        self.queued.push(task);
    }

    /// The task's branch head passes its `build`, as a runner reports it late: a change held for a red or a stalled
    /// head goes on.
    pub fn ci_green(&mut self, task: u64) {
        let branch = self.branch_of(task).expect("the task has a branch");
        let head = self.world.fake.branch(b"org/repo", &branch).expect("the task's branch has a head");
        self.judged.insert(head);
        self.world
            .scripted_forge_reads
            .retain(|(read, _)| !matches!(read, api::Read::Checks { commit } if *commit == translate::commit(head)));
        self.write_verdict(b"org/repo", forge_world::REPO, branch, head, raw::Check::Passed);
    }

    /// The directing words of the change's latest repair task, as its page shows them: they name the check that
    /// failed and what the red follows. None when the change has asked for no repair.
    pub fn repair_words(&mut self, change: u64) -> Option<Box<[u8]>> {
        for task in self.children(change).into_iter().rev() {
            let words = match self.world.party_read(Read::Task { task }) {
                Answer::Document(document) => match *document {
                    Document::Task(page) => page.words.bytes,
                    _ => continue,
                },
                Answer::Ended(ended) => match ended.value {
                    EndedValue::Task { document, .. } => document.words.bytes,
                    _ => continue,
                },
                _ => continue,
            };
            if words.starts_with(b"Repair") {
                return Some(words);
            }
        }
        None
    }

    /// The heads the kit failed, in order.
    #[must_use]
    pub fn failed_ci(&self) -> &[u64] {
        &self.failed
    }

    /// The branch a task's heads go to: a change's own, or the branch a goal holds.
    #[must_use]
    pub fn branch_of(&self, task: u64) -> Option<Box<[u8]>> {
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

    /// Whether the head about to be judged on `branch` is one a test asked to queue; counts it off.
    fn queued_head(&mut self, branch: &[u8]) -> bool {
        let at = (0..self.queued.len()).find(|at| self.branch_of(self.queued[*at]).as_deref() == Some(branch));
        at.is_some_and(|at| {
            self.queued.remove(at);
            true
        })
    }

    /// The reads of a head whose `build` is pending on a job that waits for a runner.
    fn script_queued(&mut self, head: u64) {
        let head = translate::commit(head);
        let attempt = api::JobAttempt { head, run: 7, job: 41, attempt: 1 };
        let at = self.world.env.now;
        let checks = Box::new([api::Status {
            at,
            context: b"build".as_slice().into(),
            check: api::Check::Pending,
            description: Box::new([]),
            url: Box::new([]),
            job: Some(attempt),
        }]);
        let job = api::RunJob {
            id: 41,
            name: b"build".as_slice().into(),
            attempt: 1,
            state: api::RunState::Waiting,
            conclusion: None,
            steps: 0,
            step: None,
        };
        let run = api::Run {
            id: 7,
            number: 7,
            workflow: b"ci".as_slice().into(),
            commit: head,
            event: api::Event::Other,
            actor: 1,
            state: api::RunState::Waiting,
            conclusion: None,
            url: Box::new([]),
            created: at,
            jobs: Box::new([job]),
        };
        let state = api::Answer::JobState {
            attempt,
            state: api::JobState::Waiting,
            labels: Box::new([]),
            step: None,
            cut: false,
        };
        let reads = &mut self.world.scripted_forge_reads;
        reads.push((api::Read::Checks { commit: head }, Ok(api::Answer::Checks(checks))));
        reads.push((api::Read::Run { run: 7 }, Ok(api::Answer::Run(run))));
        reads.push((api::Read::JobState { attempt }, Ok(state)));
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
            if self.queued_head(&branch) {
                self.script_queued(head);
                self.hint(repository, head, branch);
                passed = true;
                continue;
            }
            let state = if self.failing_head(&branch) {
                self.failed.push(head);
                raw::Check::Failed
            } else {
                raw::Check::Passed
            };
            self.write_verdict(name, repository, branch, head, state);
            passed = true;
        }
        passed
    }

    /// Write the `build` verdict of a head, and hint its commit and its branch as the forge's delivery would.
    fn write_verdict(
        &mut self,
        name: &[u8],
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        head: u64,
        state: raw::Check,
    ) {
        // A status written as the worker alone sends no fake Actions delivery: hint the commit and the branch.
        let write = raw::Write::Status {
            commit: head,
            context: b"build".as_slice().into(),
            state,
            description: Box::new([]),
            link: Box::new([]),
        };
        assert_eq!(self.world.external_at(name, 1, raw::Op::Write(write)), raw::Answer::Done, "the status of {head}");
        self.hint(repository, head, branch);
    }

    fn hint(&mut self, repository: skein_forge::api::Repository, head: u64, branch: Box<[u8]>) {
        for change in
            [skein_forge::api::Change::Commit(translate::commit(head)), skein_forge::api::Change::Branch(branch)]
        {
            let hint = skein_forge::api::Hint { repository, change, key: None };
            self.world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
        }
    }
}
