//! Taking the outcomes of a task's waits (jig/docs/design/domain/engine/waits.md, 5).

mod idle;
mod words;
pub(crate) use words::{job_refusal_reason, removed_worker_reason};

use super::{activity, own};
use crate::engine::hosts::HostWork;
use crate::{AtBound, Bound, Core, Figures, Limits, Output, Wait, WaitKind, WaitObject};
use alloc::boxed::Box;
use jig_domain_people::EntryKind;
use jig_domain_tasks::{self as tasks, Active, EscalationHolder as Holder, Hold, HoldSource, Phase, TaskRecord};
use skein_lib::{Duration, Env, Map, Queue, Set, Time, Wall};

#[derive(Hash, Debug)]
pub(crate) struct Alarms {
    by_wall: Set<(Wall, u64)>,
    armed: Map<u64, Wall>,
    dirty: Set<u64>,
    changing_runs: Set<u64>,
    run_waits_changed: bool,
    parking: Map<u64, Park>,
}

#[derive(Hash, Debug)]
struct Park {
    attempt: u64,
    why: Hold,
    source: Box<HoldSource>,
}

impl Alarms {
    pub(crate) fn new(tasks: u32) -> Self {
        Self {
            by_wall: Set::with_capacity(tasks),
            armed: Map::with_capacity(tasks),
            dirty: Set::with_capacity(tasks),
            changing_runs: Set::with_capacity(tasks),
            run_waits_changed: false,
            parking: Map::with_capacity(tasks),
        }
    }

    /// Project the earliest wall bound at the supplied clocks: a wall correction
    /// changes when the elapsed alarm should fire, not the bound itself.
    pub(crate) fn next(&self, now: Time, wall: Wall) -> Option<Time> {
        let &(at, _) = self.by_wall.first()?;
        Some(elapsed_at(at, now, wall))
    }

    pub(crate) fn at(&self, task: u64, now: Time, wall: Wall) -> Option<Time> {
        Some(elapsed_at(*self.armed.get(&task)?, now, wall))
    }

    fn expire(&mut self, wall: Wall) -> Option<u64> {
        let &(at, task) = self.by_wall.first()?;
        if at > wall {
            return None;
        }
        self.cancel(task);
        Some(task)
    }

    pub(crate) fn hold_pending(&self, task: u64) -> bool {
        self.parking.contains_key(&task)
    }

    pub(crate) fn changed(&mut self, task: u64) {
        let _new = self.dirty.insert(task).expect("one bound update per live task");
    }

    pub(crate) fn changed_run_waits(&mut self) {
        self.run_waits_changed = true;
    }

    pub(crate) fn forget(&mut self, task: u64) {
        self.cancel(task);
        self.dirty.remove(&task);
        self.changing_runs.remove(&task);
        drop(self.parking.remove(&task));
    }

    /// A valid cancellation terminal keeps its admitted expense and saved
    /// resources, but does not spend a try or close the activation's session.
    pub(crate) fn park_terminal(&self, event: &mut tasks::Event) -> Option<u64> {
        let tasks::Event::Activation { task, attempt, end, cause, .. } = event else { return None };
        let park = self.parking.get(task)?;
        if *attempt != park.attempt {
            return None;
        }
        match end {
            tasks::End::Parked
            | tasks::End::Failed(tasks::Class::Agent | tasks::Class::Lost)
            | tasks::End::Refused
            | tasks::End::Recheck => {}
            tasks::End::Finished { .. }
            | tasks::End::FinishedWithFollowups { .. }
            | tasks::End::Exceeded(_)
            | tasks::End::Failed(_)
            | tasks::End::FailedWithReason { .. }
            | tasks::End::RefusedWithReason { .. }
            | tasks::End::Suspended(_) => return None,
        }
        let cumulative = match *cause {
            tasks::Cause::Priced { cumulative } => Some(cumulative),
            tasks::Cause::Unpriced => None,
            tasks::Cause::Parked { cumulative } => cumulative,
        };
        *cause = tasks::Cause::Parked { cumulative };
        Some(*task)
    }

    pub(crate) fn parked(&mut self, tasks: &tasks::Domain, task: u64) -> Option<tasks::Event> {
        let Park { why, source, .. } = self.parking.remove(&task)?;
        // A different hold or an ending that arrived during cancellation wins.
        if let Phase::Active(_) = tasks.task(task)?.phase {
            Some(tasks::Event::HoldFrom { task, why, source })
        } else {
            None
        }
    }

    fn refresh_owed(&self) -> bool {
        self.run_waits_changed || !self.dirty.is_empty()
    }

    fn include_run_wait_changes(&mut self) {
        if core::mem::replace(&mut self.run_waits_changed, false) {
            for task in &self.changing_runs {
                let _new = self.dirty.insert(*task).expect("one bound update per live task");
            }
        }
    }

    fn take_dirty(&mut self) -> Option<u64> {
        self.dirty.pop_first()
    }

    fn discard_stale_park(&mut self, task: u64, attempt: Option<u64>) {
        if let Some(park) = self.parking.get(&task)
            && attempt != Some(park.attempt)
        {
            drop(self.parking.remove(&task));
        }
    }

    fn track_changing_wait(&mut self, task: u64, changing: bool) {
        if changing {
            let _new = self.changing_runs.insert(task).expect("one run wait per live task");
        } else {
            self.changing_runs.remove(&task);
        }
    }

    fn park(&mut self, task: u64, attempt: u64, why: Hold, source: Box<HoldSource>) {
        assert!(self.parking.insert(task, Park { attempt, why, source }).is_ok(), "one park per task");
    }

    fn cancel(&mut self, task: u64) {
        if let Some(at) = self.armed.remove(&task) {
            assert!(self.by_wall.remove(&(at, task)), "both indexes hold every bound");
        }
    }

    fn arm(&mut self, task: u64, at: Option<Wall>) {
        let Some(at) = at else { return self.cancel(task) };
        if self.armed.get(&task) == Some(&at) {
            return;
        }
        self.cancel(task);
        let _old = self.armed.insert(task, at).expect("one wall bound per live task");
        let new = self.by_wall.insert((at, task)).expect("one bound alarm per live task");
        assert!(new, "both indexes hold every bound");
    }
}

fn elapsed_at(at: Wall, now: Time, wall: Wall) -> Time {
    now.saturating_add(Duration::from_nanos(at.as_nanos().saturating_sub(wall.as_nanos())))
}

pub(crate) fn restore(core: &mut Core) {
    for task in core.tasks.view_tasks() {
        core.waits.alarms_mut().changed(task.number);
    }
    refresh(core);
}

/// Recompute after the decision's sibling routes have updated their facts.
pub(crate) fn refresh(core: &mut Core) {
    if !core.waits.alarms().refresh_owed() || !core.start_opened() {
        return;
    }
    core.waits.alarms_mut().include_run_wait_changes();
    for _ in 0..core.waits.alarms().dirty.len() {
        let task = core.waits.alarms_mut().take_dirty().expect("one update per dirty task");
        let Some(row) = core.tasks.task(task) else {
            core.waits.alarms_mut().forget(task);
            continue;
        };
        core.waits.alarms_mut().discard_stale_park(task, tasks::run_attempt(&row.phase));
        // These waits can move without a task save: a placement can lose its
        // observation, or a host, slot, account or credential can change.
        let observed = activity(core, row);
        let changing = match row.phase {
            Phase::Active(Active::Due) => match row.executor() {
                tasks::Executor::Agent { .. } => true,
                tasks::Executor::Job { .. } | tasks::Executor::Person(_) | tasks::Executor::Procedure { .. } => false,
            },
            Phase::Active(Active::Claimed { .. } | Active::Running { .. }) => observed.1.is_some(),
            Phase::Active(Active::Idle | Active::Preparing | Active::BackingOff { .. })
            | Phase::Waiting
            | Phase::Held { .. }
            | Phase::Closing(_)
            | Phase::Ended(_) => false,
        };
        core.waits.alarms_mut().track_changing_wait(task, changing);
        let at = match agenda(core, row, observed) {
            Some(agenda) => Some(agenda.first.at),
            None => None,
        };
        let at = match (at, idle::first(row)) {
            (Some(wait), Some((bound, ..))) => Some(wait.min(bound)),
            (None, Some((bound, ..))) => Some(bound),
            (wait, None) => wait,
        };
        core.waits.alarms_mut().arm(task, at);
    }
}

/// A late quiet park must not use unread messages to wake before its bound alarm.
pub(crate) fn quiet_news_due(core: &Core, event: &tasks::Event, wall: Wall) -> bool {
    let tasks::Event::Activation { task, .. } = event else { return false };
    let Some(wait) = core.tasks.quiet_wake(*task) else { return false };
    let Some(row) = core.tasks.task(*task) else { return false };
    if !row.delegates.is_empty() {
        return false;
    }
    let since = core.wait_since(WaitKind::News, wait.since);
    match own::news_bound(row, since, core.config.wait_limits().waits.news, wall) {
        Bound::At { at, .. } => at <= wall,
        Bound::None(_) => false,
    }
}

pub(crate) fn fire(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if !core.start_opened() {
        return out;
    }
    let Some(task) = core.waits.alarms_mut().expire(env.wall) else { return out };
    if core.tasks.has_stale_question_links(task) {
        crate::routing::children::append_tasks(core, env, tasks::Event::RecheckQuestionLinks { asker: task }, &mut out);
        return out;
    }
    let Some(row) = core.tasks.task(task) else { return out };
    let agenda = agenda(core, row, activity(core, row));
    if let Some((at, since, connector, words)) = idle::first(row)
        && match &agenda {
            Some(wait) => at < wait.first.at,
            None => true,
        }
    {
        if at > env.wall {
            core.waits.alarms_mut().arm(task, Some(at));
        } else {
            crate::routing::children::append_tasks(core, env, idle::hold(task, since, connector, words), &mut out);
        }
        return out;
    }
    let Some(agenda) = agenda else { return out };
    if agenda.first.at > env.wall {
        // The wait no longer has this bound.
        core.waits.alarms_mut().arm(task, Some(agenda.first.at));
        return out;
    }
    let why = match agenda.first.action {
        Action::Hold(why) => why,
        Action::PassQuestion { question, from } => {
            pass_question(core, env, task, question, from, &mut out);
            return out;
        }
    };
    let quiet_wakes = match row.phase {
        Phase::Active(Active::Idle) => match row.news_wait() {
            Some(wait) => wait.quiet_wakes,
            None => 0,
        },
        Phase::Waiting | Phase::Active(_) | Phase::Held { .. } | Phase::Closing(_) | Phase::Ended(_) => 0,
    };
    let source =
        Box::new(HoldSource::Wait { words: words::source(core.config.wait_limits().waits, &agenda, quiet_wakes) });
    if let Some(attempt) = agenda.attempt {
        core.waits.alarms_mut().park(task, attempt, why, source);
        out.push(Output::Host(HostWork::StopRun { task, attempt }));
    } else {
        crate::routing::children::append_tasks(core, env, tasks::Event::HoldFrom { task, why, source }, &mut out);
    }
    out
}

#[derive(Clone, Copy)]
struct Outcome {
    at: Wall,
    action: Action,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Hold(Hold),
    PassQuestion { question: u64, from: Holder },
}

struct Agenda {
    first: Outcome,
    waits: own::Records,
    deadline: Option<Wall>,
    attempt: Option<u64>,
}

fn agenda(core: &Core, row: &TaskRecord, observed: (bool, Option<Wall>)) -> Option<Agenda> {
    if let Phase::Closing(_) | Phase::Ended(_) = row.phase {
        return None;
    }
    let deadline = tasks::deadline(row, core.decision.wall());
    let mut may_hold = !observed.0 && !core.waits.alarms().hold_pending(row.number);
    match row.phase {
        Phase::Held { .. } => may_hold = false,
        Phase::Waiting | Phase::Active(Active::Preparing) if deadline.is_none() => may_hold = false,
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => {}
    }
    // An open suspension advances the cap as time passes. Its own window
    // rechecks placement; leaving suspension fixes the deadline again.
    let moving = moving_cap(core, row, deadline);
    let deadline = if moving.is_some() { None } else { deadline };
    // Without a question or a deadline, only news and next-run clocks
    // can give this alarm work. The other waits have their own owners.
    if row.questions.is_empty()
        && row.question_lines.is_empty()
        && (!may_hold || (deadline.is_none() && !may_wait_for_run_or_news(row, observed.1)))
    {
        return None;
    }
    let waits = core.own_waits(row, observed, false);
    let mut first = None;
    for wait in waits.values() {
        if let Some(next) = dispatch(core, wait, moving, may_hold) {
            consider(&mut first, next);
        }
        // A question's deadline caps its own outcome, not a second timer.
        // Other waits still take the task's deadline as before.
        if may_hold
            && let Some(at) = deadline
            && !is_question(wait)
        {
            consider(&mut first, Outcome { at: at.max(wait.since), action: Action::Hold(Hold::Deadline) });
        }
    }
    // The actions coalesce into one hold bearing the words of all the waits.
    Some(Agenda { first: first?, waits, deadline, attempt: tasks::run_attempt(&row.phase) })
}

fn moving_cap(core: &Core, row: &TaskRecord, deadline: Option<Wall>) -> Option<Wall> {
    let at = deadline?;
    if row.suspension().is_some() && at > core.decision.wall() { Some(at) } else { None }
}

fn may_wait_for_run_or_news(row: &TaskRecord, parked: Option<Wall>) -> bool {
    if parked.is_some() {
        return true;
    }
    match row.phase {
        Phase::Active(Active::Due) => match row.executor() {
            tasks::Executor::Agent { .. } => true,
            tasks::Executor::Job { .. } | tasks::Executor::Person(_) | tasks::Executor::Procedure { .. } => false,
        },
        Phase::Active(Active::BackingOff { .. }) => true,
        Phase::Active(Active::Idle | Active::Preparing | Active::Claimed { .. } | Active::Running { .. })
        | Phase::Waiting
        | Phase::Held { .. }
        | Phase::Closing(_)
        | Phase::Ended(_) => false,
    }
}

fn priority(action: Action) -> u8 {
    match action {
        Action::PassQuestion { .. } => 0,
        Action::Hold(Hold::Deadline) => 1,
        Action::Hold(_) => 2,
    }
}

fn consider(first: &mut Option<Outcome>, next: Outcome) {
    if let Some(prior) = *first
        && (prior.at, priority(prior.action)) <= (next.at, priority(next.action))
    {
        return;
    }
    *first = Some(next);
}

fn is_question(wait: &Wait) -> bool {
    match &wait.object {
        WaitObject::Question { .. } | WaitObject::Entry { kind: EntryKind::Question { .. }, .. } => true,
        WaitObject::News { .. }
        | WaitObject::Entry { .. }
        | WaitObject::Run(_)
        | WaitObject::Task(_)
        | WaitObject::Resource { .. }
        | WaitObject::Procedure { .. } => false,
    }
}

/// What this alarm takes; resource queues, stalls and procedures' clocks
/// have other owners (jig/docs/design/domain/engine/waits.md, 5).
fn dispatch(core: &Core, wait: &Wait, moving: Option<Wall>, may_hold: bool) -> Option<Outcome> {
    let (at, action) = match (wait.kind, &wait.object, wait.bound) {
        (WaitKind::News | WaitKind::Host | WaitKind::Account, _, Bound::At { at, then: AtBound::Hold }) if may_hold => {
            (at, Action::Hold(Hold::Waited))
        }
        (WaitKind::Question, WaitObject::Question { number, answerer }, Bound::At { at, then: AtBound::PassUp }) => {
            (at, Action::PassQuestion { question: *number, from: Holder::Task(*answerer) })
        }
        (
            WaitKind::Party,
            WaitObject::Entry { kind: EntryKind::Question { message }, at: holder },
            Bound::At { at, then: AtBound::PassUp },
        ) => (at, Action::PassQuestion { question: *message, from: *holder }),
        (
            WaitKind::Dependency
            | WaitKind::Delegate
            | WaitKind::News
            | WaitKind::Host
            | WaitKind::Account
            | WaitKind::Resource
            | WaitKind::Party
            | WaitKind::Question
            | WaitKind::Step
            | WaitKind::Room
            | WaitKind::Turn
            | WaitKind::SignOff,
            _,
            _,
        ) => return None,
    };
    let at = if let Some(cap) = moving
        && at == cap.max(wait.since)
    {
        let figures = core.config.wait_limits().waits;
        let (figure, from) = match action {
            Action::Hold(_) => clock(wait, figures).expect("figure wait has a clock"),
            Action::PassQuestion { question, from: Holder::Task(_) } => {
                let (link, from) = own::question_timing(core, wait.task, question, wait.since);
                if link.is_some() {
                    return None;
                }
                (figures.question, from)
            }
            Action::PassQuestion { from: Holder::Person(_) | Holder::Role { .. }, .. } => (figures.party, wait.since),
        };
        own::figure_at(from, figure)
    } else {
        at
    };
    Some(Outcome { at, action })
}

fn pass_question(core: &mut Core, env: &Env<Limits>, asker: u64, question: u64, from: Holder, out: &mut Queue<Output>) {
    if let Some(event) = question_pass(core, env.wall, asker, question, from) {
        crate::routing::children::append_tasks(core, env, event, out);
    }
}

/// A meeting must not outrun this question's bound, even when an input
/// arrives before the timer pass (jig/docs/design/domain/tasks/deferrals.md, 4).
pub(crate) fn pass_before_meeting(
    core: &mut Core,
    env: &Env<Limits>,
    holder: u64,
    question: u64,
    pending: &mut Queue<tasks::Request>,
) -> Option<tasks::Event> {
    let asker = core.tasks.held_question_asker(holder, question)?;
    if core.tasks.has_stale_question_links(asker) {
        crate::routing::step::step_tasks(core, env, tasks::Event::RecheckQuestionLinks { asker }, pending);
    }
    let row = core.tasks.task(asker)?;
    let wall = env.wall;
    if let Phase::Closing(_) | Phase::Ended(_) = row.phase {
        return None;
    }
    for credit in &row.questions {
        if credit.number != question {
            continue;
        }
        let wait = own::task_question(core, core.config.wait_limits(), row, credit)?;
        let moving = moving_cap(core, row, tasks::deadline(row, core.decision.wall()));
        let outcome = dispatch(core, &wait, moving, false)?;
        if outcome.at <= wall
            && let Action::PassQuestion { question, from } = outcome.action
        {
            return question_pass(core, wall, asker, question, from);
        }
        return None;
    }
    None
}

fn question_pass(core: &mut Core, wall: Wall, asker: u64, question: u64, from: Holder) -> Option<tasks::Event> {
    let row = core.tasks.task(asker)?;
    let holder = crate::admission::escalation::next_question_holder(core, core.config.wait_limits(), row, from)?;
    let relay = match holder {
        Holder::Task(_) => {
            let ticket = core.tasks.question_ticket(asker, question)?;
            let words = Box::from(core.open_question_words(tasks::OpenQuestion {
                asker,
                number: question,
                line: ticket.line,
            })?);
            let entry = crate::fresh(&mut core.counters, crate::Family::Message)?;
            Some(tasks::QuestionRelay { entry, words })
        }
        Holder::Person(_) | Holder::Role { .. } => None,
    };
    let offer = tasks::QuestionOffer { holder, since: wall, relay, holding: None, context: None };
    Some(tasks::Event::PassQuestion { asker, question, offer })
}

fn clock(wait: &Wait, figures: Figures) -> Option<(Duration, Wall)> {
    match &wait.object {
        WaitObject::News { .. } => Some((figures.news, wait.since)),
        WaitObject::Run(run) => {
            let (_, figure, reset) = own::run_clock(figures, *run);
            Some((figure, wait.since.max(reset.unwrap_or(wait.since))))
        }
        WaitObject::Entry { .. }
        | WaitObject::Question { .. }
        | WaitObject::Task(_)
        | WaitObject::Resource { .. }
        | WaitObject::Procedure { .. } => None,
    }
}
