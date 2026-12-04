//! A conversation's held questions (jig/docs/design/domain/people/held-questions.md, 4 and 5).
use crate::Limits;
use crate::domain::{Domain, task_mut};
use skein_lib::{Deadlines, Duration, Env, Wall};

pub(crate) fn arm(alarms: &mut Deadlines<(u64, u64)>, env: &Env<Limits>, key: (u64, u64), until: Wall) {
    let remaining = Duration::from_nanos(until.as_nanos().saturating_sub(env.wall.as_nanos()));
    assert!(alarms.arm(key, env.now.saturating_add(remaining)).is_ok(), "one alarm per held question line");
}

pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>, conversation: u64) {
    let id = *domain.names.get(&conversation).expect("restored conversation name");
    let row = &domain.tasks.get(id).expect("restored conversation row").record;
    for line in &row.question_lines {
        if let Some(until) = line.held_until {
            arm(&mut domain.question_hold_alarms, env, (conversation, line.message), until);
        }
    }
}

pub(crate) fn release(domain: &mut Domain, conversation: u64, question: u64) {
    let Some(row) = task_mut(domain, conversation) else { return };
    for line in &mut row.record.question_lines {
        if line.message == question && line.held_until.take().is_some() {
            domain.question_hold_alarms.cancel((conversation, question));
            super::changed(domain, conversation);
            return;
        }
    }
}

/// The caller publishes the conversation's changed decision.
pub(crate) fn clear(domain: &mut Domain, conversation: u64) {
    let id = *domain.names.get(&conversation).expect("live conversation name");
    let row = &mut domain.tasks.get_mut(id).expect("live conversation row").record;
    for line in &mut row.question_lines {
        if line.held_until.take().is_some() {
            domain.question_hold_alarms.cancel((conversation, line.message));
        }
    }
}

pub(crate) fn fire(domain: &mut Domain, env: &Env<Limits>) {
    if let Some((conversation, question)) = domain.question_hold_alarms.expire(env.now) {
        release(domain, conversation, question);
    }
}
