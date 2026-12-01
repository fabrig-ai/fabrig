//! Finding assignments and jig's receipts (temper/docs/design/domain/finding-holdings.md, 2–6).
use super::{Decision, Domain, Env, Holder, Limits, forge, forge_route};
use alloc::boxed::Box;
use forge::findings::{
    Finding, FindingHeard, FindingHolding, FindingState, HoldingState, holding_line, holding_subject,
};
use jig_domain_contract::{
    Up,
    settings::Roster,
    topics::{self, HoldingNews},
};
use skein_lib::{List, Queue, Wall, bytes};

mod deferral;
pub(in crate::route) use deferral::defer;

pub(super) fn task(recipient: Holder) -> Option<u64> {
    match recipient {
        Holder::Task(task) => Some(task),
        Holder::Party(_) | Holder::Role(_) => None,
    }
}

/// Start or retire an assignment, before the independent topic wake.
pub(super) fn assign(domain: &mut Domain, since: Wall, row: &mut Finding, recipient: Option<u64>) {
    let mut holding = row.holding.take().unwrap_or(FindingHolding::unassigned(since));
    if let Some((task, generation)) = holding.settle() {
        settle(domain, row.project, row.number, task, generation);
    }
    if let Some(task) = recipient {
        let generation = holding.generation.checked_add(1).expect("finding generation room");
        holding = FindingHolding {
            generation,
            holder: Some(task),
            since,
            state: HoldingState::Delivered,
            due: Some(super::backstop::next_due(since)),
            raised: false,
            heard: None,
        };
        offer(domain, task, (row.project, row.number), generation, holding_line(row));
    }
    row.holding = Some(holding);
}

pub(super) fn offer(domain: &mut Domain, task: u64, (project, number): (u32, u32), generation: u64, line: Box<[u8]>) {
    crate::route::forge_up(
        domain,
        Up::Topics(topics::Up::Hold { task, subject: holding_subject(project, number), generation, line, wakes: true }),
    );
}

pub(crate) fn settle(domain: &mut Domain, project: u32, number: u32, task: u64, generation: u64) {
    crate::route::forge_up(
        domain,
        Up::Topics(topics::Up::Settle { task, subject: holding_subject(project, number), generation }),
    );
}

/// Reassign only the holding; the caller owns the related triage or settings write.
pub(super) fn reassign(
    domain: &mut Domain,
    env: &Env<Limits>,
    (project, number): (u32, u32),
    recipient: Option<u64>,
    out: &mut Queue<forge::Request>,
) {
    let Some(mut row) = domain.forge.finding(project, number).cloned() else { return };
    assign(domain, env.wall, &mut row, recipient);
    let holding = row.holding.expect("assigned finding keeps its holding");
    domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, out);
}

/// The area's rule applies only to a new, uncleared finding.
pub(super) fn new_recipient(domain: &Domain, row: &Finding, roster: Option<&Roster>) -> Option<u64> {
    if row.state != FindingState::New || row.cleared.is_some() {
        return None;
    }
    task(super::holder(domain, row.project, row.area.as_deref(), roster))
}

pub(crate) fn notice(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    (task, subject, generation): (u64, &[u8], u64),
    news: HoldingNews,
) {
    let Some((project, number)) = finding_number(subject) else { return };
    let Some(row) = domain.forge.finding(project, number) else { return };
    let Some(mut holding) = row.holding.clone() else { return };
    if holding.holder != Some(task) || holding.generation != generation || holding.state == HoldingState::Settled {
        return;
    }
    let mut out = Queue::uncapped();
    match news {
        HoldingNews::Refused if holding.state == HoldingState::Delivered => {
            holding.state = HoldingState::Blocked;
            domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, &mut out);
        }
        HoldingNews::Heard { attempt, at }
            if holding.state == HoldingState::Delivered || holding.state == HoldingState::Blocked =>
        {
            holding.state = HoldingState::Heard { attempt, at };
            holding.due = None;
            holding.raised = false;
            domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, &mut out);
        }
        HoldingNews::Ended => {
            let _old = domain.area_tasks.remove(&task);
            let roster = super::roster(domain, env, project);
            let row = domain.forge.finding(project, number).expect("current holding");
            let recipient = after_end(domain, row, roster.as_ref(), task);
            reassign(domain, env, (project, number), recipient, &mut out);
        }
        HoldingNews::Heard { attempt, at } => {
            if let HoldingState::Deferred { .. } = &holding.state
                && holding.heard.is_none()
            {
                holding.heard = Some(FindingHeard { attempt, at });
                domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, &mut out);
            }
        }
        HoldingNews::DeferralEnded { .. } => {
            if let HoldingState::Deferred { .. } = &holding.state {
                holding.state = match holding.heard.take() {
                    Some(receipt) => HoldingState::Heard { attempt: receipt.attempt, at: receipt.at },
                    // A met entry can be numbered before jig has a receipt. Its fence supplies it.
                    None => HoldingState::Delivered,
                };
                domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, &mut out);
            }
        }
        HoldingNews::Refused | HoldingNews::Deferred { .. } | HoldingNews::DeferRefused { .. } => {}
    }
    forge_route::outputs(domain, env, decision, &mut out);
}

/// A refused holding has no jig half, so there is no holding notice at task end.
pub(crate) fn ended(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, project: u32, task: u64) {
    let _old = domain.area_tasks.remove(&task);
    let mut numbers = List::uncapped();
    for (_, row) in domain.forge.findings(project) {
        if let Some(holding) = &row.holding
            && holding.holder == Some(task)
            && holding.state == HoldingState::Blocked
        {
            numbers.push(row.number).expect("one end per blocked finding");
        }
    }
    if numbers.is_empty() {
        return;
    }
    let roster = super::roster(domain, env, project);
    let mut out = Queue::uncapped();
    for number in numbers.into_boxed() {
        let row = domain.forge.finding(project, number).expect("current holding");
        let recipient = after_end(domain, row, roster.as_ref(), task);
        reassign(domain, env, (project, number), recipient, &mut out);
    }
    forge_route::outputs(domain, env, decision, &mut out);
}

fn after_end(domain: &Domain, row: &Finding, roster: Option<&Roster>, ended: u64) -> Option<u64> {
    let next = new_recipient(domain, row, roster)?;
    if next == ended { None } else { Some(next) }
}

fn finding_number(subject: &[u8]) -> Option<(u32, u32)> {
    let tail = subject.strip_prefix(b"finding ")?;
    let split = bytes::find(tail, b"/")?;
    let project = u32::try_from(bytes::decimal(tail.get(..split)?)?).ok()?;
    let number = u32::try_from(bytes::decimal(tail.get(split.saturating_add(1)..)?)?).ok()?;
    if holding_subject(project, number).as_ref() == subject { Some((project, number)) } else { None }
}
