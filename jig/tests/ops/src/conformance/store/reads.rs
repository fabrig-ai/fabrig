//! Ops owner reads from its independent fake store.
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::{self as core, documents, reads};
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use std::collections::BTreeMap;
mod delegates;
pub(super) type Store = jig_fake_store::Store<root::Key, root::Record>;
fn owner(store: &Store, number: u64) -> Option<&tasks::TaskRecord> {
    for kind in [tasks::Key::Live(number), tasks::Key::Ended(number)] {
        if let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(value) | tasks::Stored::Ended(value)))) =
            store.rows.get(&root::Key::Core(core::Key::Tasks(kind)))
        {
            return Some(value);
        }
    }
    None
}

fn row(store: &Store, value: &core::Record, task: &tasks::TaskRecord) -> reads::Row {
    let related_key = match value {
        core::Record::Tasks(tasks::Stored::Activity(tasks::ActivityLine {
            line: tasks::Line::Turn { attempt, turn, .. },
            ..
        })) => core::CoreKey::Turn { task: task.number, attempt: *attempt, turn: *turn },
        core::Record::Core(_)
        | core::Record::Tasks(_)
        | core::Record::People(_)
        | core::Record::Notes(_)
        | core::Record::Accounts(_) => core::CoreKey::Terminal { task: task.number, attempt: task.attempt },
    };
    let related = store.rows.get(&root::Key::Core(core::Key::Core(related_key))).and_then(|record| match record {
        root::Record::Core(value) => Some(value.clone()),
        root::Record::Connector { .. } => None,
    });
    joined_row(store, value, task, related)
}

fn joined_row(
    store: &Store,
    value: &core::Record,
    task: &tasks::TaskRecord,
    related: Option<core::Record>,
) -> reads::Row {
    let mut ancestors = Vec::new();
    let mut linked = BTreeMap::new();
    let mut requester = task.requester;
    for _ in 0..64 {
        let tasks::Party::Task(number) = requester else { break };
        let Some(parent) = owner(store, number) else { break };
        ancestors.push(number);
        linked.insert(number, Box::new(parent.clone()));
        requester = parent.requester;
    }
    for number in task
        .dependencies
        .iter()
        .chain(task.spec.inputs.iter())
        .chain(task.references.iter())
        .chain(task.delegates.iter())
        .chain(task.result_followups().iter())
    {
        if let Some(value) = owner(store, *number) {
            linked.insert(*number, Box::new(value.clone()));
        }
    }
    reads::Row {
        value: value.clone(),
        owner: Some(Box::new(task.clone())),
        summary: None,
        ancestors: ancestors.into(),
        related,
        unjoined: None,
        ended_read: None,
        linked: linked.into_values().collect(),
        inbox: None,
    }
}

fn candidate(store: &Store, range: &reads::Range, value: &core::Record) -> Option<reads::Row> {
    match &range.scope {
        reads::Scope::TaskText { task, .. }
        | reads::Scope::Task { task }
        | reads::Scope::Result { task }
        | reads::Scope::PersonTask { task } => {
            let core::Record::Tasks(tasks::Stored::Ended(value)) = value else { return None };
            if value.number != *task {
                return None;
            }
            Some(row(store, &core::Record::Tasks(tasks::Stored::Ended(value.clone())), value))
        }
        reads::Scope::Activity { task } => {
            let core::Record::Tasks(tasks::Stored::Activity(line)) = value else { return None };
            if line.task != *task {
                return None;
            }
            Some(row(store, value, owner(store, *task)?))
        }
        reads::Scope::Reply { task, activity } => {
            let core::Record::Tasks(tasks::Stored::Activity(line)) = value else { return None };
            if line.task != *task || line.position != *activity {
                return None;
            }
            Some(row(store, value, owner(store, *task)?))
        }
        reads::Scope::Inbox {
            group: reads::Group::Updates | reads::Group::Results | reads::Group::Replies, ..
        } => candidate_update(store, range, value),

        reads::Scope::Notes { .. } | reads::Scope::ScopedNotes { .. } => {
            let core::Record::Notes(jig_domain_notes::Record::Entry(_)) = value else { return None };
            Some(unowned(value))
        }
        reads::Scope::EndedDelegates { task } => delegates::candidate(store, *task, value),
        reads::Scope::Turn { task, attempt, turn } => {
            let core::Record::Core(core::CoreRecord::Turn(line)) = value else { return None };
            if line.task != *task || line.attempt != *attempt || line.turn != *turn {
                return None;
            }
            Some(row(store, value, owner(store, *task)?))
        }
        reads::Scope::Proposal { .. }
        | reads::Scope::Escalation { .. }
        | reads::Scope::Question { .. }
        | reads::Scope::History { .. }
        | reads::Scope::Timeline { .. }
        | reads::Scope::Inbox {
            group:
                reads::Group::Needs
                | reads::Group::Proposals
                | reads::Group::Escalations
                | reads::Group::Words
                | reads::Group::Questions
                | reads::Group::PersonTasks,
            ..
        }
        | reads::Scope::SettingsHistory { .. }
        | reads::Scope::Spend { .. }
        | reads::Scope::EndedTasks
        | reads::Scope::TaskSummaries
        | reads::Scope::Retention { .. }
        | reads::Scope::ErasureKeys { .. }
        | reads::Scope::ProposalRemains { .. }
        | reads::Scope::TaskOwnRows { .. }
        | reads::Scope::TaskRows { .. }
        | reads::Scope::Tasks { .. } => None,
    }
}

fn get(store: &Store, key: core::Key) -> Option<&core::Record> {
    match store.rows.get(&root::Key::Core(key))? {
        root::Record::Core(record) => Some(record),
        root::Record::Connector { .. } => None,
    }
}

fn point(store: &Store, scope: &reads::Scope) -> Option<reads::Row> {
    let (number, key, related) = match scope {
        reads::Scope::Question { task, message } => {
            let task_row = owner(store, *task)?;
            let line = task_row.question_lines.iter().find(|line| line.message == *message)?;
            (
                *task,
                core::Key::Tasks(tasks::Key::Activity { task: *task, position: line.line }),
                line.answer.map(|answer| {
                    core::Key::Tasks(tasks::Key::Activity { task: answer.task, position: answer.position })
                }),
            )
        }
        reads::Scope::Escalation { task } => {
            let task_row = owner(store, *task)?;
            (
                *task,
                core::Key::Core(core::CoreKey::EscalationDecision {
                    task: *task,
                    revision: task_row.escalation.revision(),
                }),
                Some(core::Key::Tasks(tasks::Key::Hold { task: *task, position: task_row.hold })),
            )
        }
        reads::Scope::Proposal { proposer: documents::Proposer::Task(task), proposal } => {
            let task_row = owner(store, *task)?;
            let hint = task_row.proposal_rows.iter().find(|row| row.proposal == *proposal)?;
            (*task, core::Key::Tasks(tasks::Key::History { task: *task, revision: hint.revision }), None)
        }
        reads::Scope::TaskText { .. }
        | reads::Scope::Task { .. }
        | reads::Scope::Proposal { proposer: documents::Proposer::Party(_), .. }
        | reads::Scope::PersonTask { .. }
        | reads::Scope::Result { .. }
        | reads::Scope::Reply { .. }
        | reads::Scope::Turn { .. }
        | reads::Scope::EndedDelegates { .. }
        | reads::Scope::History { .. }
        | reads::Scope::Timeline { .. }
        | reads::Scope::Activity { .. }
        | reads::Scope::Inbox { .. }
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
        | reads::Scope::Spend { .. } => return None,
    };
    Some(joined_row(store, get(store, key)?, owner(store, number)?, related.and_then(|key| get(store, key)).cloned()))
}

fn single_page(store: &Store, range: &reads::Range) -> engine_store::Answer {
    let Some(row) = point(store, &range.scope) else {
        return engine_store::Answer::Failed(engine_store::Failure::Gone);
    };
    let key = reads::row_key(&row).expect("single row has a key");
    if let Some(after) = &range.after
        && if range.backwards { key >= *after } else { key <= *after }
    {
        return engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([]), next: None });
    }
    if range.rows == 0 || row.owned_bytes().expect("single row pricing") > range.bytes {
        return engine_store::Answer::Failed(engine_store::Failure::Busy);
    }
    engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None })
}

/// The fake transport selects durable owner rows and echoes opaque continuations.
#[must_use]
pub fn page(store: &Store, range: &reads::Range, tree_tasks: u32) -> engine_store::Answer {
    if matches!(
        range.scope,
        reads::Scope::Question { .. }
            | reads::Scope::Escalation { .. }
            | reads::Scope::Proposal { proposer: documents::Proposer::Task(_), .. }
    ) {
        return single_page(store, range);
    }
    if let reads::Scope::History { task, subtree } = range.scope {
        let Some(rows) = delegates::history(store, task, subtree, tree_tasks) else {
            return engine_store::Answer::Failed(engine_store::Failure::Busy);
        };
        return bounded_page(range, rows);
    }
    let mut ordered = BTreeMap::new();
    let bounds = index_bounds(range);
    let bounds = match bounds {
        Some((first, last)) => {
            let first = match &range.after {
                Some(reads::Position::Owner(key))
                    if root::Key::Core(key.clone()) >= first && root::Key::Core(key.clone()) <= last =>
                {
                    std::ops::Bound::Excluded(root::Key::Core(key.clone()))
                }
                Some(reads::Position::Owner(_) | reads::Position::Inbox { .. } | reads::Position::Timeline(_))
                | None => std::ops::Bound::Included(first),
            };
            (first, std::ops::Bound::Included(last))
        }
        None => (std::ops::Bound::Unbounded, std::ops::Bound::Unbounded),
    };
    let records = store.rows.range(bounds).map(|(_, value)| value);
    for record in records {
        let root::Record::Core(value) = record else { continue };
        if let Some(row) = candidate(store, range, value) {
            ordered.insert(reads::row_key(&row).expect("owner-addressed row"), row);
        }
    }
    bounded_page(range, ordered.into_values().collect())
}

fn bounded_page(range: &reads::Range, rows: Vec<reads::Row>) -> engine_store::Answer {
    let ordered: BTreeMap<_, _> = rows.into_iter().map(|row| (reads::row_key(&row).expect("row key"), row)).collect();
    let mut candidates: Vec<_> = ordered
        .into_iter()
        .filter(|(position, _)| match &range.after {
            Some(after) => {
                if range.backwards {
                    position < after
                } else {
                    position > after
                }
            }
            None => true,
        })
        .collect();
    if range.backwards {
        candidates.reverse();
    }
    let mut rows = Vec::new();
    let mut bytes = 0;
    let mut last = None;
    let mut more = false;
    for (key, row) in candidates {
        let size = row.owned_bytes().expect("owner row pricing");
        if rows.len() == range.rows as usize || size > range.bytes - bytes {
            if rows.is_empty() {
                return engine_store::Answer::Failed(engine_store::Failure::Busy);
            }
            more = true;
            break;
        }
        bytes += size;
        last = Some(key);
        rows.push(row);
    }
    engine_store::Answer::Rows(engine_store::Rows::Read { rows: rows.into(), next: if more { last } else { None } })
}

fn index_bounds(range: &reads::Range) -> Option<(root::Key, root::Key)> {
    match range.scope {
        reads::Scope::Inbox {
            group: reads::Group::Updates | reads::Group::Results | reads::Group::Replies, ..
        } => {
            let key = |at, task, object| {
                root::Key::Core(core::Key::Tasks(tasks::Key::Update {
                    party: range.party,
                    at: tasks::Newest::from_raw(at),
                    task: tasks::Newest::from_raw(task),
                    object,
                }))
            };
            Some((
                key(0, 0, tasks::UpdateObject::Result),
                key(
                    u64::MAX,
                    u64::MAX,
                    tasks::UpdateObject::Reply {
                        message: tasks::Newest::from_raw(u64::MAX),
                        activity: tasks::Newest::from_raw(u64::MAX),
                    },
                ),
            ))
        }
        reads::Scope::EndedDelegates { task } => Some(delegates::bounds(task, true)),
        reads::Scope::TaskText { .. }
        | reads::Scope::Task { .. }
        | reads::Scope::Proposal { .. }
        | reads::Scope::Escalation { .. }
        | reads::Scope::Question { .. }
        | reads::Scope::PersonTask { .. }
        | reads::Scope::Result { .. }
        | reads::Scope::Reply { .. }
        | reads::Scope::Turn { .. }
        | reads::Scope::History { .. }
        | reads::Scope::Timeline { .. }
        | reads::Scope::Activity { .. }
        | reads::Scope::Inbox {
            group:
                reads::Group::Needs
                | reads::Group::Proposals
                | reads::Group::Escalations
                | reads::Group::Words
                | reads::Group::Questions
                | reads::Group::PersonTasks,
            ..
        }
        | reads::Scope::Notes { .. }
        | reads::Scope::ScopedNotes { .. }
        | reads::Scope::SettingsHistory { .. }
        | reads::Scope::Spend { .. }
        | reads::Scope::EndedTasks
        | reads::Scope::TaskSummaries
        | reads::Scope::Retention { .. }
        | reads::Scope::ErasureKeys { .. }
        | reads::Scope::ProposalRemains { .. }
        | reads::Scope::TaskOwnRows { .. }
        | reads::Scope::TaskRows { .. }
        | reads::Scope::Tasks { .. } => None,
    }
}

fn candidate_update(store: &Store, range: &reads::Range, value: &core::Record) -> Option<reads::Row> {
    let core::Record::Tasks(tasks::Stored::Update(update)) = value else { return None };
    if update.party != range.party {
        return None;
    }
    let Some(task) = owner(store, update.task) else {
        return Some(unowned(value));
    };
    let mut value = row(store, value, task);
    let object = match update.object {
        tasks::UpdateObject::Proposal { .. } => return None,
        tasks::UpdateObject::Result => documents::InboxObject::Result { position: task.result_position },
        tasks::UpdateObject::Reply { message, activity } => {
            let record = store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Activity {
                task: update.task,
                position: activity.value(),
            })))?;
            let root::Record::Core(line) = record else { return None };
            value.related = Some(line.clone());
            documents::InboxObject::Reply { message: message.value() }
        }
    };
    value.inbox = Some(documents::Cursor::Inbox { task: task.number, object, at: Some(update.at) });
    Some(value)
}

fn unowned(value: &core::Record) -> reads::Row {
    reads::Row {
        value: value.clone(),
        owner: None,
        summary: None,
        ancestors: Box::new([]),
        related: None,
        unjoined: None,
        ended_read: None,
        linked: Box::new([]),
        inbox: None,
    }
}

/// Project durable core rows for the independent client read peer.
#[must_use]
pub(crate) fn projected_rows(store: &super::Store) -> Store {
    let mut values = Store::default();
    for row in store.rows.values() {
        match row {
            jig_ops_domain::Record::Core(record) => {
                let row = root::Record::Core(record.clone());
                values.rows.insert(row.key(), row);
            }
            jig_ops_domain::Record::Infrastructure(_) | jig_ops_domain::Record::Observability(_) => {}
        }
    }
    values.applied = store.applied;
    values
}

fn task_row(store: &Store, number: u64) -> Option<&jig_domain_tasks::TaskRecord> {
    store.rows.values().find_map(|record| match record {
        jig_test_domain::Record::Core(core::Record::Tasks(
            jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
        )) if task.number == number => Some(task.as_ref()),
        jig_test_domain::Record::Core(_) | jig_test_domain::Record::Connector { .. } => None,
    })
}

/// The independent store supplies real withdrawn proposal history too. The
/// core world's minimal read peer intentionally does not select this family.
pub(super) fn joined_page(store: &super::Store, range: &core::reads::Range, tree_tasks: u32) -> engine_store::Answer {
    let store = projected_rows(store);
    let core::reads::Scope::Proposal { proposer: core::documents::Proposer::Task(task), proposal } = range.scope else {
        return page(&store, range, tree_tasks);
    };
    let mut ordered = std::collections::BTreeMap::new();
    for record in store.rows.values() {
        let jig_test_domain::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::History(history))) = record
        else {
            continue;
        };
        let Some(kept) = &history.proposal else { continue };
        if kept.proposer != task || kept.number != proposal {
            continue;
        }
        let Some(owner) = task_row(&store, history.task) else { continue };
        let mut ancestors = Vec::new();
        let mut parent = owner.requester;
        while let jig_domain_tasks::Party::Task(number) = parent {
            assert!(!ancestors.contains(&number), "actual task ancestry is acyclic");
            ancestors.push(number);
            let Some(row) = task_row(&store, number) else { break };
            parent = row.requester;
        }
        let row = core::reads::Row {
            value: core::Record::Tasks(jig_domain_tasks::Stored::History(history.clone())),
            owner: Some(Box::new(owner.clone())),
            summary: None,
            ancestors: ancestors.into(),
            related: None,
            unjoined: None,
            ended_read: None,
            linked: Box::new([]),
            inbox: None,
        };
        ordered.insert(core::reads::row_key(&row).expect("actual history position"), row);
    }
    let mut candidates: Vec<_> = ordered
        .into_iter()
        .filter(|(position, _)| match &range.after {
            Some(after) => {
                if range.backwards {
                    position < after
                } else {
                    position > after
                }
            }
            None => true,
        })
        .collect();
    if range.backwards {
        candidates.reverse();
    }
    let mut rows = Vec::new();
    let mut bytes = 0;
    let mut last = None;
    let mut more = false;
    for (position, row) in candidates {
        let size = row.owned_bytes().expect("whole actual history row pricing");
        if rows.len() == range.rows as usize || size > range.bytes - bytes {
            if rows.is_empty() {
                return engine_store::Answer::Failed(engine_store::Failure::Busy);
            }
            more = true;
            break;
        }
        bytes += size;
        last = Some(position);
        rows.push(row);
    }
    engine_store::Answer::Rows(engine_store::Rows::Read { rows: rows.into(), next: if more { last } else { None } })
}
