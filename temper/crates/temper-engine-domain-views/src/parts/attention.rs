//! Join the row's attention from memory (temper/docs/design/client/forge/parts.md, 4).
use super::{List, Map, Memory, Set, TaskFacts, TaskLine, Wall, d, encode, forge, tasks};
use alloc::boxed::Box;
use encode::ChangeFact;
use jig_domain_contract::{
    ops::EscalationHolder,
    parts::{Descendant, EscalationState, HoldDecision, PhaseLine, TaskHold},
};
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain_forge_change as change;

#[cfg(test)]
pub(super) mod chat_tests;
#[cfg(test)]
pub(crate) mod doing_tests;

#[derive(Clone, Copy)]
enum Hold {
    Task(tasks::Hold),
    Forge(change::Cause),
}

enum Repair {
    Change(change::Repair),
    Close(forge::CloseRepair),
    Hold(Hold),
}

struct Joined {
    held: Option<((bool, Wall, u64), Hold)>,
    repairing: Option<((Wall, u64), Repair)>,
}

impl Joined {
    fn new() -> Self {
        Self { held: None, repairing: None }
    }

    fn held(&mut self, since: Wall, task: u64, hold: Hold) {
        // A placed hold alone is paused, not stuck. It cannot mask a stuck hold.
        let placed = match hold {
            Hold::Task(reason) => reason.placed().is_some(),
            Hold::Forge(_) => false,
        };
        let key = (placed, since, task);
        match self.held {
            Some((old, _)) if old <= key => {}
            Some(_) | None => self.held = Some((key, hold)),
        }
    }

    fn repair(&mut self, since: Wall, task: u64, why: Repair) {
        let key = (since, task);
        match self.repairing {
            Some((old, _)) if old <= key => {}
            Some(_) | None => self.repairing = Some((key, why)),
        }
    }

    fn change(&mut self, task: u64, fact: Option<ChangeFact>) {
        match fact {
            Some(ChangeFact::Held { since, cause }) => self.held(since, task, Hold::Forge(cause)),
            Some(ChangeFact::Repairing { since, why }) => self.repair(since, task, Repair::Change(why)),
            None => {}
        }
    }

    fn attention(self, forge: &forge::Domain, failed: Option<w::AttentionFailed>, reds: u32) -> Option<w::Attention> {
        match self.held {
            Some(((_, since, task), Hold::Task(reason))) => {
                return Some(w::Attention::Held(encode::task_hold(task, since, reason)?));
            }
            Some(((_, since, _), Hold::Forge(cause))) => {
                return Some(encode::forge_held(since, cause));
            }
            None => {}
        }
        if let Some(failed) = failed {
            return Some(w::Attention::Failed(failed));
        }
        match self.repairing {
            Some((_, Repair::Change(why))) => return Some(encode::repairing(&why)),
            Some((_, Repair::Close(repair))) => return Some(close_repairing(forge, repair)),
            Some(((since, task), Repair::Hold(Hold::Task(reason)))) => {
                return Some(w::Attention::HeldRepairing(encode::task_hold(task, since, reason)?));
            }
            Some(((since, _), Repair::Hold(Hold::Forge(cause)))) => {
                return Some(w::Attention::ForgeHeldRepairing(encode::forge_hold(since, cause)));
            }
            None => {}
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

pub(super) fn change_in(forge: &forge::Domain, task: u64, within: u32) -> Option<&forge::ChangeRow> {
    let row = forge.change(task)?;
    if project(forge, row) == Some(within) { Some(row) } else { None }
}

fn join(forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts, retained: Option<Retained>) -> Joined {
    let mut joined = Joined::new();
    let root = row.chip.number;
    let within = row.project;
    let closing = closing_repairs(&mut joined, forge, row, facts);
    let mut piece = Set::with_capacity(facts.descendants.len().saturating_add(1));
    piece.insert(root).expect("selected row");
    for child in &facts.descendants {
        piece.insert(child.task).expect("bounded subtree");
    }
    let selected = Descendant { task: root, hold: facts.hold, decision: own_decision(row), live_goal: facts.live_goal };
    join_task(&mut joined, forge, within, selected, &piece, closing.contains(&root));
    for child in &facts.descendants {
        join_task(&mut joined, forge, within, *child, &piece, closing.contains(&child.task));
    }
    // A retained change can name a goal that is no longer in the live tree.
    // It need not fit among the lines displayed by the milestone part.
    if let Some(retained) = retained {
        for (task, change) in forge.changes() {
            if piece.contains(task) {
                continue;
            }
            let belongs = match retained {
                Retained::Goal => change.goal == Some(root),
                Retained::Milestone => change.milestone == Some(root),
            };
            if belongs
                && !closing.contains(task)
                && project(forge, change) == Some(within)
                && forge.procedure_context(*task).is_none()
            {
                joined.change(*task, forge::change_attention(change));
            }
        }
    }
    joined
}

fn join_task(
    joined: &mut Joined,
    forge: &forge::Domain,
    project: u32,
    line: Descendant,
    piece: &Set<u64>,
    close_covered: bool,
) {
    let task = line.task;
    let mut close_refused = false;
    let mut fact = None;
    if let Some(row) = change_in(forge, task, project) {
        if let change::State::Held { hold, .. } = &row.change.state {
            close_refused = hold.cause == change::Cause::CloseRefused;
        }
        if !close_refused || !close_covered {
            fact = forge::change_attention(row);
        }
    }
    let Some(hold) = line.hold else {
        joined.change(task, fact);
        return;
    };
    let same_close = close_refused && hold.why == forge::hold_account::task_hold_kind(change::Cause::CloseRefused);
    let mut since = hold.since;
    let mut reason = Hold::Task(hold.why);
    if let Some(ChangeFact::Held { since: started, cause }) = fact
        && hold.why == forge::hold_account::task_hold_kind(cause)
    {
        since = started;
        reason = Hold::Forge(cause);
    } else {
        joined.change(task, fact);
    }
    if same_close && close_covered {
        return;
    }
    // A close refusal keeps the close-specific projection, or stays held.
    if let Some(goal) = line.live_goal {
        if let Some(blocker) = goal.hold {
            // Its own hold already speaks for a goal blocked inside this piece.
            if goal.task != task && piece.contains(&goal.task) && blocker.why.placed().is_none() {
                return;
            }
        } else if !same_close
            && hold.why.placed().is_none()
            && let Some(HoldDecision::Task(holder)) = line.decision
            && (holder == goal.task || Some(holder) == goal.closer)
        {
            joined.repair(since, task, Repair::Hold(reason));
            return;
        }
    }
    joined.held(since, task, reason);
}

fn close_repairing(forge: &forge::Domain, repair: forge::CloseRepair) -> w::Attention {
    let refusal = if repair.current {
        let row = forge.change(repair.source).expect("joined close's source");
        Some(match &row.close_failures {
            Some(failures) => w::CloseFailures { names: List::from_boxed(failures.names.clone()), more: failures.more },
            None => w::CloseFailures { names: List::with_capacity(0), more: 0 },
        })
    } else {
        None
    };
    w::Attention::CloseRepairing(Box::new(w::AttentionClose { refusal }))
}

/// The closer is the goal's direct delegate, and its close is its own direct delegate.
/// Joining by that lineage (not the displayed list of milestone goals) also works
/// when the superseded close has ended but the replacement has not admitted a job.
fn closing_repairs(joined: &mut Joined, forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> Set<u64> {
    let mut covered = Set::with_capacity(facts.descendants.len().saturating_add(1));
    if row.chip.phase == PhaseLine::Ended {
        return covered;
    }
    let root = row.chip.number;
    if let Some(repair) = forge.close_repair(root) {
        join_close(joined, forge, row, facts, repair, &mut covered);
    }
    if let Some(closer) = facts.requester_numbers.first()
        && let Some(repair) = forge.close_repair(*closer)
        && repair.task == root
    {
        join_close(joined, forge, row, facts, repair, &mut covered);
    }
    for child in &facts.descendants {
        if let Some(repair) = forge.close_repair(child.task) {
            join_close(joined, forge, row, facts, repair, &mut covered);
        }
    }
    covered
}

fn join_close(
    joined: &mut Joined,
    forge: &forge::Domain,
    row: &TaskLine,
    facts: &TaskFacts,
    repair: forge::CloseRepair,
    covered: &mut Set<u64>,
) {
    if change_in(forge, repair.source, row.project).is_none() {
        return;
    }
    // The goal's own non-placed hold speaks for the blocked close when both
    // are in the piece, including a milestone closing its own branch.
    if let Some(hold) = piece_hold(facts, repair.goal) {
        if hold.why.placed().is_none() && repair.task == repair.source {
            covered.insert(repair.task).expect("one close per goal");
        }
        return;
    }
    // A selected close row can have its goal above the piece. Ancestor
    // facts include held milestones as well as tracked goals.
    for parent in &facts.requester_chain {
        if parent.number == repair.goal && (parent.hold.is_some() || parent.ended_at.is_some()) {
            return;
        }
    }
    let decision =
        if row.chip.number == repair.task { own_decision(row) } else { descendant_decision(facts, repair.task) };
    match decision {
        Some(HoldDecision::OutsideProject | HoldDecision::Rejected) => return,
        Some(HoldDecision::Task(holder)) if holder != repair.goal && holder != repair.closer => return,
        Some(HoldDecision::Task(_)) | None => {}
    }
    // During preparation a different hold on the replacement still counts on its own.
    if repair.task == repair.source {
        covered.insert(repair.task).expect("one close per goal");
    }
    joined.repair(repair.since, repair.task, Repair::Close(repair));
}

fn piece_hold(facts: &TaskFacts, task: u64) -> Option<TaskHold> {
    if task == facts.task {
        return facts.hold;
    }
    for child in &facts.descendants {
        if child.task == task {
            return child.hold;
        }
    }
    None
}

fn descendant_decision(facts: &TaskFacts, task: u64) -> Option<HoldDecision> {
    for child in &facts.descendants {
        if child.task == task {
            return child.decision;
        }
    }
    None
}

fn own_decision(row: &TaskLine) -> Option<HoldDecision> {
    match row.chip.details.hold.as_ref()?.escalation.as_ref()? {
        EscalationState::Routing => None,
        EscalationState::Rejected { .. } => Some(HoldDecision::Rejected),
        EscalationState::Waiting { holder: EscalationHolder::Task(task), .. } => Some(HoldDecision::Task(*task)),
        EscalationState::Waiting { holder: EscalationHolder::Person(_) | EscalationHolder::Role { .. }, .. } => {
            Some(HoldDecision::OutsideProject)
        }
    }
}

pub(super) fn failed(line: &TaskLine) -> Option<(Wall, u64)> {
    if let Some(d::Ending::Failed(_)) = &line.chip.details.ending {
        Some((line.ended_at?, line.chip.number))
    } else {
        None
    }
}

pub(super) fn goal(forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts, reds_owed: u32) -> Option<w::Attention> {
    let joined = join(forge, row, facts, Some(Retained::Goal));
    let failed =
        if let Some((at, _)) = failed(row) { Some(w::AttentionFailed { at: Some(at.as_nanos()) }) } else { None };
    joined.attention(forge, failed, reds_owed)
}

#[expect(clippy::manual_map, reason = "step code matches the optional oldest failure without closures")]
pub(super) fn milestone(
    forge: &forge::Domain,
    row: &TaskLine,
    facts: &TaskFacts,
    oldest_failed: Option<(Wall, u64)>,
    totals: &forge::MilestoneTotals,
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
    join(forge, row, facts, Some(Retained::Milestone)).attention(forge, failed, totals.reds)
}

pub(super) fn change(forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> Option<w::Attention> {
    join(forge, row, facts, None).attention(forge, None, 0)
}

pub(super) fn work(
    forge: &forge::Domain,
    row: &TaskLine,
    facts: &TaskFacts,
    gathering: bool,
    reds_owed: u32,
) -> Option<w::Attention> {
    let retained = if gathering {
        Some(Retained::Milestone)
    } else if facts.goal == Some(facts.task) {
        Some(Retained::Goal)
    } else {
        None
    };
    // Gathering counts name ended party goals without loading their lines.
    // The failed jobs of a change are accounted for by its forge step instead.
    let failed = (gathering && facts.ended.failed != 0).then_some(w::AttentionFailed { at: None });
    join(forge, row, facts, retained).attention(forge, failed, reds_owed)
}

/// The last saved forge input, for marking transitions even out of attention.
/// Never read by the join; the change row is the authority.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Saved {
    landing: Option<forge::GoalBranchLanding>,
    fact: Option<ChangeFact>,
    step: Option<w::ChangeStep>,
    doing: Option<Box<[u8]>>,
    close: Option<CloseMark>,
    project: u32,
    goal: Option<u64>,
    milestone: Option<u64>,
    chat: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct CloseMark {
    admitted: bool,
    refused: bool,
    released: bool,
    refresh: Option<forge::CloseRefresh>,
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

#[expect(clippy::manual_map, reason = "step code owns the saved word without a closure")]
fn saved(forge: &forge::Domain, row: &forge::ChangeRow, hot: Option<&forge::ChangeHot>) -> Option<Saved> {
    let (change, close_at, close_refresh) = match hot {
        Some(hot) => (&hot.change, hot.close_at, hot.close_refresh),
        None => (&row.change, row.close_at, row.close_refresh),
    };
    let fact = encode::fact(change);
    let close = close_mark(change, close_at, close_refresh);
    let (step, doing) = super::doing::display(forge, row, hot);
    if fact.is_none() && step.is_none() && close.is_none() && row.goal_branch_landing.is_none() {
        return None;
    }
    let task = row.task;
    let project = project(forge, row)?;
    let chat = if let Some(context) = forge.procedure_context(task)
        && context.project == project
        && let Some(chat) = &context.served_chat
    {
        Some(chat.task)
    } else {
        None
    };
    Some(Saved {
        landing: row.goal_branch_landing,
        fact,
        step,
        doing: match doing {
            Some(word) => Some(skein_lib::bytes::copy_of(word)),
            None => None,
        },
        close,
        project,
        goal: row.goal,
        milestone: row.milestone,
        chat,
    })
}

fn close_mark(
    change: &change::Change,
    at: Option<change::CloseAt>,
    refresh: Option<forge::CloseRefresh>,
) -> Option<CloseMark> {
    let (admitted, refused) = match at {
        Some(at) => (true, at.refused.is_some()),
        None => (false, false),
    };
    (admitted || refresh.is_some()).then_some(CloseMark {
        admitted,
        refused,
        refresh,
        released: change.released == Some(change::Cause::CloseRefused),
    })
}

pub fn restored(memory: &mut Memory, forge: &forge::Domain) {
    let mut marks = Marks::new();
    for (task, row) in forge.changes() {
        if let Some(kept) = saved(forge, row, None) {
            marks.saved.insert(*task, kept).expect("retained change attention");
        }
    }
    memory.attention = marks;
}

#[must_use]
pub fn change_saved(
    memory: &mut Memory,
    forge: &forge::Domain,
    depth: u32,
    hot: &forge::ChangeHot,
) -> Option<List<u64>> {
    let next = match forge.change(hot.task) {
        Some(row) => saved(forge, row, Some(hot)),
        None => None,
    };
    changed(&mut memory.attention, forge.procedure_context(hot.task), depth, hot.task, next)
}

#[must_use]
pub fn change_erased(
    memory: &mut Memory,
    context: Option<&tasks::RunContext>,
    depth: u32,
    task: u64,
) -> Option<List<u64>> {
    changed(&mut memory.attention, context, depth, task, None)
}

fn changed(
    marks: &mut Marks,
    context: Option<&tasks::RunContext>,
    depth: u32,
    task: u64,
    mut next: Option<Saved>,
) -> Option<List<u64>> {
    let old = marks.saved.get(&task).cloned();
    // Jig can drop the task before the forge finishes saving the step's progress.
    if let Some(next) = &mut next
        && let Some(old) = &old
        && next.project == old.project
        && context.is_none()
    {
        next.chat = old.chat;
    }
    if old == next {
        return None;
    }
    match &next {
        Some(saved) => {
            marks.saved.insert(task, saved.clone()).expect("one mark input per retained change");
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
        if let Some(context) = context
            && context.project == saved.project
        {
            for ancestor in &context.lineage {
                names.insert(ancestor.task).expect("change ancestor mark");
            }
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
    use super::chat_tests::{PRODUCING, PROJECT, changes};
    use super::*;

    const EARLIER: Wall = Wall::from_nanos(101);
    const LATER: Wall = Wall::from_nanos(102);
    const LOWER: u64 = 21;
    const HIGHER: u64 = 22;
    const GATE: u64 = 31;
    const OWED: u32 = 2; // Two distinct findings name the piece.

    #[test]
    fn holds_choose_wall_then_task_across_both_kinds() {
        let forge = changes(PROJECT, PRODUCING, PRODUCING);
        for (jig_task, jig_wall, forge_task, forge_wall) in
            [(LOWER, LATER, HIGHER, EARLIER), (HIGHER, EARLIER, LOWER, EARLIER)]
        {
            let mut joined = Joined::new();
            joined.held(jig_wall, jig_task, Hold::Task(tasks::Hold::EffectFailed));
            joined.change(forge_task, Some(ChangeFact::Held { since: forge_wall, cause: change::Cause::Repairs }));
            assert_eq!(
                joined.attention(&forge, None, 0),
                Some(w::Attention::ForgeHeld(w::AttentionForgeHeld {
                    since: EARLIER.as_nanos(),
                    hold: w::Hold::Repairs,
                }))
            );
        }
    }

    #[test]
    fn gate_repair_outranks_reds_without_counting_as_failure() {
        let forge = changes(PROJECT, PRODUCING, PRODUCING);
        let mut joined = Joined::new();
        joined.change(LOWER, Some(ChangeFact::Repairing { since: EARLIER, why: change::Repair::Gate(GATE) }));
        assert_eq!(
            joined.attention(&forge, None, OWED),
            Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Gate(w::GateReason { gate: GATE }) }))
        );
    }

    #[test]
    fn placed_holds_choose_wall_then_task() {
        let forge = changes(PROJECT, PRODUCING, PRODUCING);
        for (lower_at, expected) in [(LATER, HIGHER), (EARLIER, LOWER)] {
            let mut joined = Joined::new();
            joined.held(EARLIER, HIGHER, Hold::Task(tasks::Hold::Placed { hold: 1 }));
            joined.held(lower_at, LOWER, Hold::Task(tasks::Hold::Placed { hold: 2 }));
            let Some(w::Attention::Held(held)) = joined.attention(&forge, None, 0) else { panic!("a held piece") };
            assert_eq!((held.task, held.since), (expected, EARLIER.as_nanos()));
        }
    }

    #[test]
    fn a_repairing_change_outranks_the_reds_owed() {
        let forge = changes(PROJECT, PRODUCING, PRODUCING);
        let mut joined = Joined::new();
        joined.change(LOWER, Some(ChangeFact::Repairing { since: EARLIER, why: change::Repair::Ci }));
        assert_eq!(
            joined.attention(&forge, None, OWED),
            Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }))
        );
    }

    #[test]
    fn a_failed_goal_shows_its_end_whatever_its_milestone() {
        const ENDED_AT: Wall = Wall::from_nanos(121);
        let (_, mut row) = crate::parts::milestones::tests::lines();
        let (forge, _) = crate::parts::milestones::tests::forge();
        let (_, facts) = crate::parts::milestones::tests::facts(0, &row, &[]);
        row.ended_at = Some(ENDED_AT);
        row.chip.details.ending = Some(d::Ending::Failed(jig_domain_contract::parts::Text {
            bytes: b"No result".as_slice().into(),
            cut: false,
        }));
        assert_eq!(
            goal(&forge, &row, &facts, 0),
            Some(w::Attention::Failed(w::AttentionFailed { at: Some(ENDED_AT.as_nanos()) }))
        );
    }

    #[test]
    fn an_ordinary_task_has_no_change_attention() {
        let (_, row) = crate::parts::milestones::tests::lines();
        let (forge, _) = crate::parts::milestones::tests::forge();
        let (_, facts) = crate::parts::milestones::tests::facts(0, &row, &[]);
        assert_eq!(change(&forge, &row, &facts), None);
    }
}
