//! The forge's shared wall alarm (temper/docs/design/domain/copies/holdings.md, 6; domain/finding-proofs.md, 9).
use super::{Domain, Finding, FindingState, Request};
use crate::{CopyHolding, CopyHoldingKind, HoldingOwner};
use skein_lib::{List, Queue, Wall};

const PAGE: u32 = 32;

type Due = (Wall, HoldingOwner);

pub(super) fn key(row: &Finding) -> Option<Due> {
    // Integrating a claim settles its holding, so only one of these can be due.
    if let Some(ask) = row.pending_ask() {
        return Some((ask.due?, HoldingOwner::Finding { project: row.project, number: row.number }));
    }
    let when = match &row.holding {
        Some(holding) => holding.due?,
        None if row.state != FindingState::Routed && row.state != FindingState::Claimed => Wall::EPOCH,
        None => return None,
    };
    Some((when, HoldingOwner::Finding { project: row.project, number: row.number }))
}

pub(crate) fn copy_key(holder: u64, kind: CopyHoldingKind, record: Option<&CopyHolding>) -> Option<Due> {
    Some((record?.holding.due?, HoldingOwner::Copy { holder, kind }))
}

/// The index has one key for each holding due, and is rebuilt on restore.
pub(crate) fn replace(d: &mut Domain, previous: Option<Due>, next: Option<Due>) {
    if previous != next {
        if let Some(key) = previous {
            d.holding_due.remove(&key);
        }
        if let Some(key) = next {
            d.holding_due.insert(key).expect("one deadline per holding");
        }
    }
}

pub(crate) fn deadline(d: &Domain) -> Option<Wall> {
    Some(d.holding_due.first()?.0)
}

/// The root handles this page in the fire decision. Keeping its results advances
/// these keys; a second page still due is admitted in the next decision.
pub(crate) fn fire(d: &Domain, wall: Wall, out: &mut Queue<Request>) {
    match deadline(d) {
        Some(at) if at <= wall => {}
        Some(_) | None => return,
    }
    let mut owners = List::with_capacity(PAGE);
    for &(due, owner) in &d.holding_due {
        if due > wall || owners.room() == 0 {
            break;
        }
        owners.push(owner).expect("due page room");
    }
    out.push(Request::HoldingBackstop { owners: owners.into_boxed() });
}
