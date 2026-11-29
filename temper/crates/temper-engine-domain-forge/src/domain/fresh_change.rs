//! A change parked on its repository's restart reads (forge/catching-up.md, 4).
use super::{Domain, Env, Limits, Request, hold_change_wait, outage, read_session, repository_reads, step_owner};
use crate::{ChangeRow, waits};
use skein_lib::{List, Queue, Wall, bytes};

impl Domain {
    pub(crate) fn change_waiting_for_fresh(&self, row: &ChangeRow) -> Option<Wall> {
        if !self.restart_reads_started {
            return None;
        }
        let since = self.restore_started?;
        if self.fresh_steps.contains_key(&row.task) && !repository_reads::change_fresh(self, row.task) {
            return Some(since);
        }
        if let Some(repositories) = self.fresh_waits.get(&row.task)
            && !repository_reads::all_fresh(self, repositories)
        {
            return Some(since);
        }
        if read_session::started(self, row.task) && !super::repository_fresh(self, row.repository) {
            return Some(since);
        }
        None
    }

    // Called only once the outage is over: the history then contains only
    // completed spans, all of which can move the bound from this start.
    pub(crate) fn fresh_change_bound(&self, row: &ChangeRow, since: Wall) -> Wall {
        let away = outage::within_wall(self, row.repository.forge, since, Wall::from_nanos(u64::MAX));
        waits::step_bound(since, self.fresh_step_figure.saturating_add(away))
    }
}

fn bound(d: &Domain, row: &ChangeRow) -> Option<Wall> {
    if d.change_outage(row) {
        return None;
    }
    waits::live_change_step(d, row)?;
    Some(d.fresh_change_bound(row, d.change_waiting_for_fresh(row)?))
}

pub(super) fn deadline(d: &Domain) -> Option<Wall> {
    d.restore_started?;
    if super::fresh_reads_in(d) {
        return None;
    }
    let mut next: Option<Wall> = None;
    for (_, row) in &d.changes {
        if let Some(at) = bound(d, row) {
            next = Some(match next {
                Some(prior) => prior.min(at),
                None => at,
            });
        }
    }
    next
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if d.restore_started.is_none() || super::fresh_reads_in(d) {
        return;
    }
    let mut due = List::with_capacity(env.limits.changes);
    for (task, row) in &d.changes {
        if let Some(at) = bound(d, row)
            && at <= env.wall
        {
            due.push(*task).expect("bounded changes");
        }
    }
    for task in due.into_boxed() {
        let row = d.changes.get(&task).expect("due change");
        let forge = skein_lib::Decimal::of(u64::from(row.repository.forge));
        let what = bytes::concat(&[b"forge ", forge.as_bytes(), b"'s fresh reads since the start"]);
        let words = waits::stalled_words(row.change.state.step_name(), d.fresh_step_figure, &what, None);
        d.fresh_steps.remove(&task);
        d.fresh_waits.remove(&task);
        d.change_due.remove(&task);
        if let Some(owner) = step_owner(d, task) {
            d.steps.remove(&owner);
            outage::forget_read(d, owner);
        }
        hold_change_wait(d, env, task, None, Some(words), out);
    }
}
