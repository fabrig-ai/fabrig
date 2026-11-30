//! Task facts joined onto `decided` (temper/docs/design/client/forge/records.md, 6).
use crate::task_lineage::{Lineage, live, requester};
use alloc::boxed::Box;
use jig_domain_core::{Core, Limits, documents::chip_title};
use jig_domain_tasks::{self as tasks, TaskRecord};
use skein_lib::{Lru, Queue};
use temper_engine_domain_forge as forge;

const KEPT: u32 = 4096;

/// Only the words and links needed from an ended row, never the full archive record.
#[derive(Hash, Debug)]
struct Archived {
    project: u32,
    title: forge::ChangeFrom,
    parent: Option<u64>,
    milestone: bool,
    ended: forge::DecidedEnd,
}

impl Archived {
    fn of(limits: &Limits, row: &TaskRecord) -> Option<Self> {
        Some(Self {
            project: row.project,
            title: named(limits, row),
            parent: requester(row),
            milestone: tasks::gathering::executor(row.executor),
            ended: ending(row)?,
        })
    }
}

/// Memory-only archive facts, including misses, by task number.
#[derive(Hash, Debug)]
pub struct Memory {
    rows: Lru<u64, Option<Archived>>,
}

impl Memory {
    #[must_use]
    #[expect(clippy::new_without_default, reason = "step code uses an explicit constructor")]
    pub fn new() -> Self {
        Self { rows: Lru::with_capacity(KEPT) }
    }

    pub fn loaded(&mut self, limits: &Limits, task: u64, row: Option<&TaskRecord>) {
        let entry = match row {
            Some(row) if row.number == task => Archived::of(limits, row),
            Some(_) | None => None,
        };
        // A save of the ended row may have supplied the facts while the load was in flight.
        if entry.is_some() || self.rows.get(task).is_none() {
            drop(self.rows.insert(task, entry));
        }
    }

    /// Reuse an immutable title only after a party read has admitted the ended task.
    pub fn authorized_title(&mut self, project: u32, task: u64) -> Option<Box<[u8]>> {
        let row = self.rows.get(task)?.as_ref()?;
        if row.project == project { Some(row.title.title.clone()) } else { None }
    }

    fn archived(&mut self, task: u64, reads: &mut Queue<u64>) -> Option<&Archived> {
        match self.rows.get(task) {
            Some(entry) => entry.as_ref(),
            None => {
                reads.push(task);
                None
            }
        }
    }
}

fn named(limits: &Limits, row: &TaskRecord) -> forge::ChangeFrom {
    forge::ChangeFrom { task: row.number, title: chip_title(row, limits.documents.text_bytes.min(256)).bytes }
}

fn ending(row: &TaskRecord) -> Option<forge::DecidedEnd> {
    let tasks::Phase::Ended(ending) = &row.phase else { return None };
    let done = match ending {
        tasks::Ending::Done(_) => true,
        tasks::Ending::Failed { .. } | tasks::Ending::Cancelled { .. } => false,
    };
    Some(forge::DecidedEnd { at: row.ended_at?, done })
}

fn facts(
    memory: &mut Memory,
    core: &Core,
    limits: &Limits,
    project: u32,
    task: u64,
    reads: &mut Queue<u64>,
) -> Option<forge::DecidedTask> {
    let (title, mut parent, ended) = if let Some(row) = live(core, task) {
        if row.project != project {
            return None;
        }
        (named(limits, row).title, requester(row), None)
    } else {
        let row = memory.archived(task, reads)?;
        if row.project != project {
            return None;
        }
        (row.title.title.clone(), row.parent, Some(row.ended))
    };
    let mut lineage = Lineage::new(task);
    for _ in 0..limits.tasks.depth {
        let Some(number) = parent else { break };
        if let Some(row) = live(core, number) {
            if row.project != project {
                break;
            }
            lineage.visit(number, tasks::gathering::executor(row.executor));
            parent = requester(row);
        } else {
            let row = memory.archived(number, reads)?;
            if row.project != project {
                break;
            }
            lineage.visit(number, row.milestone);
            parent = row.parent;
        }
    }
    let milestone = match lineage.milestone {
        Some((number, _)) => Some(match live(core, number) {
            Some(row) => named(limits, row),
            None => memory.archived(number, reads)?.title.clone(),
        }),
        None => None,
    };
    Some(forge::DecidedTask { title, milestone, ended })
}

/// Fill each row from the same snapshot, returning missing ended row reads in document order.
#[must_use]
pub fn fill(memory: &mut Memory, core: &Core, limits: &Limits, view: &mut forge::DecisionsView) -> Queue<u64> {
    let mut reads = Queue::uncapped();
    for row in &mut view.rows {
        row.facts = facts(memory, core, limits, view.project, row.task, &mut reads);
    }
    reads
}
