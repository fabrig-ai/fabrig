//! Point loads and ended-task pages for the inline stories.
use super::{Store, core, engine, root, tasks};

pub(super) fn point(store: &Store, range: &engine::Range) -> engine::Answer {
    let key = match range {
        engine::Range::Record(key) => Some(key.clone()),
        engine::Range::Proposal { task, proposal } => {
            match store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(*task)))) {
                Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => {
                    row.proposal_rows.iter().find(|pointer| pointer.proposal == *proposal).map(|pointer| {
                        core::Key::Tasks(tasks::Key::History { task: *task, revision: pointer.revision })
                    })
                }
                _ => None,
            }
        }
        engine::Range::Start { .. }
        | engine::Range::Read(_)
        | engine::Range::Output { .. }
        | engine::Range::Window { .. }
        | engine::Range::Notes(_) => {
            unreachable!("not a point load")
        }
    };
    let record = key.and_then(|key| match store.rows.get(&root::Key::Core(key)) {
        Some(root::Record::Core(row)) => Some(row.clone()),
        _ => None,
    });
    let records: Box<[core::Record]> = match record {
        Some(row) => Box::new([row]),
        None => Box::new([]),
    };
    engine::Answer::Rows(engine::Rows::Records { records, more: false })
}

pub(super) fn page(store: &Store, range: &core::reads::Range) -> engine::Answer {
    let mut rows = Vec::new();
    for record in store.rows.values() {
        let root::Record::Core(record) = record else { continue };
        if !match &range.scope {
            core::reads::Scope::Tasks { query } => core::reads::ended::position(query, &record.key()),
            core::reads::Scope::EndedTasks
            | core::reads::Scope::TaskSummaries
            | core::reads::Scope::Retention { .. }
            | core::reads::Scope::ErasureKeys { .. }
            | core::reads::Scope::ProposalRemains { .. }
            | core::reads::Scope::TaskOwnRows { .. }
            | core::reads::Scope::TaskRows { .. }
            | core::reads::Scope::SettingsHistory { .. }
            | core::reads::Scope::TaskText { .. }
            | core::reads::Scope::Task { .. }
            | core::reads::Scope::Proposal { .. }
            | core::reads::Scope::Escalation { .. }
            | core::reads::Scope::Question { .. }
            | core::reads::Scope::PersonTask { .. }
            | core::reads::Scope::Result { .. }
            | core::reads::Scope::Reply { .. }
            | core::reads::Scope::Turn { .. }
            | core::reads::Scope::EndedDelegates { .. }
            | core::reads::Scope::History { .. }
            | core::reads::Scope::Timeline { .. }
            | core::reads::Scope::Activity { .. }
            | core::reads::Scope::Inbox { .. }
            | core::reads::Scope::Notes { .. }
            | core::reads::Scope::ScopedNotes { .. }
            | core::reads::Scope::Spend { .. } => core::reads::admits(range.party, &range.scope, &record.key()),
        } {
            continue;
        }
        let number = match (&range.scope, record) {
            (
                core::reads::Scope::Tasks { .. },
                core::Record::Tasks(
                    tasks::Stored::EndedByParty(tasks::EndedByParty { task, .. })
                    | tasks::Stored::EndedByProject(tasks::EndedByProject { task, .. }),
                ),
            ) => *task,
            (
                core::reads::Scope::TaskText { task, .. } | core::reads::Scope::Task { task },
                core::Record::Tasks(tasks::Stored::Ended(row)),
            ) if row.number == *task => *task,
            _ => continue,
        };
        let owner = store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(number))));
        let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(owner)))) = owner else {
            continue;
        };
        let value = core::reads::Row {
            value: record.clone(),
            owner: Some(owner.clone()),
            summary: None,
            ancestors: Box::new([]),
            related: None,
            unjoined: None,
            ended_read: Some(
                store
                    .rows
                    .get(&root::Key::Core(core::Key::People(jig_domain_people::Key::EndedRead {
                        party: range.party,
                        task: number,
                    })))
                    .map_or(0, |record| match record {
                        root::Record::Core(core::Record::People(jig_domain_people::Stored::EndedRead {
                            through,
                            ..
                        })) => *through,
                        root::Record::Core(_) | root::Record::Observability(_) | root::Record::Infrastructure(_) => 0,
                    }),
            ),
            linked: Box::new([]),
            inbox: None,
        };
        let key = core::reads::row_key(&value).expect("owner key");
        if range.after.as_ref().is_none_or(|after| if range.backwards { key < *after } else { key > *after }) {
            rows.push(value);
        }
    }
    rows.sort_by_key(|row| core::reads::row_key(row).expect("owner key"));
    if range.backwards {
        rows.reverse();
    }
    let more = rows.len() > skein_lib::length::usize_of(range.rows);
    rows.truncate(skein_lib::length::usize_of(range.rows));
    let next = if more { rows.last().and_then(core::reads::row_key) } else { None };
    engine::Answer::Rows(engine::Rows::Read { rows: rows.into_boxed_slice(), next })
}
