//! Expected chronological-history rows for a whole submitted prefix
//! (jig/docs/design/domain/tasks/history.md, 3).
use jig_domain_core::{Key, Record};
use jig_domain_tasks::{self as tasks, timeline::TimelineIndex, timeline::TimelineSeal};
use jig_test_domain as root;
use std::collections::{BTreeMap, BTreeSet};

fn key(key: tasks::Key) -> root::Key {
    root::Key::Core(Key::Tasks(key))
}

/// The mirror expands the typed facts, without reading the committed index.
pub(super) fn apply(rows: &mut BTreeMap<root::Key, root::Record>, commit: u64, writes: &[root::Write]) {
    let mut invalidated = BTreeMap::new();
    let mut dropped = BTreeSet::new();
    for write in writes {
        match write {
            root::Write::Save(root::Record::Core(Record::Tasks(tasks::Stored::Timeline(fact)))) => {
                let event = &fact.event;
                for address in std::iter::once(event.task.task).chain(fact.also.iter().copied()) {
                    let index =
                        TimelineIndex { address, at: event.at, source: event.task.task, number: event.number, commit };
                    let row = root::Record::Core(Record::Tasks(tasks::Stored::TimelineIndex(index)));
                    rows.insert(row.key(), row);
                }
            }
            root::Write::Erase(at @ root::Key::Core(Key::Tasks(tasks::Key::Timeline { .. }))) => {
                if let Some(root::Record::Core(Record::Tasks(tasks::Stored::Timeline(fact)))) = rows.get(at) {
                    let at = fact.event.at;
                    let source = fact.event.task.task;
                    let number = fact.event.number;
                    let addresses = fact.also.clone();
                    for address in std::iter::once(source).chain(addresses) {
                        let index = tasks::Stored::TimelineIndex(TimelineIndex { address, at, source, number, commit });
                        rows.remove(&key(index.key()));
                        invalidated.entry(address).or_insert(false);
                    }
                }
            }
            root::Write::Save(root::Record::Core(Record::Tasks(tasks::Stored::TimelineSeal(seal)))) => {
                *invalidated.entry(seal.task).or_insert(false) |= seal.hidden;
            }
            root::Write::Erase(root::Key::Core(Key::Tasks(tasks::Key::TimelineSeal(task)))) => {
                dropped.insert(*task);
            }
            _ => {}
        }
    }
    for (task, hide) in invalidated {
        if dropped.contains(&task) {
            continue;
        }
        let at = key(tasks::Key::TimelineSeal(task));
        let hidden = match rows.get(&at) {
            Some(root::Record::Core(Record::Tasks(tasks::Stored::TimelineSeal(row)))) => hide || row.hidden,
            Some(_) => unreachable!("timeline seal key"),
            None if hide
                || rows.contains_key(&key(tasks::Key::Live(task)))
                || rows.contains_key(&key(tasks::Key::Ended(task))) =>
            {
                hide
            }
            None => continue,
        };
        let seal = TimelineSeal { task, epoch: commit, hidden };
        rows.insert(at, root::Record::Core(Record::Tasks(tasks::Stored::TimelineSeal(seal))));
    }
}
