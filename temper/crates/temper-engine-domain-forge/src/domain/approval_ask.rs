//! Rule approvals at a direct change's own head (temper/docs/design/domain/forge/change/direct.md, 5).
use super::{Domain, Env, Limits, Request, change, emit, save_change, save_queue_change, wake_after_turn};
use crate::{
    ApprovalDecline, ApprovalKey, ChangeRow, DirectApprovals, OwnerAsk, OwnerAskEnd, PanelApproval, RuleApprovalAsk,
    RuleSignOff, SignOff,
};
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::{List, Queue, Wall, bytes::concat};

pub(super) fn wait(
    d: &Domain,
    env: &Env<Limits>,
    row: &ChangeRow,
    observed: Option<Commit>,
    stepped: &mut change::Stepped,
) -> Box<[PanelApproval]> {
    if !row.direct || row.change.last_head != observed {
        return Box::new([]);
    }
    let (Some(head), choice) = (observed, &stepped.decision) else { return Box::new([]) };
    let waits_for_owner = if let change::Decision::WaitForOwner { .. } = choice {
        true
    } else if let change::Decision::Ready | change::Decision::Wait { .. } = choice {
        false
    } else {
        return Box::new([]);
    };
    let short = d.short_approvals(row);
    if short.is_empty() {
        return short;
    }
    match stepped.change.state {
        change::State::Queued { .. } | change::State::Ready { .. } | change::State::First { .. } => {}
        change::State::Gating { .. } if waits_for_owner => return short,
        change::State::Taking { .. }
        | change::State::Producing { .. }
        | change::State::Opening { .. }
        | change::State::Recreating { .. }
        | change::State::Reopening { .. }
        | change::State::Checking { .. }
        | change::State::Judging { .. }
        | change::State::Gating { .. }
        | change::State::Preparing { .. }
        | change::State::CancellingGates { .. }
        | change::State::Updating { .. }
        | change::State::WaitingProducer { .. }
        | change::State::Resolving { .. }
        | change::State::WaitingCopy { .. }
        | change::State::Repairing { .. }
        | change::State::Landing { .. }
        | change::State::Landed { .. }
        | change::State::NoChange { .. }
        | change::State::Ended
        | change::State::Held { .. }
        | change::State::Red { .. }
        | change::State::Cleared { .. }
        | change::State::Uncleared { .. } => return Box::new([]),
    }
    if let change::State::First { ready_since, .. } = stepped.change.state {
        stepped.change.state = change::State::Queued { head, ready_since };
    } else if let change::State::Ready { .. } = stepped.change.state {
        stepped.change.state = if let change::State::Gating { .. } = row.change.state {
            row.change.state.clone()
        } else {
            change::State::Gating { head, asked: Box::new([]) }
        };
    }
    stepped.change.owns_turn = false;
    if !waits_for_owner {
        let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.queue_window.as_nanos()));
        stepped.decision = change::Decision::Wait { until: Some(until) };
    }
    short
}

/// A rule can cease to cover this head even while its question is open.
pub(super) fn reconcile(d: &Domain, row: &mut ChangeRow, out: &mut Queue<Request>) {
    let Some(approvals) = &row.direct_approvals else { return };
    if approvals.asks.is_empty() || row.change.last_head != Some(approvals.head) {
        return;
    }
    let short = d.short_approvals(row);
    let mut asks = List::uncapped();
    for entry in &approvals.asks {
        let mut still_short = false;
        for approval in &short {
            still_short |= key(approval) == entry.key;
        }
        if still_short {
            asks.push(*entry).expect("bounded rule approvals");
        } else {
            emit(
                out,
                Request::WithdrawOwnerAsk {
                    change: row.task,
                    task: entry.ask.task,
                    reason: Box::from(b"the rule no longer needs its approval at this head".as_slice()),
                },
            );
        }
    }
    row.direct_approvals.as_mut().expect("direct approval log").asks = asks.into_boxed();
}

pub(super) fn ask(row: &ChangeRow, short: &[PanelApproval], out: &mut Queue<Request>) {
    let Some(head) = row.change.last_head else { return };
    for approval in short {
        let key = key(approval);
        if let Some(approvals) = &row.direct_approvals
            && approvals.asking(key)
        {
            continue;
        }
        emit(out, Request::RuleApproval { task: row.task, head, key, people: approval.required });
    }
}

fn key(approval: &PanelApproval) -> ApprovalKey {
    ApprovalKey { scope: approval.scope, rule: approval.rule, role: approval.role }
}

pub(super) fn link(d: &mut Domain, change: u64, key: ApprovalKey, ask: OwnerAsk, out: &mut Queue<Request>) {
    let Some(row) = d.changes.get_mut(&change) else { return };
    if !row.direct || row.frozen() || row.change.last_head != Some(ask.head) {
        return;
    }
    let approvals =
        row.direct_approvals.get_or_insert(Box::new(DirectApprovals { head: ask.head, ..DirectApprovals::default() }));
    if approvals.asking(key) {
        return;
    }
    let mut asks = List::uncapped();
    for entry in &approvals.asks {
        asks.push(*entry).expect("bounded rule approvals");
    }
    asks.push(RuleApprovalAsk { key, ask }).expect("one ask per rule approval");
    approvals.asks = asks.into_boxed();
    let row = row.clone();
    save_change(d, out, row);
}

pub(super) fn ended(
    d: &mut Domain,
    env: &Env<Limits>,
    change: u64,
    task: u64,
    end: OwnerAskEnd,
    out: &mut Queue<Request>,
) {
    let Some(mut row) = d.changes.get(&change).cloned() else { return };
    if row.frozen() || !row.direct {
        return;
    }
    let before = crate::panel::ready(&row);
    let owned = row.change.owns_turn;
    let Some(approvals) = &mut row.direct_approvals else { return };
    let Some(entry) = approvals.asked(task) else { return };
    if row.change.last_head != Some(entry.ask.head) {
        return;
    }
    let mut asks = List::uncapped();
    for other in &approvals.asks {
        if other.ask.task != task {
            asks.push(*other).expect("bounded rule approvals");
        }
    }
    approvals.asks = asks.into_boxed();
    match end {
        OwnerAskEnd::Cancelled => {}
        OwnerAskEnd::Approved { by, at } => {
            if !approvals.approved(entry.key, entry.ask.head, by) {
                let mut signed = List::uncapped();
                for prior in &approvals.signed {
                    signed.push(*prior).expect("bounded sign-offs");
                }
                signed
                    .push(RuleSignOff { key: entry.key, signed: SignOff { person: by, head: entry.ask.head, at } })
                    .expect("one sign-off per accepted answer");
                approvals.signed = signed.into_boxed();
            }
        }
        OwnerAskEnd::Declined { words } => {
            approvals.decline = Some(ApprovalDecline { key: entry.key, words: crate::owner_words(&words) });
            withdraw(change, approvals, b"a person asked for changes to its landing", out);
            let repair =
                change::State::Repairing { requested: false, why: change::Repair::Approval { head: entry.ask.head } };
            if let change::State::Held { was, .. } = &mut row.change.state {
                **was = repair;
            } else {
                row.change.state = repair;
            }
            row.change.owns_turn = false;
        }
    }
    wake_after_turn(d, &row, owned);
    save_queue_change(d, env, before, row, out);
    d.procedure_wakes.insert(change, true).expect("one pending wake per change");
}

pub(super) fn withdraw_if_superseded(row: &mut ChangeRow, out: &mut Queue<Request>) -> bool {
    let frozen = row.frozen();
    let Some(approvals) = &mut row.direct_approvals else { return false };
    if row.change.last_head != Some(approvals.head) {
        withdraw(row.task, approvals, &new_head(row.change.last_head), out);
        row.direct_approvals = None;
    } else if frozen && !approvals.asks.is_empty() {
        withdraw(row.task, approvals, b"its change ended", out);
    } else {
        return false;
    }
    true
}

pub(crate) fn new_head(head: Option<Commit>) -> Box<[u8]> {
    if let Some(head) = head {
        let text = crate::commit_text(&head);
        return concat(&[b"its change has a new head, ", text.get(..12).expect("full commit")]);
    }
    Box::from(b"its change no longer has that head".as_slice())
}

fn withdraw(change: u64, approvals: &mut DirectApprovals, reason: &[u8], out: &mut Queue<Request>) {
    for entry in &approvals.asks {
        emit(out, Request::WithdrawOwnerAsk { change, task: entry.ask.task, reason: Box::from(reason) });
    }
    approvals.asks = Box::new([]);
}
