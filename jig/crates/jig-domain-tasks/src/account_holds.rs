//! Account-sourced task hold notices (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::domain::{Domain, Task};
use crate::{Hold, HoldSource, Phase, Request, TaskRecord, Was};
use alloc::boxed::Box;
use jig_domain_contract::resources::{Ask, HoldFence, TaskHold, TaskHoldRefusal};
use skein_lib::{List, Queue};

impl Domain {
    /// Judge a connector's fence before taking a task hold.
    pub fn fence_hold(&self, task: u64, fence: HoldFence) -> Result<(), TaskHoldRefusal> {
        let Some(row) = self.task(task) else { return Err(TaskHoldRefusal::Closed) };
        if row.placed.is_some() {
            return Err(TaskHoldRefusal::Placed);
        }
        let standing = match row.phase {
            Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => {
                return Err(TaskHoldRefusal::Closed);
            }
            Phase::Held { .. } => HoldFence::Revision(row.revisions.hold),
            Phase::Waiting | Phase::Active(_) => HoldFence::Unheld,
        };
        if fence == standing { Ok(()) } else { Err(TaskHoldRefusal::Stale) }
    }

    /// Account holds standing at restoration, ordered by task number.
    #[must_use]
    pub fn restored_account_holds(&self, connector: u16) -> Box<[Ask]> {
        let mut holds = List::with_capacity(self.names.len());
        for (_, id) in &self.names {
            let row = &self.tasks.get(*id).expect("name indexes live task").record;
            if let Some((owner, entry, why, words)) = account_hold(row)
                && owner == connector
            {
                let held = TaskHold { why, entry, words: words.into() };
                holds.push(notice(row, Some(held))).expect("one account hold per live task");
            }
        }
        holds.into_boxed()
    }
}

fn account_hold(row: &TaskRecord) -> Option<(u16, Option<u64>, Hold, &[u8])> {
    if let Phase::Held { why, source: Some(source), .. } = &row.phase
        && let HoldSource::Account { connector, entry, words } = source.as_ref()
    {
        return Some((*connector, *entry, *why, words));
    }
    None
}

fn notice(row: &TaskRecord, held: Option<TaskHold>) -> Ask {
    Ask::TaskHold { task: row.number, project: row.project, revision: row.revisions.hold, held }
}

pub(crate) fn changed(task: &Task, out: &mut Queue<Request>) {
    let row = &task.record;
    let after = account_hold(row);
    if let Some(previous) = task.published.as_deref()
        && let Some((connector, entry, _, _)) = account_hold(previous)
    {
        if let Some((owner, next_entry, _, _)) = after
            && (owner, next_entry) == (connector, entry)
        {
            if previous.revisions.hold == row.revisions.hold {
                return;
            }
        } else {
            out.push(Request::TaskHoldNotice { connector, ask: notice(previous, None) });
        }
    }
    if let Some((connector, entry, why, words)) = after {
        let held = TaskHold { why, entry, words: words.into() };
        out.push(Request::TaskHoldNotice { connector, ask: notice(row, Some(held)) });
    }
}
