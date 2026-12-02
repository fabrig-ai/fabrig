//! A holder's shared reminder and deferral clock (jig/docs/design/domain/tasks/holdings.md, 6).
use super::{conditions, credit_for, first_asker};
use crate::domain::{Alarm, record, task_mut};
use crate::{
    Active, Domain, HoldingEntry, HoldingEntryKind, HoldingRef, HoldingState, KeptMessage, Limits, Phase, Request,
    TaskRecord,
};
use skein_lib::{Duration, Env, List, Map, Queue, Wall};

/// Time from the last hearing, entry taken or deferral end to a reminder.
pub const HOLDING_PACE: Duration = Duration::from_secs(30 * 60);

pub(crate) fn owed(holding: &HoldingState) -> bool {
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
    Next {
        questions: bool,
        other: bool,
        at: Option<Wall>,
    },
    Entries {
        questions: bool,
        question_early: bool,
        other_early: bool,
        messages_at_park: Option<bool>,
        through: Wall,
        ordered: Map<u64, ()>,
        other: List<HoldingEntry>,
        immediate: usize,
    },
}

fn next(holding: &HoldingState, reminders: bool, at: &mut Option<Wall>) {
    let next = if let Some(deferral) = &holding.deferral {
        crate::deferrals::ends_at(deferral)
    } else if reminders {
        due_at(holding)
    } else {
        None
    };
    if let Some(next) = next {
        *at = Some(at.unwrap_or(next).min(next));
    }
}

fn due(holding: &HoldingState, early: bool, through: Wall) -> bool {
    if let Some(due) = due_at(holding) { due <= through || (early && !holding.reminded) } else { false }
}

impl Scan {
    // True stops the scan once the stuck walk has a question candidate.
    fn question(&mut self, question: u64, holding: &HoldingState) -> bool {
        match self {
            Self::Unspent => return owed(holding) && !holding.reminded,
            Self::Next { questions, at, .. } => next(holding, *questions, at),
            Self::Entries { questions, question_early, through, ordered, .. } => {
                if *questions && due(holding, *question_early, *through) {
                    ordered.insert(question, ()).expect("bounded held questions");
                }
            }
        }
        false
    }

    fn unconditional(&mut self, state: &HoldingState, bound: Option<Wall>) -> bool {
        match self {
            Self::Unspent => {}
            Self::Next { other, at, .. } => {
                let mut candidate = None;
                next(state, *other, &mut candidate);
                if let Some(candidate) = candidate
                    && (state.deferral.is_some() || bound.is_none() || Some(candidate) < bound)
                {
                    *at = Some(at.unwrap_or(candidate).min(candidate));
                }
            }
            Self::Entries { other_early, through, .. } => return due(state, *other_early, *through),
        }
        false
    }

    fn message_due(&mut self, state: &HoldingState) -> bool {
        match self {
            Self::Entries { messages_at_park: Some(allow), ordered, .. } if !*allow || !ordered.is_empty() => false,
            Self::Entries { .. } | Self::Next { .. } | Self::Unspent => self.unconditional(state, None),
        }
    }

    fn reminder(&mut self, holding: HoldingRef) {
        match self {
            Self::Entries { other, immediate, .. } => {
                let entry = HoldingEntry { holding, kind: HoldingEntryKind::Reminder };
                let immediate = other.as_slice().get(..*immediate).expect("immediate entries stay first");
                if !immediate.contains(&entry) {
                    other.push(entry).expect("bounded non-question holdings");
                }
            }
            Self::Unspent | Self::Next { .. } => unreachable!("only a selected reminder is included"),
        }
    }
}

/// Read the holder's current holdings, including passed questions kept by their askers.
fn scan_questions(domain: &Domain, row: &TaskRecord, read: &mut Scan) -> bool {
    for position in &row.question_lines {
        if position.answer.is_none()
            && let Some(holding) = &position.holding
            && first_asker(domain, row.number, position.message).is_some()
            && read.question(position.message, holding)
        {
            return true;
        }
    }
    for (&(_, question), &asker) in domain.passed_questions.range((row.number, 0)..=(row.number, u64::MAX)) {
        let credit = credit_for(domain, asker, question).expect("indexed passed question");
        let offer = credit.offer.as_ref().expect("passed question retains offer");
        if let Some(holding) = &offer.holding
            && read.question(question, holding)
        {
            return true;
        }
    }
    false
}

fn scan(domain: &Domain, limits: &Limits, row: &TaskRecord, read: &mut Scan) {
    scan_questions(domain, row, read);
    for holding in row.connector_holdings() {
        if read.unconditional(&holding.state, None) {
            read.reminder(holding.reference());
        }
    }
    for KeptMessage { word, state } in row.unrecorded() {
        if read.message_due(state) {
            read.reminder(HoldingRef::Message { message: word.number });
        }
    }
    for &wait in &crate::decision_holdings::for_holder(domain, row.number) {
        if let Some(state) = wait.state(domain)
            && read.unconditional(state, Some(wait.bound(limits)))
        {
            read.reminder(HoldingRef::Decision { decision: wait.decision });
        }
    }
}

pub(crate) fn can_remind_at_park(domain: &Domain, row: &TaskRecord) -> bool {
    scan_questions(domain, row, &mut Scan::Unspent)
}

struct Reasons {
    questions: bool,
    question_early: bool,
    other_early: bool,
    // None is an idle clock tick; Some permits or suppresses the park rule.
    messages_at_park: Option<bool>,
}

struct Reminders {
    question: bool,
    other: bool,
    message: bool,
}

fn remind(
    domain: &Domain,
    limits: &Limits,
    row: &TaskRecord,
    through: Wall,
    reasons: Reasons,
    other: List<HoldingEntry>,
    out: &mut Queue<Request>,
) -> Reminders {
    let mut read = Scan::Entries {
        questions: reasons.questions,
        question_early: reasons.question_early,
        other_early: reasons.other_early,
        messages_at_park: reasons.messages_at_park,
        through,
        ordered: Map::uncapped(),
        immediate: skein_lib::usize_of(other.len()),
        other,
    };
    scan(domain, limits, row, &mut read);
    let Scan::Entries { ordered, other, .. } = read else { unreachable!("scan keeps its kind") };
    let mut reminders = Reminders { question: !ordered.is_empty(), other: !other.is_empty(), message: false };
    if reminders.question || reminders.other {
        let mut entries = List::uncapped();
        for (&question, ()) in &ordered {
            entries
                .push(HoldingEntry { holding: HoldingRef::Question { question }, kind: HoldingEntryKind::Reminder })
                .expect("bounded reminder batch");
        }
        for entry in other.into_boxed() {
            match &entry.holding {
                HoldingRef::Message { .. } => reminders.message = true,
                HoldingRef::Question { .. } | HoldingRef::Connector { .. } | HoldingRef::Decision { .. } => {}
            }
            entries.push(entry).expect("bounded reminder batch");
        }
        out.push(Request::HoldingEntriesDue { task: row.number, entries: entries.into_boxed() });
    }
    reminders
}

/// A live or coming run collects pace entries at its park. Questions get
/// their early entry only where the stuck walk took the park.
pub(crate) fn after_park(
    domain: &Domain,
    env: &Env<Limits>,
    holder: u64,
    questions: bool,
    question_early: bool,
    out: &mut Queue<Request>,
) -> (bool, bool) {
    let row = record(domain, holder).expect("parked holder live");
    let parked = match &row.phase {
        Phase::Active(Active::Idle | Active::Due) => true,
        Phase::Held { was: crate::Was::Active(Active::Idle | Active::Due), .. } => false,
        Phase::Waiting | Phase::Active(_) | Phase::Held { .. } | Phase::Closing(_) | Phase::Ended(_) => {
            return (false, false);
        }
    };
    let reasons = Reasons {
        questions: questions && parked && eligible(domain, row),
        question_early,
        other_early: true,
        messages_at_park: Some(questions && row.phase == Phase::Active(Active::Idle)),
    };
    let reminders = remind(domain, &env.limits, row, env.wall, reasons, List::uncapped(), out);
    (reminders.other, reminders.message)
}

pub(crate) fn while_idle(
    domain: &Domain,
    limits: &Limits,
    holder: u64,
    through: Wall,
    question_early: bool,
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = record(domain, holder) else { return false };
    if row.phase != Phase::Active(Active::Idle) {
        return false;
    }
    let reasons =
        Reasons { questions: eligible(domain, row), question_early, other_early: false, messages_at_park: None };
    let reminders = remind(domain, limits, row, through, reasons, List::uncapped(), out);
    reminders.question || reminders.other
}

/// A dead non-question deferral is due at once. At idle, number it together
/// with every other holding due by this clock tick.
pub(super) fn after_loss(
    domain: &Domain,
    limits: &Limits,
    row: &TaskRecord,
    through: Wall,
    entries: List<HoldingEntry>,
    out: &mut Queue<Request>,
) {
    if row.phase == Phase::Active(Active::Idle) {
        let reasons = Reasons {
            questions: eligible(domain, row),
            question_early: false,
            other_early: false,
            messages_at_park: None,
        };
        remind(domain, limits, row, through, reasons, entries, out);
    } else {
        out.push(Request::HoldingEntriesDue { task: row.number, entries: entries.into_boxed() });
    }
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
        || !row.connector_holdings().is_empty()
        || !row.unrecorded().is_empty()
        || crate::decision_holdings::holds(domain, holder)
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
    let mut read = Scan::Next { questions: false, other: false, at: None };
    if crate::moving::mutable(&row.phase) {
        let idle = row.phase == Phase::Active(Active::Idle);
        read = Scan::Next { questions: idle && eligible(domain, row), other: idle, at: None };
        scan(domain, &env.limits, row, &mut read);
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
    if conditions::horizon_ended(domain, env, holder, through, out) {
        // Let the dead deferral's stuck review take its turn first. It can
        // number the at-park and paced reminders together if it finds no wake.
        return;
    }
    if !while_idle(domain, &env.limits, holder, through, false, out) {
        changed(domain, holder);
    }
    // Numbering (or the question's pass-up) re-arms after removing the cause.
}
