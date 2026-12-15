//! A copy keeps a handed change's repair until it closes (temper/docs/design/domain/copies/offers.md, 5).
use super::{ChangeRow, Domain, Env, Limits, PendingStep, Request, change, emit};
use crate::{
    Class, CopyDue, CopyRecord, CopyRepairProgress, CopyUpdate, FinishHook, HandedOffer, LandRefusal, News, Topic,
};
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::{Decimal, Queue, Wall, bytes};

pub(crate) fn live_holder(d: &Domain, row: &ChangeRow) -> Option<u64> {
    let holder = super::handed_holder(d, row)?;
    if d.releases.contains_key(&holder) {
        return None;
    }
    let linked = d.copy(holder)?.change?;
    if linked.task != row.task || linked.landed { None } else { Some(holder) }
}

pub(crate) fn news(d: &Domain, holder: u64, class: Class, words: &[u8], out: &mut Queue<Request>) {
    if d.releases.contains_key(&holder) {
        return;
    }
    super::publish(d, Topic::Copy { holder }, News::Copy { words: crate::text::fit(words, 512, b"..."), class }, out);
}

pub(super) fn held(d: &mut Domain, row: &ChangeRow, out: &mut Queue<Request>) {
    let change::State::Held { was, hold } = &row.change.state else { return };
    let change::State::WaitingCopy { holder, head, .. } = **was else { return };
    if hold.cause != (change::Cause::Copy { holder }) {
        return;
    }
    super::copy_holdings::settle(d, holder, crate::CopyHoldingKind::Repair(row.task), out);
    if let Some(copy) = d.copies.get_mut(&holder) {
        copy.due = Some(CopyDue::Repair { change: row.task, head });
        super::copy_branch::save(copy, out);
    }
    news(
        d,
        holder,
        Class::Kept,
        &bytes::concat(&[b"Change ", Decimal::of(row.task).as_bytes(), b": ", &hold.words]),
        out,
    );
}

pub(crate) fn pin(row: &ChangeRow) -> Option<change::CopyRepairPin> {
    let repair = row.copy_landing_repair.as_ref()?;
    let change::Ask::Repair { gate, candidate, below, ref settled } = repair.handed.ask else { return None };
    Some(change::CopyRepairPin {
        number: repair.handed.number,
        head: repair.head,
        why: change::Repair::LandingAt { gate, candidate, below, settled: settled.clone() },
    })
}

/// The waiting state, evidence and waking holding are committed together.
pub(super) fn landing_wait(d: &mut Domain, since: Wall, row: &ChangeRow, number: u32, out: &mut Queue<Request>) {
    let change::State::WaitingCopy { holder, head, .. } = row.change.state else { return };
    let Some(repair) = &row.copy_landing_repair else { return };
    if repair.handed.number != number || repair.head != head || live_holder(d, row) != Some(holder) {
        return;
    }
    let number = Decimal::of(row.task);
    let line = bytes::concat(&[
        b"Repair landing gate failure on change ",
        number.as_bytes(),
        b" at ",
        &crate::commit_text(&head),
        b". ",
        &repair.words,
    ]);
    if let Some(copy) = d.copies.get_mut(&holder) {
        copy.due = Some(CopyDue::Repair { change: row.task, head });
    }
    super::copy_holdings::start(d, holder, crate::CopyHoldingKind::Repair(row.task), since, &line, out);
    news(d, holder, Class::Kept, &line, out);
}

pub(super) fn applying(d: &Domain, copy: &CopyRecord) -> Option<u32> {
    let link = copy.change?;
    if link.landed {
        return None;
    }
    let update = d.change(link.task)?.copy_update.as_ref()?;
    (update.holder == copy.task).then_some(update.number)
}

/// Offer and copy watches read the same in-flight update that owns the finish job.
pub(super) fn mark_update(previous: Option<&ChangeRow>, row: &ChangeRow, out: &mut Queue<Request>) {
    let old = if let Some(previous) = previous { update_key(previous) } else { None };
    let new = update_key(row);
    if old != new {
        if let Some((holder, _)) = old {
            super::copy_branch::marked(holder, out);
        }
        if let Some((holder, _)) = new {
            let same_holder = if let Some((previous, _)) = old { previous == holder } else { false };
            if !same_holder {
                super::copy_branch::marked(holder, out);
            }
        }
        emit(out, Request::Marked { tasks: Box::new([crate::OFFERS_SUBJECT]) });
    }
}

fn update_key(row: &ChangeRow) -> Option<(u64, u32)> {
    let update = row.copy_update.as_ref()?;
    Some((update.holder, update.number))
}

impl Domain {
    /// A chat reading itself or its linked change can see its own repair's progress.
    #[must_use]
    pub fn copy_repair_progress(&self, holder: u64, read: u64) -> Option<CopyRepairProgress> {
        let copy = self.copy(holder)?;
        let link = copy.change?;
        if link.landed || (read != holder && read != link.task) {
            return None;
        }
        if let Some(offer) = applying(self, copy) {
            return Some(CopyRepairProgress { change: link.task, offer, applying: true });
        }
        if copy.due.is_none() && copy.offer(link.offer)?.repairs?.change == link.task {
            return Some(CopyRepairProgress { change: link.task, offer: link.offer, applying: false });
        }
        None
    }

    #[must_use]
    pub fn copy_repair_brief(&self, holder: u64) -> Option<crate::BriefSource> {
        let task = self.copy(holder)?.change?.task;
        let (_, repair) = self.waiting_copy_landing(holder, task)?;
        Some(crate::BriefSource::CopyLandingRepair { holder, change: task, ask: repair.handed.number })
    }

    pub(crate) fn copy_repair_words(&self, holder: u64, task: u64, ask: u32) -> Option<Box<[u8]>> {
        let (head, repair) = self.waiting_copy_landing(holder, task)?;
        if ask != repair.handed.number {
            return None;
        }
        Some(bytes::concat(&[
            b"Repair change ",
            Decimal::of(task).as_bytes(),
            b" at branch head ",
            &crate::commit_text(&head),
            b". Repair the failures below in your copy, then deliver a repair offer for this change.\n",
            &repair.words,
        ]))
    }

    fn waiting_copy_landing(&self, holder: u64, task: u64) -> Option<(Commit, &crate::CopyLandingRepair)> {
        let row = self.change(task)?;
        let change::State::WaitingCopy { holder: owner, head, .. } = row.change.state else { return None };
        let repair = row.copy_landing_repair.as_ref()?;
        if holder != owner || live_holder(self, row) != Some(holder) || repair.head != head || row.copy_update.is_some()
        {
            return None;
        }
        Some((head, repair))
    }
}

pub(super) fn yes(d: &mut Domain, since: Wall, row: &ChangeRow, out: &mut Queue<Request>) {
    let change::State::Held { was, hold } = &row.change.state else { return };
    let change::State::WaitingCopy { holder, head, .. } = **was else { return };
    if live_holder(d, row) != Some(holder) || row.copy_update.is_some() || row.change.released.is_some() {
        return;
    }
    if hold.cause != (change::Cause::Copy { holder }) {
        return;
    }
    let Some(person) = row.person else { return };
    let person = Decimal::of(person);
    let head = crate::commit_text(&head);
    let number = Decimal::of(row.task);
    let line =
        bytes::concat(&[b"Person ", person.as_bytes(), b" asks you to repair it at ", &head, b": ", &hold.words]);
    super::copy_holdings::start(d, holder, crate::CopyHoldingKind::Repair(row.task), since, &line, out);
    news(
        d,
        holder,
        Class::Wakes,
        &bytes::concat(&[
            b"Person ",
            person.as_bytes(),
            b" asks you to repair change ",
            number.as_bytes(),
            b" at ",
            &head,
            b": ",
            &hold.words,
        ]),
        out,
    );
}

pub(crate) fn validate(d: &Domain, offer: &HandedOffer, task: u64) -> Result<CopyUpdate, LandRefusal> {
    let busy = LandRefusal::Busy { change: task };
    let way = if let Some(landing) = &offer.offer.landing {
        landing.way.as_ref()
    } else {
        offer.offer.way.as_deref().ok_or(busy.clone())?
    };
    let row = d.change(task).ok_or(busy.clone())?;
    if row.opening_way() != Some(way) {
        return Err(busy);
    }
    let repair = offer.offer.repairs.ok_or(busy.clone())?;
    if repair.change != task {
        return Err(busy);
    }
    let mut state = &row.change.state;
    if let change::State::Held { was, hold } = state
        && hold.cause == (change::Cause::Copy { holder: offer.holder })
    {
        state = was;
    }
    let change::State::WaitingCopy { holder, head, .. } = *state else {
        return Err(LandRefusal::HeadMoved { change: task });
    };
    if holder != offer.holder || repair.head != head || live_holder(d, row) != Some(holder) {
        return Err(LandRefusal::HeadMoved { change: task });
    }
    if row.copy_update.is_some() || row.frozen() {
        return Err(LandRefusal::Busy { change: task });
    }
    Ok(CopyUpdate {
        holder,
        number: offer.offer.number,
        head,
        commit: offer.offer.commit,
        base: offer.offer.base,
        hook: offer.offer.finish == FinishHook::Other,
        wake: offer.offer.wake,
        readback: false,
    })
}

pub(crate) fn accept(d: &mut Domain, env: &Env<Limits>, task: u64, update: CopyUpdate, out: &mut Queue<Request>) {
    let mut row = d.change(task).expect("validated copy repair").clone();
    let held = super::matches_held(&row.change.state);
    let holder = update.holder;
    let offer = Decimal::of(u64::from(update.number));
    let number = Decimal::of(task);
    super::copy_holdings::settle(d, holder, crate::CopyHoldingKind::Repair(task), out);
    row.copy_update = Some(Box::new(update));
    super::fence_release(d, env, &mut row, out);
    super::save_queue_change(d, env, None, row, out);
    news(
        d,
        holder,
        Class::Kept,
        &bytes::concat(&[
            b"Repair offer ",
            offer.as_bytes(),
            b" accepted; applying repair to change ",
            number.as_bytes(),
            b".",
        ]),
        out,
    );
    if held {
        decision(task, change::Decision::EndHold, out);
    } else {
        emit(out, Request::WakeProcedure { task });
    }
}

fn decision(task: u64, decision: change::Decision, out: &mut Queue<Request>) {
    emit(
        out,
        Request::ChangeDecision { task, decision, entry: None, evidence: None, close_at: None, close_refusal: None },
    );
}

/// A finish job borrows the change's writer only after its previous writers and turn have settled.
pub(super) fn drive(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    heard: &change::Heard,
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = d.change(task) else { return false };
    let Some(update) = &row.copy_update else { return false };
    if update.readback || row.frozen() {
        return false;
    }
    if live_holder(d, row) != Some(update.holder) && !finish_enrolled(row.delegate.as_ref()) {
        let mut row = row.clone();
        row.copy_update = None;
        super::save_queue_change(d, env, None, row, out);
        return false;
    }
    if let change::State::Held { hold, .. } = &row.change.state {
        if hold.cause != (change::Cause::Copy { holder: update.holder }) {
            return false;
        }
        decision(task, change::Decision::EndHold, out);
        return true;
    }
    let writer = if let Some((_, taken)) = super::change_branch_hold(d, row) { taken } else { false };
    let waiting = row.pending.is_some()
        || super::held_branch_merge(d, row)
        || d.landing_of(task).is_some()
        || heard.delegate_live
        || writer;
    decision(
        task,
        if waiting {
            change::Decision::Wait { until: None }
        } else {
            change::Decision::Delegate(change::Delegate::Finish)
        },
        out,
    );
    true
}

pub(super) fn result(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    child: u64,
    status: change::Status,
    words: &[u8],
    out: &mut Queue<Request>,
) -> bool {
    let Some(mut row) = d.change(task).cloned() else { return false };
    let Some(update) = row.copy_update.take() else { return false };
    if row.delegate != Some((child, change::Delegate::Finish)) {
        return false;
    }
    if row.frozen() || status == change::Status::Unknown || status == change::Status::Pending {
        return true;
    }
    row.delegate = None;
    row.delegate_status = change::Status::Unknown;
    row.job = None;
    let answer = if status == change::Status::Passed {
        crate::jobs::finished(words)
    } else {
        crate::jobs::Finish::Refused(if words.is_empty() {
            Box::from(b"Finish job failed".as_slice())
        } else {
            Box::from(words)
        })
    };
    match answer {
        crate::jobs::Finish::Passed(Some(commit)) if commit == update.commit => {
            row.change = change::take_pushed_head(row.change, commit, env.wall, row.direct).change;
            row.checks = Some(super::head_checks::finished(commit));
            let repair = row.copy_landing_repair.take();
            row.regate = if commit == update.head {
                match repair {
                    Some(repair) => repair.regate,
                    None => None,
                }
            } else {
                None
            };
            row.change.last_checked = None;
            row.change.last_checked_by = None;
            row.ci = None;
            row.verdicts = Box::new([]);
            row.gate_remarks = Box::new([]);
            row.ci_recheck = None;
            row.effect = change::EffectResult::None;
            row.drift = None;
            d.review_requests.remove(&task);
            // The matching lease receipt is the write record for this push.
            // No ordinary push admission advanced the watched baseline.
            super::accept_released_branch(d, env, &mut row, commit, out);
            super::record_change_head(d, env, &row, commit, out);
            super::copy_branch::repaired(d, task, &update, env.wall, out);
        }
        crate::jobs::Finish::Stale => {
            row.copy_update = Some(Box::new(CopyUpdate { readback: true, ..*update }));
        }
        crate::jobs::Finish::Refused(line) => {
            refuse(d, env, &mut row, &update, update.head, &line, out);
        }
        crate::jobs::Finish::Passed(_) | crate::jobs::Finish::Invalid => {
            refuse(d, env, &mut row, &update, update.head, b"Finish job returned no matching push receipt", out);
        }
    }
    super::fence_release(d, env, &mut row, out);
    let reheld = super::matches_held(&row.change.state);
    super::save_queue_change(d, env, None, row, out);
    if reheld {
        decision(task, change::Decision::Hold(change::Cause::Copy { holder: update.holder }), out);
    } else {
        emit(out, Request::WakeProcedure { task });
    }
    true
}

fn refuse(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut ChangeRow,
    update: &CopyUpdate,
    head: Commit,
    words: &[u8],
    out: &mut Queue<Request>,
) {
    if let Some(repair) = &row.copy_landing_repair
        && repair.head != head
    {
        row.copy_landing_repair = None;
    }
    if live_holder(d, row) == Some(update.holder) {
        let state = if let change::State::Held { was, .. } = &row.change.state { was } else { &row.change.state };
        let change::State::WaitingCopy { why, .. } = state else {
            unreachable!("an admitted copy update discharges a waiting copy repair");
        };
        row.change = change::hold_copy(row.change.clone(), update.holder, head, why.clone(), words, env.wall).change;
        held(d, row, out);
    } else if let Some(repair) = pin(row)
        && repair.head == head
    {
        // Surrender gives the failure back to repair policy after a fresh branch read.
        row.change.state = change::State::WaitingCopy { holder: update.holder, head, why: repair.why };
    } else {
        row.change = change::take_pushed_head(row.change.clone(), head, env.wall, row.direct).change;
    }
}

pub(super) fn readback(d: &mut Domain, env: &Env<Limits>, pending: &PendingStep, out: &mut Queue<Request>) -> bool {
    let Some(mut row) = d.change(pending.task).cloned() else { return false };
    let Some(update) = row.copy_update.take() else { return false };
    if !update.readback || pending.heard.cancelled {
        return false;
    }
    let head = pending.branch.unwrap_or(update.head);
    let prior = row.change.clone();
    refuse(d, env, &mut row, &update, head, b"Change moved", out);
    super::head_checks::taken(d, &mut row, &prior, &env.limits, true);
    let reheld = super::matches_held(&row.change.state);
    super::save_queue_change(d, env, None, row, out);
    if reheld {
        decision(pending.task, change::Decision::Hold(change::Cause::Copy { holder: update.holder }), out);
    } else {
        emit(out, Request::WakeProcedure { task: pending.task });
    }
    true
}

pub(super) fn surrender(d: &mut Domain, env: &Env<Limits>, task: u64, holder: u64, out: &mut Queue<Request>) {
    let Some(row) = d.change(task) else { return };
    let cause = change::Cause::Copy { holder };
    let held = if let change::State::Held { hold, .. } = &row.change.state { hold.cause == cause } else { false };
    if held {
        super::release_change(d, env, task, out);
        decision(task, change::Decision::EndHold, out);
    }
    let mut row = d.change(task).expect("surrender keeps the change").clone();
    if let change::State::WaitingCopy { holder: owner, .. } = row.change.state
        && owner == holder
    {
        if let Some(update) = &row.copy_update
            && (update.readback || !finish_enrolled(row.delegate.as_ref()))
        {
            row.copy_update = None;
            super::save_queue_change(d, env, None, row, out);
        }
        emit(out, Request::WakeProcedure { task });
    }
}

fn finish_enrolled(delegate: Option<&(u64, change::Delegate)>) -> bool {
    if let Some((_, change::Delegate::Finish)) = delegate {
        return true;
    }
    false
}
