//! A need's live provenance (temper/docs/design/client/forge/parts.md, 3–4).
use jig_domain_core::{
    Core, Limits,
    documents::{TaskLine, chip_title},
};
use jig_domain_tasks::{self as tasks, TaskRecord};
use temper_client_protocol_wire::v1::{ChangeFrom, NeedPart};

pub(super) fn of(core: &Core, limits: &Limits, line: &TaskLine) -> Option<NeedPart> {
    let mut child = live(core, line.project, line.chip.number)?;
    let text_bytes = limits.documents.text_bytes.min(256);
    let mut requester = None;
    let mut lineage = None;
    for step in 0..limits.tasks.depth {
        let tasks::Party::Task(parent) = child.requester else { break };
        let Some(parent) = live(core, line.project, parent) else { break };
        if step == 0 {
            requester = Some(named(parent, text_bytes));
        }
        // Walking toward the root, the last milestone seen is the first root-first.
        if tasks::gathering::executor(parent.executor) {
            lineage = Some((parent, child));
        }
        child = parent;
    }
    let (milestone, goal) = match lineage {
        Some((milestone, goal)) => (Some(named(milestone, text_bytes)), Some(named(goal, text_bytes))),
        None => (None, None),
    };
    Some(NeedPart { requester, milestone, goal })
}

fn live(core: &Core, project: u32, task: u64) -> Option<&TaskRecord> {
    let row = core.tasks.task(task)?;
    if row.project != project {
        return None;
    }
    match row.phase {
        tasks::Phase::Ended(_) => None,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
            Some(row)
        }
    }
}

fn named(row: &TaskRecord, text_bytes: u32) -> ChangeFrom {
    ChangeFrom { task: row.number, title: chip_title(row, text_bytes).bytes }
}
