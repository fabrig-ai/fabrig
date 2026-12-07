//! Facts gathered for a copy's work (temper/docs/design/domain/copies/following.md, 7).
use super::{Copies, Task, forge, need_task, roots, started, unlanded_change};
use crate::task_lineage::task_document;
use alloc::boxed::Box;
use jig_domain_core::reads::{Answer, ApplicationFacts};
use jig_domain_core_vocabulary::{reads::NeedFacts, tasks};
use skein_lib::{List, Map, Queue};

/// The work facts for one admitted copy read. The root issues the reads and routes their answers.
#[derive(Debug, Hash)]
pub struct Gathering {
    project: u32,
    own: bool,
    after: Option<u64>,
    tasks: Map<u64, Task>,
    needs: Box<[NeedFacts]>,
    // Roots come from bounded offer history and exits; goal and attention
    // lookups share a flight and are deduplicated against these roots.
    wanted: Queue<Wanted>,
    seen: Map<u64, ()>,
    /// A complete live subtree lets us ignore unrelated project attention.
    members: Map<u64, ()>,
    members_cut: bool,
}

/// A task to read, carrying whether to gather descendants from it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Wanted {
    task: u64,
    root: bool,
}

impl Wanted {
    #[must_use]
    pub const fn task(self) -> u64 {
        self.task
    }
}

impl Gathering {
    #[must_use]
    pub fn new(record: &forge::CopyRecord, project: u32, own: bool) -> Self {
        Self {
            project,
            own,
            after: unlanded_change(record),
            tasks: Map::uncapped(),
            needs: Box::new([]),
            wanted: Queue::uncapped(),
            seen: Map::uncapped(),
            members: Map::uncapped(),
            members_cut: !record.milestones.is_empty(),
        }
    }

    #[must_use]
    pub const fn project(&self) -> u32 {
        self.project
    }

    #[must_use]
    pub const fn own(&self) -> bool {
        self.own
    }

    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// Take the next task to read.
    pub fn pop(&mut self) -> Option<Wanted> {
        self.wanted.pop()
    }

    /// Queue the roots and milestones. Return whether this copy has any to gather.
    #[must_use]
    pub fn seed_roots(&mut self, record: &forge::CopyRecord) -> bool {
        let roots = roots(record);
        if roots.is_empty() && record.milestones.is_empty() {
            return false;
        }
        for &task in &roots {
            self.members.insert(task, ()).expect("one member per started root");
            if self.seen.get(&task).is_some() {
                continue;
            }
            self.want(task, true);
        }
        for start in &record.milestones {
            self.want(start.milestone, false);
        }
        true
    }

    fn want(&mut self, task: u64, root: bool) {
        if self.seen.get(&task).is_none() {
            self.seen.insert(task, ()).expect("one entry per named task");
            self.wanted.push(Wanted { task, root });
        }
    }

    fn may_belong(&self, task: u64) -> bool {
        self.members_cut || self.members.get(&task).is_some()
    }

    fn lineage(&mut self, forge: &forge::Domain, task: u64) {
        if self.may_belong(task) && forge.task_context(task).is_none() {
            self.want(task, false);
        }
    }

    /// Queue missing lineage for reds, changes into the landing branch, and the reader's answers.
    pub fn related(&mut self, forge: &forge::Domain, holder: u64, party: u64) {
        for (_, red) in forge.open_reds() {
            self.lineage(forge, red.goal);
        }
        for (task, change) in forge.changes() {
            if change.ending.is_none()
                && let Some(repository) = forge.repository(change.repository)
                && repository.project == self.project
                && change.base == repository.landing
            {
                self.lineage(forge, *task);
            }
        }
        if self.own {
            for &row in &forge.chat_judgements(self.project, party, holder) {
                if let Some(answer) = &row.answered {
                    self.lineage(forge, answer.asker);
                }
            }
        }
    }

    /// Keep project needs that may belong to the work and queue their missing lineage.
    pub fn attention(&mut self, forge: &forge::Domain, holder: u64, needs: Box<[NeedFacts]>) {
        let mut kept = List::uncapped();
        for need in needs {
            let Some(task) = need_task(forge, holder, &need) else { continue };
            if self.may_belong(task) {
                self.lineage(forge, task);
                kept.push(need).expect("subset of the project needs");
            }
        }
        self.needs = kept.into_boxed();
    }

    /// Drop the subtree index once it has served the attention and lineage selection.
    pub fn forget_members(&mut self) {
        self.members = Map::uncapped();
    }

    /// Keep the linked change's facts without reading it again as a work root.
    pub fn keep_change(
        &mut self,
        forge: &forge::Domain,
        holder: u64,
        task: u64,
        answer: &Answer,
        facts: Option<Box<ApplicationFacts>>,
    ) {
        let root = if let Some(record) = forge.copy(holder) { record.started(task) } else { false };
        self.seen.insert(task, ()).expect("first read of the linked change");
        self.keep(forge, Wanted { task, root }, answer, facts);
    }

    /// Keep the visible facts of a task and queue any goals it delegates that are not waiting on the change.
    pub fn keep(
        &mut self,
        forge: &forge::Domain,
        wanted: Wanted,
        answer: &Answer,
        facts: Option<Box<ApplicationFacts>>,
    ) {
        let Some(facts) = facts else {
            self.members_cut |= wanted.root;
            return;
        };
        let ApplicationFacts::Task(facts) = *facts else { unreachable!("task read supplement") };
        let Some(row) = task_document(answer) else {
            self.members_cut |= wanted.root;
            return;
        };
        if row.project != self.project {
            return;
        }
        if wanted.root {
            for child in &facts.descendants {
                self.members.insert(child.task, ()).expect("live subtree of a started root");
            }
        }
        if wanted.root
            && tasks::gathering::executor(facts.executor)
            && let Some(after) = self.after
            && !facts.pending.contains(&after)
        {
            for goal in &facts.delegates {
                self.want(goal.number, false);
            }
        }
        self.tasks
            .insert(wanted.task, Task::from_answer(row, *facts, forge.task_context(wanted.task)))
            .expect("one fact row per admitted task");
    }

    /// Compose the live and retained work from the gathered facts.
    #[must_use]
    pub fn started(
        &self,
        forge: &forge::Domain,
        depth: u32,
        record: &forge::CopyRecord,
        party: u64,
    ) -> Box<[forge::CopyStartedView]> {
        let copies = Copies { forge, depth, tasks: &self.tasks, needs: &self.needs, own: self.own };
        started(&copies, record, self.project, party)
    }
}
