//! Pages over durable indexes and delegate trees (protocol/store/loads.md, 3–4).
use super::{Failure, Spent, empty, joins, paged};
use crate::{Cursor, Store, intervals, pages};
use alloc::boxed::Box;
use core::documents::task_query::{EndedKeys, matches_root};
use jig_domain_core_vocabulary::engine::store as engine_store;
use jig_domain_core_vocabulary::tasks;
use jig_domain_core_vocabulary::{self as core, documents, reads};
use skein_lib::List;

fn owner_number(key: &core::Key) -> Result<u64, Failure> {
    match key {
        core::Key::Tasks(
            tasks::Key::EndedDelegate { task, .. }
            | tasks::Key::EndedByParty { task, .. }
            | tasks::Key::EndedByProject { task, .. }
            | tasks::Key::EndedWorkByProject { task, .. }
            | tasks::Key::EndedTrackedByProject { task, .. },
        ) => Ok(*task),
        core::Key::Tasks(tasks::Key::Update { task, .. }) => Ok(task.value()),
        core::Key::Tasks(
            tasks::Key::Live(_)
            | tasks::Key::Ended(_)
            | tasks::Key::PlacedHold(_)
            | tasks::Key::Summary(_)
            | tasks::Key::Retention { .. }
            | tasks::Key::Work(_)
            | tasks::Key::LiveCold(_)
            | tasks::Key::Stub(_)
            | tasks::Key::Ledger(_)
            | tasks::Key::Writer(_)
            | tasks::Key::Pool(_)
            | tasks::Key::PersonProposal(_)
            | tasks::Key::ClosedLedger(_)
            | tasks::Key::DecidedProposal(_)
            | tasks::Key::History { .. }
            | tasks::Key::Attempt { .. }
            | tasks::Key::Timeline { .. }
            | tasks::Key::Hold { .. }
            | tasks::Key::Activity { .. }
            | tasks::Key::Result { .. }
            | tasks::Key::Delegate { .. },
        )
        | core::Key::Core(_)
        | core::Key::People(_)
        | core::Key::Notes(_)
        | core::Key::Accounts(_) => Err(Failure::Corrupt),
    }
}

fn selection(scope: &reads::Scope) -> Option<(reads::Group, reads::Filter)> {
    match scope {
        reads::Scope::Inbox { group, filter } => Some((*group, *filter)),
        reads::Scope::TaskText { .. }
        | reads::Scope::Task { .. }
        | reads::Scope::Proposal { .. }
        | reads::Scope::Escalation { .. }
        | reads::Scope::Question { .. }
        | reads::Scope::PersonTask { .. }
        | reads::Scope::Result { .. }
        | reads::Scope::Reply { .. }
        | reads::Scope::Turn { .. }
        | reads::Scope::EndedDelegates { .. }
        | reads::Scope::Timeline { .. }
        | reads::Scope::History { .. }
        | reads::Scope::Activity { .. }
        | reads::Scope::Tasks { .. }
        | reads::Scope::Notes { .. }
        | reads::Scope::ScopedNotes { .. }
        | reads::Scope::SettingsHistory { .. }
        | reads::Scope::EndedTasks
        | reads::Scope::TaskSummaries
        | reads::Scope::Retention { .. }
        | reads::Scope::ErasureKeys { .. }
        | reads::Scope::ProposalRemains { .. }
        | reads::Scope::TaskOwnRows { .. }
        | reads::Scope::TaskRows { .. }
        | reads::Scope::Spend { .. } => None,
    }
}

fn history_root(scope: &reads::Scope) -> Option<u64> {
    match scope {
        reads::Scope::History { task, subtree: true } => Some(*task),
        reads::Scope::TaskText { .. }
        | reads::Scope::Task { .. }
        | reads::Scope::Proposal { .. }
        | reads::Scope::Escalation { .. }
        | reads::Scope::Question { .. }
        | reads::Scope::PersonTask { .. }
        | reads::Scope::Result { .. }
        | reads::Scope::Reply { .. }
        | reads::Scope::Turn { .. }
        | reads::Scope::EndedDelegates { .. }
        | reads::Scope::Timeline { .. }
        | reads::Scope::History { subtree: false, .. }
        | reads::Scope::Inbox { .. }
        | reads::Scope::Activity { .. }
        | reads::Scope::Tasks { .. }
        | reads::Scope::Notes { .. }
        | reads::Scope::ScopedNotes { .. }
        | reads::Scope::SettingsHistory { .. }
        | reads::Scope::EndedTasks
        | reads::Scope::TaskSummaries
        | reads::Scope::Retention { .. }
        | reads::Scope::ErasureKeys { .. }
        | reads::Scope::ProposalRemains { .. }
        | reads::Scope::TaskOwnRows { .. }
        | reads::Scope::TaskRows { .. }
        | reads::Scope::Spend { .. } => None,
    }
}

fn update(value: &core::Record) -> Option<tasks::Update> {
    match value {
        core::Record::Tasks(tasks::Stored::Update(update)) => Some(*update),
        core::Record::Tasks(
            tasks::Stored::Live(_)
            | tasks::Stored::Ended(_)
            | tasks::Stored::PlacedHold(_)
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

fn delegate(value: &core::Record) -> Option<tasks::Edge> {
    match value {
        core::Record::Tasks(tasks::Stored::Delegate(edge)) => Some(*edge),
        core::Record::Tasks(
            tasks::Stored::Live(_)
            | tasks::Stored::Ended(_)
            | tasks::Stored::PlacedHold(_)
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
            | tasks::Stored::Result(_)
            | tasks::Stored::EndedByParty(_)
            | tasks::Stored::EndedByProject(_)
            | tasks::Stored::EndedWorkByProject(_)
            | tasks::Stored::EndedTrackedByProject(_)
            | tasks::Stored::EndedDelegate(_)
            | tasks::Stored::Update(_),
        )
        | core::Record::Core(_)
        | core::Record::People(_)
        | core::Record::Notes(_)
        | core::Record::Accounts(_) => None,
    }
}

fn group_keeps(group: reads::Group, object: tasks::UpdateObject) -> bool {
    match group {
        reads::Group::Updates => true,
        reads::Group::Results => object == tasks::UpdateObject::Result,
        reads::Group::Replies => match object {
            tasks::UpdateObject::Result | tasks::UpdateObject::Proposal { .. } => false,
            tasks::UpdateObject::Reply { .. } => true,
        },
        reads::Group::Needs
        | reads::Group::Proposals
        | reads::Group::Escalations
        | reads::Group::Questions
        | reads::Group::Words
        | reads::Group::PersonTasks => false,
    }
}

fn proposal_update(
    store: &mut Store,
    range: &reads::Range,
    update: tasks::Update,
    number: u64,
    spent: &mut Spent,
) -> Result<Option<reads::Row>, Failure> {
    let Some((reads::Group::Updates, filter)) = selection(&range.scope) else {
        return Ok(None);
    };
    let value =
        joins::get(store, &core::Key::Tasks(tasks::Key::DecidedProposal(number)), spent)?.ok_or(Failure::Corrupt)?;
    let core::Record::Tasks(tasks::Stored::DecidedProposal(proposal)) = &value else { return Err(Failure::Corrupt) };
    if proposal.proposer != range.party
        || proposal.proposer != update.party
        || proposal.number != number
        || proposal.first() != update.task
    {
        return Err(Failure::Corrupt);
    }
    if (filter.project.is_some() && filter.project != Some(proposal.project))
        || (filter.goal.is_some() && filter.goal != Some(proposal.first()))
    {
        return Ok(None);
    }
    let proposer = documents::Proposer::Party(proposal.proposer);
    let decision = core::Key::Core(core::CoreKey::ProposalDecision { proposer, proposal: number });
    let mut row = joins::lineage(store, None, spent)?.row(value, None);
    row.related = joins::get(store, &decision, spent)?;
    row.inbox = Some(documents::Cursor::Inbox {
        task: update.task,
        object: documents::InboxObject::Proposal { proposer, number },
        at: Some(update.at),
    });
    Ok(Some(row))
}

pub(super) fn joined(
    store: &mut Store,
    range: &reads::Range,
    value: core::Record,
    spent: &mut Spent,
) -> Result<Option<reads::Row>, Failure> {
    let number = owner_number(&value.key())?;
    let selection = selection(&range.scope);
    if let Some((group, _filter)) = selection {
        let update = update(&value).ok_or(Failure::Corrupt)?;
        match update.object {
            tasks::UpdateObject::Proposal { proposal } => {
                return proposal_update(store, range, update, proposal.value(), spent);
            }
            tasks::UpdateObject::Result | tasks::UpdateObject::Reply { .. } => {}
        }
        if !group_keeps(group, update.object) {
            return Ok(None);
        }
    }
    let Some(owner) = joins::owner(store, number, spent)? else {
        if selection.is_some() {
            return Ok(None);
        }
        let Some(summary) = joins::summary(store, number)? else { return Ok(None) };
        if let reads::Scope::Tasks { query } = &range.scope
            && (!EndedKeys::summary(&summary).keeps(query) || !matches_root(query, summary.root))
        {
            return Ok(None);
        }
        return Ok(Some(joins::summary_row(value, summary)));
    };
    if let Some((_group, filter)) = selection {
        return joined_inbox(store, range, value, owner, filter, spent);
    }
    if let reads::Scope::Tasks { query } = &range.scope {
        let Some(keys) = EndedKeys::record(&owner) else { return Ok(None) };
        if !keys.keeps(query) {
            return Ok(None);
        }
    }
    let mut ancestry = joins::lineage(store, Some(&owner), spent)?;
    if let reads::Scope::Tasks { query } = &range.scope
        && !matches_root(query, ancestry.ancestors().last().copied().unwrap_or(number))
    {
        return Ok(None);
    }
    let ended_read = ended_position(store, range, &owner, spent)?;
    ancestry.links(store, &owner, spent)?;
    let mut row = ancestry.row(value, Some(owner));
    row.ended_read = ended_read;
    Ok(Some(row))
}

fn joined_inbox(
    store: &mut Store,
    range: &reads::Range,
    value: core::Record,
    owner: Box<tasks::TaskRecord>,
    filter: reads::Filter,
    spent: &mut Spent,
) -> Result<Option<reads::Row>, Failure> {
    if filter.project.is_some() && filter.project != Some(owner.project) {
        return Ok(None);
    }
    let number = owner.number;
    let ancestry = joins::lineage(store, Some(&owner), spent)?;
    if let Some(goal) = filter.goal
        && number != goal
        && !ancestry.ancestors().contains(&goal)
    {
        return Ok(None);
    }
    let update = update(&value).ok_or(Failure::Corrupt)?;
    let mut related = None;
    let (object, at) = match update.object {
        tasks::UpdateObject::Proposal { .. } => unreachable!("party proposal joined separately"),
        tasks::UpdateObject::Result => {
            (documents::InboxObject::Result { position: owner.result_position }, owner.ended_at)
        }
        tasks::UpdateObject::Reply { message, activity } => {
            related = Some(core::Key::Tasks(tasks::Key::Activity { task: number, position: activity.value() }));
            (documents::InboxObject::Reply { message: message.value() }, Some(update.at))
        }
    };
    let ended_read = ended_position(store, range, &owner, spent)?;
    let mut row = ancestry.row(value, Some(owner));
    row.related = match related {
        Some(key) => joins::get(store, &key, spent)?,
        None => None,
    };
    row.ended_read = ended_read;
    row.inbox = Some(documents::Cursor::Inbox { task: number, object, at });
    Ok(Some(row))
}

fn ended_position(
    store: &mut Store,
    range: &reads::Range,
    owner: &tasks::TaskRecord,
    spent: &mut Spent,
) -> Result<Option<u64>, Failure> {
    let position_party = match (&range.scope, owner.requester) {
        (reads::Scope::Tasks { .. }, tasks::Party::Person(requester)) => requester,
        _ => range.party,
    };
    if owner.flags.conversation
        && let tasks::Phase::Ended(_) = owner.phase
    {
        match joins::get(
            store,
            &core::Key::People(jig_domain_core_vocabulary::people::Key::EndedRead {
                task: owner.number,
                party: position_party,
            }),
            spent,
        )? {
            Some(core::Record::People(jig_domain_core_vocabulary::people::Stored::EndedRead { through, .. })) => {
                Ok(Some(through))
            }
            Some(_) => Err(Failure::Corrupt),
            None => Ok(None),
        }
    } else {
        Ok(None)
    }
}

pub(super) fn ended_delegates(
    store: &mut Store,
    range: &reads::Range,
    spent: &mut Spent,
) -> Result<engine_store::Answer, Failure> {
    let selected = intervals::scope(range.party, &range.scope).ok_or(Failure::Corrupt)?;
    paged::filtered(store, range, &selected, spent, paged::Source::Index)
}

pub(super) fn ended_tasks(
    store: &mut Store,
    range: &reads::Range,
    spent: &mut Spent,
) -> Result<engine_store::Answer, Failure> {
    let selected = intervals::scope(range.party, &range.scope).ok_or(Failure::Corrupt)?;
    paged::filtered(store, range, &selected, spent, paged::Source::Index)
}

pub(super) fn inbox(
    store: &mut Store,
    range: &reads::Range,
    spent: &mut Spent,
) -> Result<engine_store::Answer, Failure> {
    let Some(selected) = intervals::scope(range.party, &range.scope) else { return Ok(empty()) };
    paged::filtered(store, range, &selected, spent, paged::Source::Index)
}

fn contains(members: &List<tasks::Edge>, task: u64) -> bool {
    for member in members {
        if member.task == task {
            return true;
        }
    }
    false
}

fn members(store: &mut Store, root: u64) -> Result<Box<[tasks::Edge]>, Failure> {
    let cap = store.limits.core.tasks.tree_tasks;
    let mut members = List::with_capacity(cap);
    members.push(tasks::Edge { requester: root, task: root }).or(Err(Failure::Cut))?;
    for index in 0..cap {
        let Some(member) = members.get(index) else { break };
        let requester = member.task;
        let selected = [intervals::delegates(requester)];
        let mut after = None;
        for _ in 0..=cap {
            let walked = pages::reader::walk(store, &selected, after.as_ref(), cap).or(Err(Failure::Corrupt))?;
            if walked.rows.is_empty() && walked.next.is_some() {
                return Err(Failure::Cut);
            }
            for item in walked.rows {
                let record = paged::decode(store, item.row)?;
                let edge = delegate(&record).ok_or(Failure::Corrupt)?;
                if !contains(&members, edge.task) {
                    members.push(edge).or(Err(Failure::Cut))?;
                }
            }
            after = walked.next;
            if after.is_none() {
                break;
            }
        }
    }
    Ok(members.into_boxed())
}

fn resume(
    store: &mut Store,
    range: &reads::Range,
    root: u64,
    members: &[tasks::Edge],
    spent: &mut Spent,
) -> Result<usize, Failure> {
    let task = match &range.after {
        Some(reads::Position::Owner(core::Key::Tasks(
            tasks::Key::History { task, .. } | tasks::Key::Attempt { task, .. } | tasks::Key::Hold { task, .. },
        ))) => *task,
        Some(reads::Position::Owner(_) | reads::Position::Inbox { .. } | reads::Position::Timeline(_)) => {
            return Err(Failure::Corrupt);
        }
        None => return Ok(0),
    };
    for (index, member) in members.iter().enumerate() {
        if member.task != task {
            continue;
        }
        if task != root {
            let key = core::Key::Tasks(tasks::Key::Delegate { requester: member.requester, task });
            let record = joins::get(store, &key, spent)?.ok_or(Failure::Corrupt)?;
            if delegate(&record) != Some(*member) {
                return Err(Failure::Corrupt);
            }
        }
        return Ok(index);
    }
    Err(Failure::Corrupt)
}

pub(super) fn subtree_history(
    store: &mut Store,
    range: &reads::Range,
    spent: &mut Spent,
) -> Result<engine_store::Answer, Failure> {
    let root = history_root(&range.scope).ok_or(Failure::Corrupt)?;
    let members = members(store, root)?;
    let first = resume(store, range, root, &members, spent)?;
    let capacity = spent.rows.min(store.limits.store.page.bytes);
    let mut found = List::with_capacity(capacity);
    let mut last = None;
    let mut left = skein_kv::Page { rows: store.limits.joins, bytes: store.limits.store.page.bytes };
    for (index, member) in members.iter().enumerate().skip(first) {
        let task = member.task;
        let owner = match joins::owner(store, task, spent) {
            Ok(owner) => owner,
            Err(Failure::Joins) if last.is_none() => return Err(Failure::Joins),
            Err(Failure::Joins | Failure::Cut) => return Ok(paged::cut(found, last, range)),
            Err(Failure::Corrupt) => return Err(Failure::Corrupt),
        };
        let selected =
            intervals::scope(range.party, &reads::Scope::History { task, subtree: false }).ok_or(Failure::Corrupt)?;
        let after: Option<Cursor> = if index == first { paged::cursor(range, &selected)? } else { None };
        // With no owner, only the examined-key and encoded-byte room apply.
        let rows = if owner.is_some() { left.rows.min(spent.rows) } else { left.rows };
        let batch = skein_kv::Page { rows, bytes: left.bytes };
        let walked = pages::reader::walk_read(store, &selected, after.as_ref(), batch).or(Err(Failure::Corrupt))?;
        for item in walked.rows {
            paged::examined(store, &item.row, &mut left)?;
            let value = paged::decode(store, item.row)?;
            let position = reads::Position::Owner(value.key());
            if let Some(owner) = &owner {
                match joins::row(store, value, Some(owner), None, spent) {
                    Ok(row) => found.push(row).expect("bounded kept history rows"),
                    Err(Failure::Joins) if last.is_none() => return Err(Failure::Joins),
                    Err(Failure::Joins | Failure::Cut) => return Ok(paged::cut(found, last, range)),
                    Err(Failure::Corrupt) => return Err(Failure::Corrupt),
                }
            }
            last = Some(position);
        }
        if walked.next.is_some() {
            return Ok(paged::cut(found, last, range));
        }
    }
    Ok(engine_store::Answer::Rows(engine_store::Rows::Read { rows: found.into_boxed(), next: None }))
}
