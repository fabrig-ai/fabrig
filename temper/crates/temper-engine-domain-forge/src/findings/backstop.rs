//! The forge's wall alarm for unheard findings (temper/docs/design/domain/finding-holdings.md, 8 and 10).
use super::{Domain, Finding, FindingState, Request};
use skein_lib::{List, Queue, Wall};

const PAGE: u32 = 32;

type Due = (Wall, u32, u32);

pub(super) fn key(row: &Finding) -> Option<Due> {
    let when = match &row.holding {
        Some(holding) => holding.due?,
        None if row.state != FindingState::Routed => Wall::EPOCH,
        None => return None,
    };
    Some((when, row.project, row.number))
}

/// The index has one key for each finding due, and is rebuilt on restore.
pub(super) fn replace(d: &mut Domain, previous: Option<Due>, next: Option<Due>) {
    if previous != next {
        if let Some(key) = previous {
            d.finding_due.remove(&key);
        }
        if let Some(key) = next {
            d.finding_due.insert(key).expect("one deadline per finding");
        }
    }
}

pub(crate) fn deadline(d: &Domain) -> Option<Wall> {
    Some(d.finding_due.first()?.0)
}

/// The root handles this page in the fire decision. Keeping its results advances
/// these keys; a second page still due is admitted in the next decision.
pub(crate) fn fire(d: &Domain, wall: Wall, out: &mut Queue<Request>) {
    match deadline(d) {
        Some(at) if at <= wall => {}
        Some(_) | None => return,
    }
    let mut findings = List::with_capacity(PAGE);
    for &(due, project, number) in &d.finding_due {
        if due > wall || findings.room() == 0 {
            break;
        }
        findings.push((project, number)).expect("due page room");
    }
    out.push(Request::FindingBackstop { findings: findings.into_boxed() });
}
