//! Join the forge's copy sweep to jig's parked holders (temper/docs/design/domain/copies/README.md, 5).
use super::{Decision, Domain, Env, Limits, Record, Write, holds, save, tasks};
use alloc::boxed::Box;
use skein_lib::{Duration, Wall, bytes};

pub(crate) fn sweep(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    while let Some(task) = domain.forge.copy_idle_candidate(env.wall) {
        if domain.forge.copy(task).is_none() {
            continue;
        }
        let Some(row) = domain.tasks().task(task) else { continue };
        let Some(since) = idle_since(row) else { continue };
        let (seconds, _) = domain.forge.copy_bounds(row.project);
        let age = env.wall.as_nanos().saturating_sub(since.as_nanos());
        if age >= Duration::from_secs(u64::from(seconds)).as_nanos() {
            ask(domain, env, decision, task, since);
            // Each ask can write history, a notice and its copy row. Keep at most one in this decision.
            break;
        }
    }
}

fn idle_since(row: &tasks::TaskRecord) -> Option<Wall> {
    if row.phase != tasks::Phase::Active(tasks::Active::Idle)
        || row.placed.is_some()
        || row.open_attempt.is_some()
        || !row.inbox.is_empty()
        || !row.unrecorded.is_empty()
    {
        return None;
    }
    // Both clocks are durable. Jig stamps the return to Idle on release, even if no words follow.
    Some(row.phase_since.max(row.last_activity))
}

fn ask(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, since: Wall) {
    let second = since.utc_second();
    let words = bytes::concat(&[
        b"Idle since ",
        second.get(..16).expect("UTC time to the minute"),
        b"Z: release it to keep it, or cancel it to close it.",
    ]);
    let source = holds::source(domain, None, words);
    holds::apply_from(domain, env, decision, task, tasks::Hold::Waited, &source);
    let Some(row) = domain.tasks().task(task) else { return };
    let tasks::Phase::Held { why: tasks::Hold::Waited, source: Some(held), .. } = &row.phase else { return };
    if held.as_ref() == &source
        && let Some(record) = domain.forge.keep_copy_ask(task, row.revisions.hold)
    {
        save(decision, &env.limits, Write::Save(Record::Forge { row: Box::new(record) }));
    }
}
