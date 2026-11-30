//! Join the row's attention from memory (temper/docs/design/client/forge/parts.md, 4).
use super::{Core, List, Map, Memory, Queue, Set, TaskLine, Wall, d, encode, forge, tasks};
use crate::changes_from;
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain_forge_change as change;

#[cfg(test)]
mod chat_tests;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ChangeFact {
    Held { since: Wall, cause: change::Cause },
    Repairing { since: Wall, why: change::Repair },
}

fn fact(row: &change::Change) -> Option<ChangeFact> {
    match &row.state {
        change::State::Held { hold, .. } => Some(ChangeFact::Held { since: hold.since, cause: hold.cause }),
        change::State::Repairing { why, .. } => {
            if let change::Repair::TemperDir { .. } = why {
                None // The change panel calls this gating.
            } else {
                Some(ChangeFact::Repairing { since: row.since, why: *why })
            }
        }
        change::State::Taking { .. }
        | change::State::Producing { .. }
        | change::State::Opening { .. }
        | change::State::Recreating { .. }
        | change::State::Reopening { .. }
        | change::State::Checking { .. }
        | change::State::Gating { .. }
        | change::State::Ready { .. }
        | change::State::Preparing { .. }
        | change::State::CancellingGates { .. }
        | change::State::Queued { .. }
        | change::State::First { .. }
        | change::State::Updating { .. }
        | change::State::WaitingProducer { .. }
        | change::State::Resolving { .. }
        | change::State::WaitingCopy { .. }
        | change::State::Landing { .. }
        | change::State::Landed { .. }
        | change::State::NoChange { .. }
        | change::State::Ended
        | change::State::Red { .. }
        | change::State::Cleared { .. }
        | change::State::Uncleared { .. }
        | change::State::Judging { .. } => None,
    }
}

#[derive(Clone, Copy)]
enum Hold {
    Task(tasks::Hold),
    Forge(change::Cause),
}

struct Joined {
    held: Option<((Wall, u64), Hold)>,
    repairing: Option<((Wall, u64), change::Repair)>,
}

impl Joined {
    fn new() -> Self {
        Self { held: None, repairing: None }
    }

    fn held(&mut self, since: Wall, task: u64, hold: Hold) {
        let key = (since, task);
        match self.held {
            Some((old, _)) if old <= key => {}
            Some(_) | None => self.held = Some((key, hold)),
        }
    }

    /// Whether the forge hold stands for this task's own hold.
    fn change(&mut self, task: u64, fact: Option<ChangeFact>) -> bool {
        match fact {
            Some(ChangeFact::Held { since, cause }) => {
                self.held(since, task, Hold::Forge(cause));
                true
            }
            Some(ChangeFact::Repairing { since, why }) => {
                let key = (since, task);
                match self.repairing {
                    Some((old, _)) if old <= key => {}
                    Some(_) | None => self.repairing = Some((key, why)),
                }
                false
            }
            None => false,
        }
    }

    fn attention(self, failed: Option<w::AttentionFailed>, reds: u32) -> Option<w::Attention> {
        match self.held {
            Some(((since, task), Hold::Task(reason))) => return encode::held(task, since, reason),
            Some(((since, _), Hold::Forge(cause))) => {
                return Some(w::Attention::ForgeHeld(w::AttentionForgeHeld {
                    since: since.as_nanos(),
                    hold: encode::panel_hold(Some(cause)).expect("a forge hold has its panel cause"),
                }));
            }
            None => {}
        }
        if let Some(failed) = failed {
            return Some(w::Attention::Failed(failed));
        }
        if let Some((_, why)) = self.repairing {
            return Some(w::Attention::Repairing(w::AttentionRepairing { why: encode::reason_to_record(&why) }));
        }
        (reds != 0).then_some(w::Attention::Reds(w::AttentionReds { owed: reds }))
    }
}

enum Retained {
    Goal,
    Milestone,
}

fn project(forge: &forge::Domain, row: &forge::ChangeRow) -> Option<u32> {
    Some(forge.repository(row.repository)?.project)
}

fn change_in(forge: &forge::Domain, task: u64, within: u32) -> Option<&forge::ChangeRow> {
    let row = forge.change(task)?;
    if project(forge, row) == Some(within) { Some(row) } else { None }
}

fn join(core: &Core, forge: &forge::Domain, row: &TaskLine, retained: Option<Retained>, depth: u32) -> Joined {
    let mut joined = Joined::new();
    let root = row.chip.number;
    let within = row.project;
    let mut pending = Queue::uncapped();
    pending.push(root);
    // One pass per possible level of the admitted task tree, including the root.
    for _ in 0..=depth {
        if pending.is_empty() {
            break;
        }
        for _ in 0..pending.len() {
            let task = pending.pop().expect("one pending task at this depth");
            let live = core.tasks.task(task);
            if let Some(live) = live
                && live.project != within
            {
                continue;
            }
            if task != root && live.is_none() && retained.is_none() {
                continue;
            }
            let forge_held = joined.change(task, change_fact(forge, task, within));
            let Some(live) = live else { continue };
            if !forge_held && let tasks::Phase::Held { why, .. } = &live.phase {
                joined.held(live.held_since.unwrap_or(live.phase_since), task, Hold::Task(*why));
            }
            for delegate in &live.delegates {
                pending.push(*delegate);
            }
        }
    }
    // A retained change can name a goal that is no longer in the live tree.
    // It need not fit among the lines displayed by the milestone part.
    if let Some(retained) = retained {
        for (task, change) in forge.changes() {
            if *task == root {
                continue;
            }
            let belongs = match retained {
                Retained::Goal => change.goal == Some(root),
                Retained::Milestone => change.milestone == Some(root),
            };
            if belongs && project(forge, change) == Some(within) && core.tasks.task(*task).is_none() {
                joined.change(*task, fact(&change.change));
            }
        }
    }
    joined
}

fn change_fact(forge: &forge::Domain, task: u64, within: u32) -> Option<ChangeFact> {
    fact(&change_in(forge, task, within)?.change)
}

pub(super) fn failed(line: &TaskLine) -> Option<(Wall, u64)> {
    if let Some(d::Ending::Failed(_)) = &line.chip.details.ending {
        Some((line.ended_at?, line.chip.number))
    } else {
        None
    }
}

pub(super) fn goal(core: &Core, forge: &forge::Domain, row: &TaskLine, depth: u32) -> Option<w::Attention> {
    let joined = join(core, forge, row, Some(Retained::Goal), depth);
    let failed =
        if let Some((at, _)) = failed(row) { Some(w::AttentionFailed { at: Some(at.as_nanos()) }) } else { None };
    joined.attention(failed, forge.goal_reds_owed(row.project, row.chip.number))
}

#[expect(clippy::manual_map, reason = "step code matches the optional oldest failure without closures")]
pub(super) fn milestone(
    core: &Core,
    forge: &forge::Domain,
    row: &TaskLine,
    oldest_failed: Option<(Wall, u64)>,
    totals: &forge::MilestoneTotals,
    depth: u32,
) -> Option<w::Attention> {
    let failed = if totals.failed != 0 {
        let at = match oldest_failed {
            Some((at, _)) => Some(at.as_nanos()),
            None => None,
        };
        Some(w::AttentionFailed { at })
    } else {
        None
    };
    join(core, forge, row, Some(Retained::Milestone), depth).attention(failed, totals.reds)
}

pub(super) fn change(core: &Core, forge: &forge::Domain, row: &TaskLine, depth: u32) -> Option<w::Attention> {
    join(core, forge, row, None, depth).attention(None, 0)
}

/// The last saved forge input, for marking transitions even out of attention.
/// Never read by the join; the change row is the authority.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Saved {
    fact: ChangeFact,
    project: u32,
    goal: Option<u64>,
    milestone: Option<u64>,
    chat: Option<u64>,
}

#[derive(Hash, Debug)]
pub(super) struct Marks {
    saved: Map<u64, Saved>,
}

impl Marks {
    pub(super) fn new() -> Self {
        Self { saved: Map::uncapped() }
    }
}

fn saved(core: &Core, forge: &forge::Domain, task: u64, change: &change::Change) -> Option<Saved> {
    let fact = fact(change)?;
    let row = forge.change(task)?;
    let project = project(forge, row)?;
    let chat = changes_from::live_chat(core, project, task);
    Some(Saved { fact, project, goal: row.goal, milestone: row.milestone, chat })
}

pub fn restored(memory: &mut Memory, core: &Core, forge: &forge::Domain) {
    let mut marks = Marks::new();
    for (task, row) in forge.changes() {
        if let Some(kept) = saved(core, forge, *task, &row.change) {
            marks.saved.insert(*task, kept).expect("retained change attention");
        }
    }
    memory.attention = marks;
}

#[must_use]
pub fn change_saved(
    memory: &mut Memory,
    core: &Core,
    forge: &forge::Domain,
    depth: u32,
    hot: &forge::ChangeHot,
) -> Option<List<u64>> {
    let next = saved(core, forge, hot.task, &hot.change);
    changed(&mut memory.attention, core, depth, hot.task, next)
}

#[must_use]
pub fn change_erased(memory: &mut Memory, core: &Core, depth: u32, task: u64) -> Option<List<u64>> {
    changed(&mut memory.attention, core, depth, task, None)
}

fn changed(marks: &mut Marks, core: &Core, depth: u32, task: u64, mut next: Option<Saved>) -> Option<List<u64>> {
    let old = marks.saved.get(&task).copied();
    // Jig can drop the task before the forge finishes saving the step's progress.
    if let Some(next) = &mut next
        && let Some(old) = old
        && next.project == old.project
        && core.tasks.task(task).is_none()
    {
        next.chat = old.chat;
    }
    if old == next {
        return None;
    }
    match next {
        Some(saved) => {
            marks.saved.insert(task, saved).expect("one mark input per retained change");
        }
        None => {
            marks.saved.remove(&task);
        }
    }
    // The change, its old and new provenance, and its live ancestors.
    let capacity = depth.checked_mul(2).expect("bounded depths").checked_add(7).expect("bounded change lineage");
    let mut names = Set::with_capacity(capacity);
    names.insert(task).expect("change mark");
    for saved in [old, next].into_iter().flatten() {
        for number in [saved.goal, saved.milestone, saved.chat].into_iter().flatten() {
            names.insert(number).expect("change's piece mark");
        }
        let mut number = task;
        for _ in 0..depth {
            let Some(live) = core.tasks.task(number) else { break };
            if live.project != saved.project {
                break;
            }
            let tasks::Party::Task(parent) = live.requester else { break };
            names.insert(parent).expect("change ancestor mark");
            number = parent;
        }
    }
    let mut marked = List::with_capacity(names.len());
    for number in &names {
        marked.push(*number).expect("each distinct mark");
    }
    Some(marked)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EARLIER: Wall = Wall::from_nanos(101);
    const LATER: Wall = Wall::from_nanos(102);
    const LOWER: u64 = 21;
    const HIGHER: u64 = 22;
    const GATE: u64 = 31;
    const OWED: u32 = 2; // Two distinct findings name the piece.

    #[test]
    fn holds_choose_wall_then_task_across_both_kinds() {
        for (jig_task, jig_wall, forge_task, forge_wall) in
            [(LOWER, LATER, HIGHER, EARLIER), (HIGHER, EARLIER, LOWER, EARLIER)]
        {
            let mut joined = Joined::new();
            joined.held(jig_wall, jig_task, Hold::Task(tasks::Hold::EffectFailed));
            joined.change(forge_task, Some(ChangeFact::Held { since: forge_wall, cause: change::Cause::Repairs }));
            assert_eq!(
                joined.attention(None, 0),
                Some(w::Attention::ForgeHeld(w::AttentionForgeHeld {
                    since: EARLIER.as_nanos(),
                    hold: w::Hold::Repairs,
                }))
            );
        }
    }

    #[test]
    fn gate_repair_outranks_reds_without_counting_as_failure() {
        let mut joined = Joined::new();
        joined.change(LOWER, Some(ChangeFact::Repairing { since: EARLIER, why: change::Repair::Gate(GATE) }));
        assert_eq!(
            joined.attention(None, OWED),
            Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Gate(w::GateReason { gate: GATE }) }))
        );
    }
}
