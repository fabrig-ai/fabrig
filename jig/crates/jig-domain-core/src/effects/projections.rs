//! Whole task-tree feeds and closing retention (`domain/connectors.md`, 8;
//! `domain/engine/vocabulary.md`, 1.4, and `domain/engine/decisions.md`, 1.4). The core retains only the feed's task
//! facts and unread history milestones. Connector digests and writes stay
//! with their owners. Roots call `finish_decision` after routing ordinary
//! work, route its asks synchronously, and call again until it emits no work.
//!
//! | State | Event | Next state | Emits |
//! | --- | --- | --- | --- |
//! | Absent | Tracked goal made | Changed | Bounded goal and plan |
//! | Open | Subtree save/history | Changed | Updated plan and pending milestones |
//! | Changed | Decision finishing | Open or closing | Save and one feed per connector |
//! | Closing | Last connector settles | Absent | Erase and forget asks |

use crate::engine::Request;
use jig_domain_contract::{self as contract, projections::ProjectionGoalContext};
pub use jig_domain_core_vocabulary::effects::projections::*;

use crate::{Core, CoreKey, CoreRecord, Limits, Output, Record, Write};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};

/// Durable feed state retained until every connector settles the closing feed.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Projection {
    pub goal: ProjectionGoal,
    pub plan: Box<[ProjectionTask]>,
    pub milestones: Box<[ProjectionMilestone]>,
    pub pending: Box<[u16]>,
    pub changed: bool,
    pub fed_at: Option<u64>,
    /// A goal that ended before the decision could hand off its feed.
    pub ended_context: Option<Box<ProjectionGoalContext>>,
}

pub(crate) fn header(state: &Projection) -> ProjectionRecord {
    ProjectionRecord::GoalHot {
        goal: state.goal.hot(),
        pending: state.pending.clone(),
        changed: state.changed,
        fed_at: state.fed_at,
    }
}

fn write(out: &mut Queue<Output>, record: ProjectionRecord) {
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Projection(record))))));
}

fn goal(row: &tasks::TaskRecord) -> ProjectionGoal {
    ProjectionGoal {
        number: row.number,
        project: row.project,
        priority: row.tracked.expect("tracked goal"),
        words: row.spec.words.clone(),
        phase: row.phase.clone(),
    }
}

pub(crate) fn save(core: &mut Core, limits: &Limits, row: &tasks::TaskRecord, out: &mut Queue<Output>) {
    save_in(core, limits, row, row.number, out);
    let mut requester = row.requester;
    // Every enclosing tracked subtree receives the task, within its admitted depth.
    for _ in 0..row.depth {
        let parent = match requester {
            tasks::Party::Task(parent) => parent,
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => break,
        };
        let Some(ancestor) = core.tasks.task(parent) else { break };
        requester = ancestor.requester;
        if core.projections.contains_key(&parent) {
            save_in(core, limits, row, parent, out);
        }
    }
}

fn save_in(core: &mut Core, limits: &Limits, row: &tasks::TaskRecord, number: u64, out: &mut Queue<Output>) {
    assert!(phase_within(&row.phase, limits), "task phase fits its projection");
    let fresh = number == row.number && row.tracked.is_some() && !core.projections.contains_key(&number);
    if fresh {
        core.projections
            .insert(
                number,
                Box::new(Projection {
                    goal: goal(row),
                    plan: Box::new([]),
                    milestones: Box::new([]),
                    pending: Box::new([]),
                    changed: true,
                    fed_at: None,
                    ended_context: None,
                }),
            )
            .expect("tracked projection room admitted");
    }
    let Some(state) = core.projections.get_mut(&number) else { return };
    let before = header(state);
    if row.number == number {
        if row.ended_at.is_some() && !core.config.projection_recipients().is_empty() {
            state.ended_context = Some(goal_context(row));
        }
        let priority = row.tracked.unwrap_or(state.goal.priority);
        let words_changed = state.goal.words != row.spec.words;
        state.changed |= words_changed || state.goal.priority != priority || state.goal.phase != row.phase;
        if words_changed {
            state.goal.words.clone_from(&row.spec.words);
        }
        if fresh || words_changed {
            write(out, ProjectionRecord::GoalWords { goal: number, task: number, words: state.goal.words.clone() });
        }
        state.goal.priority = priority;
        if state.goal.phase != row.phase {
            state.goal.phase.clone_from(&row.phase);
        }
    }
    save_plan_task(state, row, limits.tasks.tree_tasks, out);
    let after = header(state);
    if fresh || before != after {
        write(out, after);
    }
}

fn save_plan_task(state: &mut Projection, row: &tasks::TaskRecord, capacity: u32, out: &mut Queue<Output>) {
    let goal = state.goal.number;
    for old in &mut state.plan {
        if old.number != row.number {
            continue;
        }
        if old.requester != row.requester || old.phase != row.phase {
            old.requester = row.requester;
            old.phase.clone_from(&row.phase);
            write(out, ProjectionRecord::TaskHot { goal, task: old.hot() });
            state.changed = true;
        }
        if old.words != row.spec.words {
            old.words.clone_from(&row.spec.words);
            write(out, ProjectionRecord::TaskWords { goal, task: row.number, words: old.words.clone() });
            state.changed = true;
        }
        return;
    }
    let next = ProjectionTask {
        number: row.number,
        requester: row.requester,
        words: row.spec.words.clone(),
        phase: row.phase.clone(),
    };
    write(out, ProjectionRecord::TaskHot { goal, task: next.hot() });
    write(out, ProjectionRecord::TaskWords { goal, task: row.number, words: next.words.clone() });
    let mut plan = List::from_boxed(core::mem::replace(&mut state.plan, Box::new([])));
    plan.raise(capacity);
    plan.push(next).expect("lifetime tree task room admitted");
    state.plan = plan.into_boxed();
    state.changed = true;
}

pub(crate) fn history(
    core: &mut Core,
    limits: &Limits,
    task: u64,
    milestone: ProjectionMilestone,
    out: &mut Queue<Output>,
) {
    let root = match core.tasks.task(task) {
        Some(row) => {
            let Some(goal) = core.goal_of(row) else { return };
            goal
        }
        None => {
            let mut root = None;
            for (number, projection) in &core.projections {
                for row in &projection.plan {
                    if row.number == task {
                        root = Some(*number);
                    }
                }
            }
            let Some(root) = root else { return };
            root
        }
    };
    if !core.projections.contains_key(&root)
        && let Some(goal) = core.tasks.task(root)
        && goal.tracked.is_some()
    {
        let goal = goal.clone();
        save(core, limits, &goal, out);
    }
    let mut goals = List::with_capacity(core.projections.len());
    for (number, state) in &core.projections {
        for row in &state.plan {
            if row.number == task {
                goals.push(*number).expect("bounded enclosing projections");
                break;
            }
        }
    }
    for number in &goals {
        history_in(core, *number, milestone.clone(), out);
    }
}

fn history_in(core: &mut Core, root: u64, milestone: ProjectionMilestone, out: &mut Queue<Output>) {
    let Some(state) = core.projections.get_mut(&root) else { return };
    let saved = milestone.clone();
    let count = u32::try_from(state.milestones.len()).expect("milestone count fits u32");
    let mut milestones = List::with_capacity(count.checked_add(1).expect("one more milestone"));
    for old in &state.milestones {
        if old.identity == milestone.identity {
            return;
        }
        milestones.push(old.clone()).expect("pending history bounded by decision");
    }
    assert!(count < core.config.routes(), "pending history bounded by decision");
    milestones.push(milestone).expect("decision history room");
    state.milestones = milestones.into_boxed();
    write(out, ProjectionRecord::Milestone { goal: root, milestone: saved });
    if !state.changed {
        state.changed = true;
        write(out, header(state));
    }
}

fn eligible(core: &Core, number: u64, state: &Projection) -> bool {
    let untracked = match core.tasks.task(number) {
        Some(task) => task.tracked.is_none(),
        None => false,
    };
    if !state.pending.is_empty() && !awaits_projection(core, state) {
        return true;
    }
    if untracked && !state.pending.is_empty() {
        return false;
    }
    untracked
        || state.changed
        || (!state.milestones.is_empty() && state.fed_at != Some(core.counters.deployment().commits))
}

fn awaits_projection(core: &Core, state: &Projection) -> bool {
    for number in &state.pending {
        if core.config.projection_recipients().contains(number) {
            return true;
        }
    }
    false
}

pub(crate) fn owed(core: &Core) -> bool {
    for (number, state) in &core.projections {
        if eligible(core, *number, state) {
            return true;
        }
    }
    false
}

/// Complete a composed root decision's projection handoffs. Repeated calls
/// retain subsequent changes but never feed a goal twice under one commit.
pub(crate) fn finish_decision(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    core.start_runtime_input();
    let outstanding = core.decision.judgements().outstanding();
    assert!(outstanding.is_none(), "connector judgements must be answered within their decision: {outstanding:?}");
    if !owed(core) {
        let mut out = crate::routing::finish_watches(core, env);
        super::charter_holders::changed(core, &mut out);
        core.decision.judgements_mut().issued(&out);
        return out;
    }
    let mut out = Queue::uncapped();
    let commit = core.counters.deployment().commits;
    let mut goals = List::with_capacity(core.projections.len());
    for (number, _) in &core.projections {
        goals.push(*number).expect("bounded tracked goals");
    }
    for number in &goals {
        let state = core.projections.get(number).expect("retained projection");
        if !eligible(core, *number, state) {
            continue;
        }
        // A restored closing feed can still name connectors that never project.
        if !state.pending.is_empty() && !awaits_projection(core, state) {
            forget(core, *number, &mut out);
            continue;
        }
        let untracked = match core.tasks.task(*number) {
            Some(task) => task.tracked.is_none(),
            None => false,
        };
        let state = core.projections.get_mut(number).expect("retained feed state");
        let feed = if state.fed_at == Some(commit) {
            None
        } else {
            state.fed_at = Some(commit);
            let closing = match state.goal.phase {
                tasks::Phase::Ended(_) => true,
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => false,
            } || untracked;
            if closing && state.pending.is_empty() {
                state.pending = Box::from(core.config.projection_recipients());
            }
            for milestone in &state.milestones {
                out.push(Output::Port(Request::Write(Write::Erase(crate::Key::Core(CoreKey::Projection(
                    milestone_key(state.goal.number, milestone.identity),
                ))))));
            }
            let milestones = core::mem::replace(&mut state.milestones, Box::new([]));
            if core.config.projection_recipients().is_empty() {
                None
            } else {
                Some(ProjectionFeed { goal: state.goal.clone(), plan: state.plan.clone(), milestones, closing })
            }
        };
        state.changed = false;
        write(&mut out, header(state));
        let ended_context = state.ended_context.take();
        let ended = match state.goal.phase {
            tasks::Phase::Ended(_) => true,
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                false
            }
        };
        if let Some(feed) = feed {
            let context = match core.tasks.task(*number) {
                Some(row) => Some(goal_context(row)),
                None => ended_context,
            };
            project(core.config.projection_recipients(), feed, context, &mut out);
        }
        if (ended || untracked) && core.config.projection_recipients().is_empty() {
            forget(core, *number, &mut out);
        }
    }
    if out.is_empty() {
        let mut watches = crate::routing::finish_watches(core, env);
        for _ in 0..watches.len() {
            let request = watches.pop().expect("watch decision outputs");
            out.push(request);
        }
    }
    super::charter_holders::changed(core, &mut out);
    core.decision.judgements_mut().issued(&out);
    out
}

fn goal_context(row: &tasks::TaskRecord) -> Box<ProjectionGoalContext> {
    Box::new(ProjectionGoalContext {
        executor: row.executor,
        phase: row.phase.clone(),
        phase_since: row.ended_at.unwrap_or(row.phase_since),
        ended_delegates: row.ended_delegates,
        numbers: row.numbers,
    })
}

fn project(
    connectors: &[u16],
    feed: ProjectionFeed,
    context: Option<Box<ProjectionGoalContext>>,
    out: &mut Queue<Output>,
) {
    let Some((&last, earlier)) = connectors.split_last() else { return };
    for &connector in earlier {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Projections(contract::projections::Ask::Project {
                feed: Box::new(feed.clone()),
                context: context.clone(),
            }),
        )));
    }
    out.push(Output::Port(Request::Ask(
        contract::Connector(last),
        contract::Ask::Projections(contract::projections::Ask::Project { feed: Box::new(feed), context }),
    )));
}

pub(crate) fn settled(core: &mut Core, goal: u64, connector: u16, out: &mut Queue<Output>) {
    let Some(state) = core.projections.get_mut(&goal) else { return };
    if !core.config.projection_recipients().contains(&connector) || !state.pending.contains(&connector) {
        return;
    }
    let mut pending = List::with_capacity(u32::try_from(state.pending.len()).expect("bounded connectors"));
    for &number in &state.pending {
        if number != connector && core.config.projection_recipients().contains(&number) {
            pending.push(number).expect("connector subset");
        }
    }
    state.pending = pending.into_boxed();
    if state.pending.is_empty() {
        forget(core, goal, out);
    } else {
        write(out, header(state));
    }
}

fn forget(core: &mut Core, goal: u64, out: &mut Queue<Output>) {
    let state = core.projections.remove(&goal).expect("closing feed state retained");
    for row in &state.plan {
        out.push(Output::Port(Request::Write(Write::Erase(crate::Key::Core(CoreKey::Projection(
            ProjectionKey::TaskWords { goal, task: row.number },
        ))))));
        out.push(Output::Port(Request::Write(Write::Erase(crate::Key::Core(CoreKey::Projection(
            ProjectionKey::Task { goal, task: row.number },
        ))))));
    }
    for milestone in &state.milestones {
        out.push(Output::Port(Request::Write(Write::Erase(crate::Key::Core(CoreKey::Projection(milestone_key(
            goal,
            milestone.identity,
        )))))));
    }
    out.push(Output::Port(Request::Write(Write::Erase(crate::Key::Core(CoreKey::Projection(
        ProjectionKey::GoalWords(goal),
    ))))));
    out.push(Output::Port(Request::Write(Write::Erase(crate::Key::Core(CoreKey::Projection(ProjectionKey::Goal(
        goal,
    )))))));
    for &connector in core.config.projection_recipients() {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Projections(contract::projections::Ask::Forget { goal }),
        )));
    }
}

/// Checked maximum owned bytes of one retained projection feed cache.
#[must_use]
pub fn projection_bytes(limits: &Limits) -> Option<u64> {
    let phase = tasks::phase_bound(&limits.tasks)?;
    let goal = u64::try_from(size_of::<ProjectionGoal>())
        .ok()?
        .checked_add(u64::from(limits.tasks.spec_bytes))?
        .checked_add(phase)?;
    let task = u64::try_from(size_of::<ProjectionTask>())
        .ok()?
        .checked_add(u64::from(limits.tasks.spec_bytes))?
        .checked_add(phase)?;
    let milestone = u64::try_from(size_of::<ProjectionMilestone>())
        .ok()?
        .checked_add(u64::from(limits.tasks.message_bytes.max(limits.tasks.result_bytes)))?
        .checked_add(phase)?;
    u64::try_from(size_of::<Projection>())
        .ok()?
        .checked_add(goal)?
        .checked_add(u64::try_from(size_of::<ProjectionGoalContext>()).ok()?)?
        .checked_add(phase)?
        .checked_add(u64::from(limits.tasks.tree_tasks).checked_mul(task)?)?
        .checked_add(u64::from(limits.connectors).checked_mul(2)?)?
        .checked_add(u64::from(limits.routes).checked_mul(milestone)?)
}

pub(crate) fn phase_within(phase: &tasks::Phase, limits: &Limits) -> bool {
    match tasks::phase_bytes(phase) {
        Some(bytes) => match tasks::phase_bound(&limits.tasks) {
            Some(bound) => bytes <= bound,
            None => false,
        },
        None => false,
    }
}

pub(crate) fn restore(core: &mut Core, limits: &Limits, row: ProjectionRecord) -> bool {
    crate::start::projections::start_restore(core, limits, row)
}
