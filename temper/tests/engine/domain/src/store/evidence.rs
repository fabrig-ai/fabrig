//! Temper's forge facts for the conformance referee.
use super::Store;
use jig_conformance::{core::Effects, referee as r};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use r::EffectKey;
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain as root;
use temper_engine_domain_forge as forge;

#[must_use]
pub fn value(bytes: &[u8]) -> u64 {
    // Whole byte strings are reduced consistently at both independent boundaries.
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |n, b| (n ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}
#[must_use]
pub fn repository() -> r::Name {
    r::Name {
        connector: 0,
        path: vec![b"forge".to_vec(), b"forge.example".to_vec(), b"org".to_vec(), b"repo".to_vec()],
    }
}
pub fn parts(write: &skein_forge::api::Write) -> (u16, Vec<r::Name>, Option<u64>, u64, u64) {
    let mut name = repository();
    let (kind, condition, target, state) = match write {
        skein_forge::api::Write::Status { commit, context, check, .. } => {
            (6, None, value(format!("{context:?}:{check:?}").as_bytes()), value(commit))
        }
        skein_forge::api::Write::CreateIssue { title, body, .. } => {
            (8, None, value(format!("{title:?}:{body:?}").as_bytes()), 0)
        }
        skein_forge::api::Write::Post { number, body, .. } => {
            name.path.extend([b"issue".to_vec(), number.to_string().into_bytes()]);
            (7, None, value(body), 0)
        }
        skein_forge::api::Write::Edit { number, title, body } => {
            name.path.extend([b"issue".to_vec(), number.to_string().into_bytes()]);
            (13, None, value(format!("{title:?}:{body:?}").as_bytes()), 0)
        }
        skein_forge::api::Write::Close { number } => {
            name.path.extend([b"issue".to_vec(), number.to_string().into_bytes()]);
            (13, None, 1, 0)
        }
        skein_forge::api::Write::Merge { number, head, .. } => {
            name.path.extend([b"branch".to_vec(), b"main".to_vec()]);
            (4, Some(value(head)), *number, value(head))
        }
        skein_forge::api::Write::OpenPull { title, body, head, base } => {
            name.path.push(b"branch".to_vec());
            name.path.extend(head.split(|byte| *byte == b'/').map(<[u8]>::to_vec));
            (3, None, value(format!("{title:?}:{body:?}:{head:?}:{base:?}").as_bytes()), 0)
        }
        skein_forge::api::Write::CreateBranch { branch, commit } => {
            name.path.push(b"branch".to_vec());
            name.path.extend(branch.split(|byte| *byte == b'/').map(<[u8]>::to_vec));
            (9, None, value(commit), 0)
        }
        skein_forge::api::Write::DeleteBranch { branch } => {
            name.path.push(b"branch".to_vec());
            name.path.extend(branch.split(|byte| *byte == b'/').map(<[u8]>::to_vec));
            (15, None, 0, 0)
        }
        other => panic!("unbound forge effect {other:?}"),
    };
    (kind, vec![name], condition, target, state)
}
// Tracked work can make branch writes as well as project its issue.
fn issue_write(write: &skein_forge::api::Write) -> bool {
    matches!(
        write,
        skein_forge::api::Write::CreateIssue { .. }
            | skein_forge::api::Write::Edit { .. }
            | skein_forge::api::Write::Close { .. }
    )
}

#[must_use]
pub fn key(store: &Store, entry: &skein_forge_client::Entry) -> EffectKey {
    let first = core::CallKey { task: 0, attempt: 0, completion: 0, position: 0 };
    let last = core::CallKey { task: u64::MAX, attempt: u64::MAX, completion: u32::MAX, position: u32::MAX };
    let range = root::Key::Core(core::Key::Core(core::CoreKey::Call(first)))
        ..=root::Key::Core(core::Key::Core(core::CoreKey::Call(last)));
    let call = store.rows.range(range).find_map(|(_, row)| match row {
        root::Record::Core(core::Record::Core(core::CoreRecord::Call(row)))
            if matches!(row.part, core::CallPart::Effect { entry: number, .. } if number == entry.number) => Some(row.key),
        _ => None,
    });
    let key = EffectKey {
        deployment: [31; 16], task: entry.task, purpose: entry.number,
        origin: call.map_or_else(|| {
            let tracked = [tasks::Key::Live(entry.task), tasks::Key::Ended(entry.task)]
                .into_iter().any(|key| matches!(
                    store.rows.get(&root::Key::Core(core::Key::Tasks(key))),
                    Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task))))
                        if task.number == entry.task && task.tracked.is_some()
                ));
            if tracked && issue_write(&entry.effect.write) { r::EffectOrigin::Projection } else { r::EffectOrigin::Procedure }
        }, |call| r::EffectOrigin::Call {
            attempt: call.attempt, completion: call.completion, position: call.position,
        }),
    };
    if store.verify_connector_evidence {
        assert_eq!(key, whole_key(store, entry), "indexed effect identity");
    }
    key
}

fn whole_key(store: &Store, entry: &skein_forge_client::Entry) -> EffectKey {
    let call = store.rows.values().find_map(|row| match row {
        root::Record::Core(core::Record::Core(core::CoreRecord::Call(row))) if matches!(row.part, core::CallPart::Effect { entry: n, .. } if n == entry.number) => Some(row.key),
        _ => None,
    });
    EffectKey {
        deployment: [31; 16],
        task: entry.task,
        purpose: entry.number,
        origin: call.map_or_else(
            || {
                if issue_write(&entry.effect.write)
                    && store.rows.values().any(|record| {
                        matches!(record,
                root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task)))
                    if task.number == entry.task && task.tracked.is_some())
                    })
                {
                    r::EffectOrigin::Projection
                } else {
                    r::EffectOrigin::Procedure
                }
            },
            |call| r::EffectOrigin::Call {
                attempt: call.attempt,
                completion: call.completion,
                position: call.position,
            },
        ),
    }
}
#[derive(Clone, Default)]
pub(super) struct Evidence {
    applied: Option<u64>,
    effects: Effects,
    seen: BTreeMap<EffectKey, EffectEvidence>,
    held: BTreeMap<EffectKey, u16>,
    settled: BTreeSet<EffectKey>,
}

impl Evidence {
    pub(super) fn at(&mut self, store: &Store) -> Effects {
        if self.applied != Some(store.applied) {
            let mut effects = Effects::default();
            resolved(store, &mut effects, &mut self.seen, &mut self.held, &mut self.settled);
            self.effects = effects;
            self.applied = Some(store.applied);
        }
        self.effects.clone()
    }
}

/// Entry identity and projection ownership retained from actual durable rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct EffectEvidence {
    pub kind: u16,
    pub projection: bool,
}

/// Follow each durable entry to its named answer or connector erasure. A later
/// hold cannot relabel a key already observed as settled.
fn resolved(
    store: &Store,
    snapshot: &mut Effects,
    seen: &mut BTreeMap<EffectKey, EffectEvidence>,
    held: &mut BTreeMap<EffectKey, u16>,
    settled: &mut BTreeSet<EffectKey>,
) {
    let expected = store.verify_connector_evidence.then(|| {
        let mut expected = Effects {
            held_effects: snapshot.held_effects.clone(),
            settled_effects: snapshot.settled_effects.clone(),
            ..Effects::default()
        };
        let mut expected_seen = seen.clone();
        let mut expected_held = held.clone();
        let mut expected_settled = settled.clone();
        whole_resolved(store, &mut expected, &mut expected_seen, &mut expected_held, &mut expected_settled);
        (expected, expected_seen, expected_held, expected_settled)
    });
    let mut live = BTreeSet::new();
    let entries = root::Key::Forge(forge::Key::Entry(0))..=root::Key::Forge(forge::Key::Entry(u64::MAX));
    for (_, record) in store.rows.range(entries) {
        if let root::Record::Forge { row } = record
            && let forge::Stored::Entry { entry, held: false } = row.as_ref()
        {
            let key = key(store, entry);
            live.insert(key);
            let (kind, resources, condition, target, judged_state) = parts(&entry.effect.write);
            if let Some(attempt) = entry.attempt {
                let sent = u32::try_from(attempt.sent.as_nanos() / 1_000_000).expect("bounded attempt timestamp");
                snapshot.receipts.insert(r::Receipt::Outbox(0, key, sent));
                snapshot.attempts.insert((0, key), (sent, attempt.expires.as_nanos()));
            }
            snapshot.decisions.push(r::Decision {
                projection: key.origin == r::EffectOrigin::Projection,
                connector: 0,
                key,
                kind,
                resources,
                condition,
                target,
                judged_state,
                accepted_by: None,
            });
            let evidence = EffectEvidence {
                kind,
                projection: issue(store, key.task).is_some_and(|issue| issue.pending == Some(key.purpose)),
            };
            seen.entry(key)
                .and_modify(|old| {
                    assert_eq!(old.kind, evidence.kind, "durable entry changed kind");
                    old.projection |= evidence.projection;
                })
                .or_insert(evidence);
        }
    }
    for (&key, evidence) in seen.iter() {
        if held.contains_key(&key) || settled.contains(&key) {
            continue;
        }
        let answer = call_outcome(store, &key);
        match answer {
            Some(Some(core::effects::connector::OutboxOutcome::Held { .. })) => {
                held.insert(key, evidence.kind);
            }
            // A write past its lifetime found not made is settled too (D14).
            Some(Some(
                core::effects::connector::OutboxOutcome::Made
                | core::effects::connector::OutboxOutcome::NotMade
                | core::effects::connector::OutboxOutcome::Failed
                | core::effects::connector::OutboxOutcome::Withdrawn,
            )) => {
                settled.insert(key);
            }
            Some(None | Some(core::effects::connector::OutboxOutcome::Uncertain)) => {}
            None if live.contains(&key) => {}
            None => {
                let projection_failed = evidence.projection && issue(store, key.task).is_some_and(|issue| issue.failed);
                if projection_failed {
                    held.insert(key, evidence.kind);
                } else {
                    // A non-named connector entry has reached its terminal
                    // before its root-owned projection/procedure erases it.
                    settled.insert(key);
                }
            }
        }
    }
    snapshot.held_effects.extend(held.keys().map(|key| (0, *key)));
    snapshot.settled_effects.extend(settled.iter().map(|key| (0, *key)));
    if let Some((expected, expected_seen, expected_held, expected_settled)) = expected {
        assert_eq!(*seen, expected_seen, "indexed entry evidence");
        assert_eq!(*held, expected_held, "indexed held evidence");
        assert_eq!(*settled, expected_settled, "indexed settled evidence");
        assert_eq!(snapshot.held_effects, expected.held_effects);
        assert_eq!(snapshot.settled_effects, expected.settled_effects);
    }
}

fn issue(store: &Store, task: u64) -> Option<&forge::IssueRow> {
    let found: Option<&forge::IssueRow> = match store.rows.get(&root::Key::Forge(forge::Key::Issue(task))) {
        Some(root::Record::Forge { row }) => match row.as_ref() {
            forge::Stored::Issue(issue) if issue.goal == task => Some(issue),
            _ => None,
        },
        _ => None,
    };
    if store.verify_connector_evidence {
        let whole = store.rows.values().find_map(|record| match record {
            root::Record::Forge { row } => match row.as_ref() {
                forge::Stored::Issue(issue) if issue.goal == task => Some(issue),
                _ => None,
            },
            root::Record::Core(_) => None,
        });
        assert_eq!(
            found.map(|row| (row.pending, row.failed)),
            whole.map(|row| (row.pending, row.failed)),
            "indexed issue evidence"
        );
    }
    found
}

#[expect(clippy::option_option, reason = "a retained call without an outcome differs from no call")]
fn call_outcome(store: &Store, key: &EffectKey) -> Option<Option<core::effects::connector::OutboxOutcome>> {
    let found = if let r::EffectOrigin::Call { attempt, completion, position } = key.origin {
        let wanted = core::CallKey { task: key.task, attempt, completion, position };
        match store.rows.get(&root::Key::Core(core::Key::Core(core::CoreKey::Call(wanted)))) {
            Some(root::Record::Core(core::Record::Core(core::CoreRecord::Call(call)))) if call.key == wanted => {
                match call.part {
                    core::CallPart::Effect { entry, outcome, .. } if entry == key.purpose => Some(outcome),
                    _ => None,
                }
            }
            _ => None,
        }
    } else {
        None
    };
    if store.verify_connector_evidence {
        assert_eq!(found, whole_answer(store, key), "indexed effect outcome");
    }
    found
}

#[expect(clippy::option_option, reason = "a retained call without an outcome differs from no call")]
fn whole_answer(store: &Store, key: &EffectKey) -> Option<Option<core::effects::connector::OutboxOutcome>> {
    store.rows.values().find_map(|record| match record {
        root::Record::Core(core::Record::Core(core::CoreRecord::Call(call)))
            if call.key.task == key.task
                && key.origin
                    == (r::EffectOrigin::Call {
                        attempt: call.key.attempt,
                        completion: call.key.completion,
                        position: call.key.position,
                    }) =>
        {
            match call.part {
                core::CallPart::Effect { entry, outcome, .. } if entry == key.purpose => Some(outcome),
                _ => None,
            }
        }
        _ => None,
    })
}

fn whole_resolved(
    store: &Store,
    snapshot: &mut Effects,
    seen: &mut BTreeMap<EffectKey, EffectEvidence>,
    held: &mut BTreeMap<EffectKey, u16>,
    settled: &mut BTreeSet<EffectKey>,
) {
    let mut live = BTreeSet::new();
    for record in store.rows.values() {
        if let root::Record::Forge { row } = record
            && let forge::Stored::Entry { entry, held: false } = row.as_ref()
        {
            let key = whole_key(store, entry);
            live.insert(key);
            let evidence = EffectEvidence {
                kind: parts(&entry.effect.write).0,
                projection: store.rows.values().any(|record| {
                    matches!(record,
                    root::Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Issue(issue)
                        if issue.goal == key.task && issue.pending == Some(key.purpose)))
                }),
            };
            seen.entry(key)
                .and_modify(|old| {
                    assert_eq!(old.kind, evidence.kind, "durable entry changed kind");
                    old.projection |= evidence.projection;
                })
                .or_insert(evidence);
        }
    }
    for (&key, evidence) in seen.iter() {
        if held.contains_key(&key) || settled.contains(&key) {
            continue;
        }
        let answer = store.rows.values().find_map(|record| match record {
            root::Record::Core(core::Record::Core(core::CoreRecord::Call(call)))
                if call.key.task == key.task
                    && key.origin
                        == (r::EffectOrigin::Call {
                            attempt: call.key.attempt,
                            completion: call.key.completion,
                            position: call.key.position,
                        }) =>
            {
                match call.part {
                    core::CallPart::Effect { entry, outcome, .. } if entry == key.purpose => Some(outcome),
                    _ => None,
                }
            }
            _ => None,
        });
        match answer {
            Some(Some(core::effects::connector::OutboxOutcome::Held { .. })) => {
                held.insert(key, evidence.kind);
            }
            // A write past its lifetime found not made is settled too (D14).
            Some(Some(
                core::effects::connector::OutboxOutcome::Made
                | core::effects::connector::OutboxOutcome::NotMade
                | core::effects::connector::OutboxOutcome::Failed
                | core::effects::connector::OutboxOutcome::Withdrawn,
            )) => {
                settled.insert(key);
            }
            Some(None | Some(core::effects::connector::OutboxOutcome::Uncertain)) => {}
            None if live.contains(&key) => {}
            None => {
                let projection_failed = evidence.projection
                    && store.rows.values().any(|record| {
                        matches!(record,
                    root::Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Issue(issue)
                        if issue.goal == key.task && issue.failed))
                    });
                if projection_failed {
                    held.insert(key, evidence.kind);
                } else {
                    // A non-named connector entry has reached its terminal
                    // before its root-owned projection/procedure erases it.
                    settled.insert(key);
                }
            }
        }
    }
    snapshot.held_effects.extend(held.keys().map(|key| (0, *key)));
    snapshot.settled_effects.extend(settled.iter().map(|key| (0, *key)));
}
