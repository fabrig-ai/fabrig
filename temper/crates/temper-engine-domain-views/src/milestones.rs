//! A milestone's totals (temper/docs/design/domain/milestones.md, 7 and 8).
use jig_domain_contract::parts::TaskFacts;
use jig_domain_core_vocabulary::tasks;
use skein_lib::Wall;
use temper_engine_domain_forge::{self as forge, MilestoneTotals};

#[must_use]
pub fn read(
    forge: &forge::Domain,
    project: u32,
    task: u64,
    ended_at: Option<Wall>,
    facts: &TaskFacts,
) -> Option<MilestoneTotals> {
    if facts.task != task || !tasks::gathering::executor(facts.executor) {
        return None;
    }
    let row = forge.milestone(task);
    let reds = forge.reds_owed(project, task);
    if let Some(row) = row {
        if row.project != project {
            return None;
        }
        if let Some(end) = &row.ended {
            return Some(MilestoneTotals {
                task,
                done: end.done,
                failed: end.failed,
                closed: end.closed,
                live: 0,
                ended: Some(end.at),
                last_landing: row.last_landing.clone(),
                spent: end.spent,
                reds,
            });
        }
    }
    Some(MilestoneTotals {
        task,
        done: facts.ended.done,
        failed: facts.ended.failed,
        closed: facts.ended.cancelled?,
        live: facts.live_delegates,
        ended: ended_at,
        last_landing: match row {
            Some(row) => row.last_landing.clone(),
            None => None,
        },
        spent: facts.spent,
        reds,
    })
}
