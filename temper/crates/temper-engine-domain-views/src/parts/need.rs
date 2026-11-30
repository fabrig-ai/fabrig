//! A need's live provenance (temper/docs/design/client/forge/parts.md, 3–4).
use crate::task_lineage::{Lineage, live, requester};
use jig_domain_core::{
    Core, Limits,
    documents::{TaskLine, chip_title},
};
use jig_domain_tasks::{self as tasks, TaskRecord};
use temper_client_protocol_wire::v1::{ChangeFrom, NeedPart};

pub(super) fn of(core: &Core, limits: &Limits, line: &TaskLine) -> Option<NeedPart> {
    let mut child = live(core, line.chip.number)?;
    if child.project != line.project {
        return None;
    }
    let text_bytes = limits.documents.text_bytes.min(256);
    let mut requested_by = None;
    let mut lineage = Lineage::new(child.number);
    for step in 0..limits.tasks.depth {
        let Some(parent) = requester(child) else { break };
        let Some(parent) = live(core, parent) else { break };
        if parent.project != line.project {
            break;
        }
        if step == 0 {
            requested_by = Some(named(parent, text_bytes));
        }
        lineage.visit(parent.number, tasks::gathering::executor(parent.executor));
        child = parent;
    }
    let (milestone, goal) = match lineage.milestone {
        Some((milestone, goal)) => {
            (Some(named(live(core, milestone)?, text_bytes)), Some(named(live(core, goal)?, text_bytes)))
        }
        None => (None, None),
    };
    Some(NeedPart { requester: requested_by, milestone, goal })
}

fn named(row: &TaskRecord, text_bytes: u32) -> ChangeFrom {
    ChangeFrom { task: row.number, title: chip_title(row, text_bytes).bytes }
}
