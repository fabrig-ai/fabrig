//! A holder's shared reminder and deferral clock (jig/docs/design/domain/tasks/holdings.md, 6).
use super::{conditions, credit_for, first_asker};
use crate::domain::{Alarm, record, task_mut};
use crate::{
    Active, Domain, HoldingEntry, HoldingEntryKind, HoldingRef, HoldingState, Limits, Phase, Request, TaskRecord,
};
use skein_lib::{Duration, Env, List, Map, Queue, Wall};

/// Time from the last hearing, entry taken or deferral end to a reminder.
pub const HOLDING_PACE: Duration = Duration::from_secs(30 * 60);

pub(super) fn owed(holding: &HoldingState) -> bool {
    holding.heard.is_some() && holding.reminder.is_none() && holding.deferral.is_none()
}

fn due_at(holding: &HoldingState) -> Option<Wall> {
    if !owed(holding) {
        return None;
    }
    let mark = holding.mark.unwrap_or(holding.heard?.at);
    Some(Wall::from_nanos(mark.as_nanos().saturating_add(HOLDING_PACE.as_nanos())))
}

/// The question rule's eligibility, apart from the phase and the stuck walk.
pub(crate) fn eligible(domain: &Domain, row: &TaskRecord) -> bool {
    row.wake.questions && crate::words::keeping(domain, row) && crate::run::ends::for_record(row).finishes_alone()
}

enum Scan {
    Unspent,
    Next { reminders: bool, at: Option<Wall> },
    Entries { early: bool, through: Wall, ordered: Map<u64, ()> },
}

impl Scan {
    // True stops the scan once the walk has a candidate.
    fn read(&mut self, question: u64, holding: &HoldingState) -> bool {
        match self {
            Self::Unspent => return owed(holding) && !holding.reminded,
            Self::Next { reminders, at } => {
                let next = if let Some(deferral) = &holding.deferral {
                    crate::deferrals::ends_at(deferral)
                } else if *reminders {
                    due_at(holding)
                } else {
                    None
                };
                if let Some(next) = next {
                    *at = Some(at.unwrap_or(next).min(next));
                }
            }
            Self::Entries { early, through, ordered } => {
                if let Some(due) = due_at(holding)
                    && (due <= *through || (*early && !holding.reminded))
                {
                    ordered.insert(question, ()).expect("bounded held questions");
                }
            }
        }
        false
    }
}

/// Read the holder's current holdings, including passed questions kept by their askers.
fn scan(domain: &Domain, row: &TaskRecord, read: &mut Scan) -> bool {
    for position in &row.question_lines {
        if position.answer.is_none()
            && let Some(holding) = &position.holding
            && first_asker(domain, row.number, position.message).is_some()
            && read.read(position.message, holding)
        {
            return true;
        }
    }
    for (&(_, question), &asker) in domain.passed_questions.range((row.number, 0)..=(row.number, u64::MAX)) {
        let credit = credit_for(domain, asker, question).expect("indexed passed question");
        let offer = credit.offer.as_ref().expect("passed question retains offer");
        if let Some(holding) = &offer.holding
            && read.read(question, holding)
        {
            return true;
        }
    }
    false
}

pub(crate) fn can_remind_at_park(domain: &Domain, row: &TaskRecord) -> bool {
    scan(domain, row, &mut Scan::Unspent)
}

pub(crate) fn remind(domain: &Domain, row: &TaskRecord, through: Wall, early: bool, out: &mut Queue<Request>) -> bool {
    let mut read = Scan::Entries { early, through, ordered: Map::uncapped() };
    scan(domain, row, &mut read);
    let Scan::Entries { ordered, .. } = read else { unreachable!("scan keeps its kind") };
    if ordered.is_empty() {
        return false;
    }
    let mut entries = List::with_capacity(ordered.len());
    for (&question, ()) in &ordered {
        entries
            .push(HoldingEntry { holding: HoldingRef::Question { question }, kind: HoldingEntryKind::Reminder })
            .expect("bounded reminder batch");
    }
    out.push(Request::HoldingEntriesDue { task: row.number, entries: entries.into_boxed() });
    true
}

/// A live or coming run doesn't collect pace entries until it parks. A wake
/// already taken at the park can carry these entries in the same activation.
pub(crate) fn after_park(domain: &Domain, env: &Env<Limits>, holder: u64, out: &mut Queue<Request>) -> bool {
    let row = record(domain, holder).expect("parked holder live");
    if (row.phase == Phase::Active(Active::Idle) || row.phase == Phase::Active(Active::Due)) && eligible(domain, row) {
        return remind(domain, row, env.wall, false, out);
    }
    false
}

pub(crate) fn while_idle(domain: &Domain, holder: u64, through: Wall, out: &mut Queue<Request>) -> bool {
    let Some(row) = record(domain, holder) else { return false };
    row.phase == Phase::Active(Active::Idle) && eligible(domain, row) && remind(domain, row, through, false, out)
}

pub(crate) fn changed(domain: &mut Domain, holder: u64) {
    domain.holding_changes.insert(holder).expect("one clock refresh per live holder");
}

pub(crate) fn published(domain: &mut Domain, holder: u64) {
    let id = *domain.names.get(&holder).expect("published holder is named");
    let task = domain.tasks.get(id).expect("published holder is live");
    let row = &task.record;
    if task.holding_alarm.is_some()
        || !row.question_lines.is_empty()
        || domain.passed_questions.range((holder, 0)..=(holder, u64::MAX)).next().is_some()
    {
        changed(domain, holder);
    }
}

pub(crate) fn refresh(domain: &mut Domain, env: &Env<Limits>) {
    for _ in 0..domain.holding_changes.len() {
        let holder = domain.holding_changes.pop_first().expect("clock refresh count");
        schedule(domain, env, holder);
    }
}

fn schedule(domain: &mut Domain, env: &Env<Limits>, holder: u64) {
    let Some(row) = record(domain, holder) else { return };
    let mut read = Scan::Next { reminders: false, at: None };
    if crate::moving::mutable(&row.phase) {
        read = Scan::Next { reminders: row.phase == Phase::Active(Active::Idle) && eligible(domain, row), at: None };
        scan(domain, row, &mut read);
    }
    let Scan::Next { at, .. } = read else { unreachable!("scan keeps its kind") };
    let task = task_mut(domain, holder).expect("scheduled holder live");
    if let Some(until) = at {
        if let Some(old) = task.holding_alarm
            && old.until == until
        {
            return;
        }
        let due = env.now.saturating_add(Duration::from_nanos(until.as_nanos().saturating_sub(env.wall.as_nanos())));
        task.holding_alarm = Some(Alarm { until, due });
        assert!(domain.holding_alarms.arm(holder, due).is_ok(), "one alarm per live holder");
    } else if task.holding_alarm.take().is_some() {
        domain.holding_alarms.cancel(holder);
    }
}

pub(crate) fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(holder) = domain.holding_alarms.expire(env.now) else { return };
    let task = task_mut(domain, holder).expect("armed holder live");
    let alarm = task.holding_alarm.take().expect("holder has its alarm");
    let elapsed = env.now.as_nanos().saturating_sub(alarm.due.as_nanos());
    let through = env.wall.max(Wall::from_nanos(alarm.until.as_nanos().saturating_add(elapsed)));
    if conditions::horizon_ended(domain, env, holder, through) {
        // Let the dead deferral's stuck review take its turn first. It can
        // number the at-park and paced reminders together if it finds no wake.
        return;
    }
    if !while_idle(domain, holder, through, out) {
        changed(domain, holder);
    }
    // Numbering (or the question's pass-up) re-arms after removing the cause.
}
