//! Same-step joins, each get and owned byte charged to the page (protocol/store/loads.md, 3).
use super::{Failure, Spent, point};
use crate::Store;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use jig_domain_core_vocabulary::{self as core, reads};
use skein_lib::{List, Set};

pub(super) fn as_task(value: &core::Record) -> Option<&tasks::TaskRecord> {
    match value {
        core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task)) => Some(task),
        core::Record::Tasks(
            tasks::Stored::PlacedHold(_)
            | tasks::Stored::Summary(_)
            | tasks::Stored::Retention(_)
            | tasks::Stored::Work(_)
            | tasks::Stored::LiveCold { .. }
            | tasks::Stored::Stub(_)
            | tasks::Stored::Ledger(_)
            | tasks::Stored::Writer(_)
            | tasks::Stored::Pool(_)
            | tasks::Stored::PersonProposal(_)
            | tasks::Stored::ClosedLedger(_)
            | tasks::Stored::DecidedProposal(_)
            | tasks::Stored::History(_)
            | tasks::Stored::Attempt(_)
            | tasks::Stored::Timeline(_)
            | tasks::Stored::Hold(_)
            | tasks::Stored::Activity(_)
            | tasks::Stored::Update(_)
            | tasks::Stored::Result(_)
            | tasks::Stored::EndedByParty(_)
            | tasks::Stored::EndedByProject(_)
            | tasks::Stored::EndedWorkByProject(_)
            | tasks::Stored::EndedTrackedByProject(_)
            | tasks::Stored::EndedDelegate(_)
            | tasks::Stored::Delegate(_),
        )
        | core::Record::Core(_)
        | core::Record::People(_)
        | core::Record::Notes(_)
        | core::Record::Accounts(_) => None,
    }
}

pub(super) fn get(store: &mut Store, key: &core::Key, spent: &mut Spent) -> Result<Option<core::Record>, Failure> {
    spent.joins = spent.joins.checked_sub(1).ok_or(Failure::Joins)?;
    point::record(store, key)
}

pub(super) fn owner(
    store: &mut Store,
    task: u64,
    spent: &mut Spent,
) -> Result<Option<Box<tasks::TaskRecord>>, Failure> {
    spent.joins = spent.joins.checked_sub(1).ok_or(Failure::Joins)?;
    // A miss decodes nothing, so probing live then ended needs only one
    // join's decoded-record memory, even when neither key is found.
    for key in [tasks::Key::Live(task), tasks::Key::Ended(task)] {
        let Some(record) = point::record(store, &core::Key::Tasks(key))? else { continue };
        let core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task)) = record else {
            return Err(Failure::Corrupt);
        };
        return Ok(Some(task));
    }
    Ok(None)
}

/// Ended indexes alone fall back to a summary, within the owner's one join
/// (jig/docs/design/protocol/store/retention.md, 7).
pub(super) fn summary(store: &mut Store, number: u64) -> Result<Option<Box<tasks::TaskSummary>>, Failure> {
    let Some(value) = point::record(store, &core::Key::Tasks(tasks::Key::Summary(number)))? else { return Ok(None) };
    let core::Record::Tasks(tasks::Stored::Summary(summary)) = value else { return Err(Failure::Corrupt) };
    Ok(Some(summary))
}

pub(super) fn summary_row(value: core::Record, summary: Box<tasks::TaskSummary>) -> reads::Row {
    reads::Row {
        value,
        owner: None,
        summary: Some(summary),
        ancestors: Box::new([]),
        related: None,
        unjoined: None,
        ended_read: None,
        linked: Box::new([]),
        inbox: None,
    }
}

pub(super) fn activity_row(
    value: core::Record,
    owner: &tasks::TaskRecord,
    spent: &mut Spent,
) -> Result<reads::Row, Failure> {
    let row = reads::Row {
        value,
        owner: Some(Box::new(owner.clone())),
        summary: None,
        ancestors: Box::new([]),
        related: None,
        unjoined: None,
        ended_read: None,
        linked: Box::new([]),
        inbox: None,
    };
    spent.keep(&row)?;
    Ok(row)
}

/// Requester ancestry, and the owners already read while joining it.
pub(super) struct Lineage {
    ancestors: List<u64>,
    linked: List<Box<tasks::TaskRecord>>,
    seen: Set<u64>,
}

impl Lineage {
    pub(super) fn ancestors(&self) -> &[u64] {
        self.ancestors.as_slice()
    }

    pub(super) fn links(
        &mut self,
        store: &mut Store,
        task: &tasks::TaskRecord,
        spent: &mut Spent,
    ) -> Result<(), Failure> {
        for numbers in
            [&*task.dependencies, &*task.spec.inputs, &*task.references, &*task.delegates, task.result_followups()]
        {
            for &number in numbers {
                if self.seen.insert(number).or(Err(Failure::Joins))?
                    && let Some(record) = owner(store, number, spent)?
                {
                    self.linked.push(record).or(Err(Failure::Joins))?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn row(self, value: core::Record, owner: Option<Box<tasks::TaskRecord>>) -> reads::Row {
        reads::Row {
            value,
            owner,
            summary: None,
            ancestors: self.ancestors.into_boxed(),
            related: None,
            unjoined: None,
            ended_read: None,
            linked: self.linked.into_boxed(),
            inbox: None,
        }
    }
}

pub(super) fn lineage(
    store: &mut Store,
    task: Option<&tasks::TaskRecord>,
    spent: &mut Spent,
) -> Result<Lineage, Failure> {
    let joins = if task.is_some() { spent.joins } else { 0 };
    let mut ancestry = Lineage {
        linked: List::with_capacity(joins),
        ancestors: List::with_capacity(store.limits.core.tasks.depth.min(joins)),
        seen: Set::with_capacity(joins),
    };
    if let Some(task) = task {
        let mut requester = task.requester;
        for _ in 0..store.limits.core.tasks.depth {
            let number = match requester {
                tasks::Party::Task(number) => number,
                tasks::Party::Person(_) | tasks::Party::Deployment { .. } => break,
            };
            if !ancestry.seen.insert(number).or(Err(Failure::Joins))? {
                break;
            }
            let Some(parent) = owner(store, number, spent)? else { break };
            requester = parent.requester;
            ancestry.ancestors.push(number).or(Err(Failure::Joins))?;
            ancestry.linked.push(parent).or(Err(Failure::Joins))?;
        }
    }
    Ok(ancestry)
}

pub(super) fn row(
    store: &mut Store,
    value: core::Record,
    task: Option<&tasks::TaskRecord>,
    related: Option<core::Key>,
    spent: &mut Spent,
) -> Result<reads::Row, Failure> {
    if spent.rows == 0 {
        return Err(Failure::Cut);
    }
    let mut ancestry = lineage(store, task, spent)?;
    if let Some(task) = task {
        ancestry.links(store, task, spent)?;
    }
    let mut row = ancestry.row(
        value,
        match task {
            Some(task) => Some(Box::new(task.clone())),
            None => None,
        },
    );
    row.related = match related {
        Some(key) => get(store, &key, spent)?,
        None => None,
    };
    spent.keep(&row)?;
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::{Spent, owner};
    use crate::tests::fixtures::{self, LIVE};

    #[test]
    fn live_and_missing_owner_lookups_spend_exactly_one_join() {
        const MISSING: u64 = 99;
        // One lookup must use the one available join, including on a miss.
        const LOOKUP_JOINS: u32 = 1;
        let mut store = fixtures::opened();
        fixtures::committed(&mut store, Box::new([fixtures::header(1), fixtures::save(fixtures::live_task(LIVE))]));
        for (number, present) in [(LIVE, true), (MISSING, false)] {
            let mut spent = Spent { rows: 1, bytes: u64::MAX, joins: LOOKUP_JOINS };
            let Ok(found) = owner(&mut store, number, &mut spent) else { panic!("lookup fits one join: {number}") };
            assert_eq!(found.is_some(), present, "owner {number}");
            if let Some(found) = found {
                let record = fixtures::live_task(number);
                assert_eq!(Some(found.as_ref()), super::as_task(&record), "owner joined whole");
            }
            assert_eq!(spent.joins, 0, "owner {number}");
        }
    }
}
