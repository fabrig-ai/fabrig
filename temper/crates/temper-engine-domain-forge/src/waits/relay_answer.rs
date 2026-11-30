//! Step-figure bounds for answers held for message room (temper/docs/design/domain/forge/waits.md, 4, 6 and 9).
use crate::{ChangeRow, Domain, Limits, Request};
use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, Env, List, Queue, Wall, bytes};
use temper_engine_domain_forge_change as change;

pub(crate) fn bound(d: &Domain, since: Wall, advanced: Wall, figure: Duration) -> Wall {
    super::step_bound(since.max(advanced).max(d.restore_started.unwrap_or(Wall::EPOCH)), figure)
}

pub(crate) fn stall_words(step: &[u8], figure: Duration, question: u64) -> Box<[u8]> {
    let what = bytes::concat(&[b"message room to relay the answer to question ", Decimal::of(question).as_bytes()]);
    super::stalled_words(step, figure, &what, None)
}

pub(crate) fn oldest(row: &ChangeRow) -> Option<(Wall, u64)> {
    let mut oldest: Option<(Wall, u64)> = None;
    for open in &row.questions.open {
        if let change::Stands::Held { question, blocked: Some(change::Blocked { dependency: None, since }), .. } =
            open.stands
        {
            let key = (since, question);
            oldest = Some(match oldest {
                Some(previous) => previous.min(key),
                None => key,
            });
        }
    }
    oldest
}

pub(crate) fn remember_change(d: &mut Domain, row: &ChangeRow) {
    if super::change::answer_step(row).is_some() && oldest(row).is_some() {
        d.wait_reports.relay_answers.insert(row.task).expect("one room deadline per change");
    } else {
        forget_change(d, row.task);
    }
}

pub(crate) fn forget_change(d: &mut Domain, task: u64) {
    d.wait_reports.relay_answers.remove(&task);
}

fn change_bound(d: &Domain, row: &ChangeRow, figure: Duration) -> Option<(Wall, u64)> {
    if d.releases.contains_key(&row.task) {
        return None;
    }
    super::change::answer_step(row)?;
    let (since, question) = oldest(row)?;
    Some((bound(d, since, row.change.since, figure), question))
}

pub(crate) fn deadline(d: &Domain) -> Option<Wall> {
    let mut next: Option<Wall> = None;
    for task in &d.wait_reports.relay_answers {
        if let Some(row) = d.changes.get(task)
            && let Some((at, _)) = change_bound(d, row, d.landing.limits.waits.step)
        {
            next = Some(match next {
                Some(previous) => previous.min(at),
                None => at,
            });
        }
    }
    next
}

pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if d.wait_reports.relay_answers.is_empty() {
        return;
    }
    let mut due = List::with_capacity(d.wait_reports.relay_answers.len());
    let figure = env.limits.waits.step;
    for task in &d.wait_reports.relay_answers {
        if let Some(row) = d.changes.get(task)
            && let Some((at, question)) = change_bound(d, row, figure)
            && at <= env.wall
        {
            due.push((*task, question)).expect("one room expiry per change");
        }
    }
    for (task, question) in due.into_boxed() {
        let row = d.changes.get(&task).expect("due change");
        let words = stall_words(row.change.state.step_name(), figure, question);
        crate::domain::hold_relay_change(d, env, task, words, out);
    }
}
