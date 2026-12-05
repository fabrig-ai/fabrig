//! Route copy watch invalidations from the forge and Jig (domain/copies/following.md, 7).
use super::{Domain, forge, forge_route, store, tasks};
use temper_engine_domain_translate::copy_news;

pub(super) fn holder_moved(domain: &mut Domain, next: &tasks::RunContext) {
    if domain.forge.copy(next.task).is_none() {
        return;
    }
    let next_closed = forge::copy_closed(&next.phase, next.in_grace);
    let changed = if let Some(prior) = domain.forge.holding_task_context(next.task) {
        let prior_closed = forge::copy_closed(&prior.phase, prior.in_grace);
        !(prior_closed && next_closed)
            && (prior_closed != next_closed || prior.milestone != next.milestone || prior.requester != next.requester)
    } else {
        !next_closed
    };
    if changed {
        forge_route::marked(domain, &[forge::copy_subject(next.task), forge::OFFERS_SUBJECT]);
    }
}

pub(super) fn holder_released(domain: &mut Domain, task: u64) {
    if domain.forge.copy(task).is_some() && open(domain, task) {
        forge_route::marked(domain, &[forge::copy_subject(task), forge::OFFERS_SUBJECT]);
    }
}

pub(super) fn holder_work_moved(domain: &mut Domain, holder: u64, via: u64) {
    if let Some(copy) = domain.forge.copy(holder)
        && copy_news::started_offer(copy, via).is_some()
    {
        work_changed(domain, holder);
    }
}

pub(super) fn core_write(domain: &mut Domain, write: &store::Write) {
    if let store::Write::Erase(super::core::Key::Tasks(tasks::Key::Stub(task))) = write {
        retained_changed(domain, *task);
    } else if let store::Write::Save(super::core::Record::Tasks(tasks::Stored::Stub(row))) = write {
        retained_changed(domain, row.task);
    } else if let store::Write::Save(super::core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))) =
        write
        && domain.forge.copy(row.number).is_some()
    {
        if !forge::copy_closed(&row.phase, row.grace.is_some()) && has_released_question(row) {
            forge_route::marked(domain, &[forge::copy_subject(row.number)]);
        } else {
            forge_route::marked(domain, &[forge::CHATS_SUBJECT]);
        }
    } else if let store::Write::Save(super::core::Record::Tasks(tasks::Stored::History(row))) = write
        && let Some(amended) = &row.amendment
        && amended.before.spec.words != amended.after.spec.words
    {
        retained_changed(domain, row.task);
    }
}

/// A release publishes the live holder even when no work task moves.
fn has_released_question(row: &tasks::TaskRecord) -> bool {
    for line in &row.question_lines {
        if line.held_until.is_none() && line.answer.is_none() {
            return true;
        }
    }
    false
}

pub(super) fn forge_saved(domain: &mut Domain, record: &forge::Stored) {
    if let forge::Stored::ChangeHot(row) = record {
        task_changed(domain, row.task);
    } else if let forge::Stored::Milestone(row) = record {
        task_changed(domain, row.task);
    } else if let forge::Stored::Issue(row) = record {
        task_changed(domain, row.goal);
    } else if let forge::Stored::Red(row) = record {
        task_changed(domain, row.goal);
    } else if let forge::Stored::Decided(row) = record
        && row.answered.is_some()
    {
        work_changed(domain, row.task);
    }
}

pub(super) fn forge_erased(domain: &mut Domain, key: &forge::Key) {
    if let forge::Key::ChangeHot(task)
    | forge::Key::Milestone(task)
    | forge::Key::Issue(task)
    | forge::Key::Red { goal: task, .. } = key
    {
        task_changed(domain, *task);
    }
}

fn task_changed(domain: &mut Domain, task: u64) {
    if let Some(context) = domain.forge.procedure_context(task)
        && let Some(chat) = copy_news::following_chat(&domain.forge, context)
    {
        work_changed(domain, chat);
    } else {
        retained_changed(domain, task);
    }
}

fn retained_changed(domain: &mut Domain, task: u64) {
    for chat in domain.forge.copy_tasks() {
        if let Some(copy) = domain.forge.copy(chat)
            && copy.started(task)
        {
            work_changed(domain, chat);
        }
    }
}

fn open(domain: &Domain, chat: u64) -> bool {
    if let Some(holder) = domain.forge.holding_task_context(chat) {
        !forge::copy_closed(&holder.phase, holder.in_grace)
    } else {
        false
    }
}

pub(super) fn work_changed(domain: &mut Domain, chat: u64) {
    if domain.forge.copy(chat).is_some() && open(domain, chat) {
        forge_route::marked(domain, &[forge::copy_subject(chat)]);
    }
}
