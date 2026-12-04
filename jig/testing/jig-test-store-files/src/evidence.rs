//! Project the testing store's records into the conformance referee's evidence.
use crate::Store;
use jig_conformance::{core as conformance, referee as r};
use jig_test_connector as connector;
use jig_test_domain as root;

#[must_use]
pub fn effect_key(key: connector::Key) -> r::EffectKey {
    r::EffectKey {
        deployment: key.deployment,
        task: key.task,
        purpose: key.purpose,
        origin: match key.origin {
            connector::Purpose::Procedure => r::EffectOrigin::Procedure,
            connector::Purpose::Projection => r::EffectOrigin::Projection,
            connector::Purpose::Call { attempt, completion, position } => {
                r::EffectOrigin::Call { attempt, completion, position }
            }
        },
    }
}

fn core_row(row: &root::Record) -> Option<&jig_domain_core::Record> {
    match row {
        root::Record::Core(row) => Some(row),
        root::Record::Connector { .. } => None,
    }
}

#[must_use]
pub fn core_write(write: &root::Write) -> conformance::Write<'_> {
    match write {
        root::Write::Save(root::Record::Core(row)) => conformance::Write::Save(row),
        root::Write::Erase(root::Key::Core(key)) => conformance::Write::Erase(key.clone()),
        root::Write::Save(root::Record::Connector { .. })
        | root::Write::Erase(root::Key::Connector { .. })
        | root::Write::Output { .. }
        | root::Write::Wires => conformance::Write::Other,
        root::Write::CopySettingsRevision(_) => conformance::Write::Refresh,
        root::Write::DropHistory { task } => conformance::Write::DropHistory { task: *task },
        root::Write::DropTranscript { task } => conformance::Write::DropTranscript { task: *task },
    }
}

/// Borrow the durable core rows and translate only the test connector's facts.
#[must_use]
pub fn store_view(store: &Store, rows: bool) -> conformance::Store<'_> {
    if !rows {
        return conformance::Store {
            applied: store.applied,
            pending: store
                .pending
                .iter()
                .map(|pending| conformance::commit(pending.number, &pending.writes, core_write))
                .collect(),
            ..conformance::Store::default()
        };
    }
    let mut view = conformance::view(
        store.applied,
        store.rows.values(),
        store.pending.iter().map(|pending| (pending.number, pending.writes.as_ref())),
        core_row,
        core_write,
    );
    let snapshot = &mut view.effects;
    for (key, row) in &store.rows {
        if let root::Record::Connector { .. } = row
            && let Some(name) = naming(key, row)
        {
            snapshot.naming.push(name);
        }
    }
    for row in store.rows.values() {
        match row {
            root::Record::Connector {
                number,
                record: connector::Record::Proposal { number: proposal, effect, .. },
            } => {
                snapshot.proposals.insert(
                    *proposal,
                    (
                        *number,
                        conformance::Effect { kind: effect.kind, target: effect.target, purpose: effect.purpose },
                    ),
                );
            }
            root::Record::Connector { number, record: connector::Record::Outbox(value) } => {
                if let Some(attempt) = value.attempt {
                    snapshot.receipts.insert(r::Receipt::Outbox(*number, effect_key(value.key), attempt.number));
                    snapshot
                        .attempts
                        .insert((*number, effect_key(value.key)), (attempt.number, attempt.deadline.as_nanos()));
                }
                if value.phase == connector::EffectPhase::Held {
                    snapshot.held_effects.insert((*number, effect_key(value.key)));
                }
                snapshot.decisions.push(r::Decision {
                    projection: value.key.origin == connector::Purpose::Projection,
                    connector: *number,
                    key: effect_key(value.key),
                    kind: value.effect.kind,
                    resources: value
                        .effect
                        .resources
                        .iter()
                        .map(|resource| r::Name {
                            connector: *number,
                            path: resource.segments().iter().map(|part| part.to_vec()).collect(),
                        })
                        .collect(),
                    condition: value.effect.condition,
                    target: value.effect.target,
                    judged_state: value.effect.state,
                    accepted_by: None,
                });
            }
            root::Record::Connector { number, record: connector::Record::Made { key, .. } } => {
                snapshot.settled_effects.insert((*number, effect_key(*key)));
            }
            root::Record::Core(_) | root::Record::Connector { .. } => {}
        }
    }
    view
}

/// Project and task ownership in the testing root's durable rows.
#[must_use]
pub fn naming(key: &root::Key, record: &root::Record) -> Option<r::Naming> {
    let root::Key::Connector { key: connector_key, .. } = key else {
        let (root::Key::Core(key), root::Record::Core(record)) = (key, record) else { return None };
        return jig_conformance::core::naming::naming(key, record);
    };
    let mut project = None;
    let mut task = None;
    match connector_key {
        connector::RecordKey::SettingDefault { scope, .. }
        | connector::RecordKey::SettingChange { scope, .. }
        | connector::RecordKey::SettingReplaced { scope, .. }
        | connector::RecordKey::SettingProposal { scope, .. } => project = (*scope != 0).then_some(*scope),
        connector::RecordKey::Adoption { project: owner, .. } => project = Some(*owner),
        connector::RecordKey::Procedure(owner)
        | connector::RecordKey::ProcedureDelegateOutcome(owner)
        | connector::RecordKey::Result(owner)
        | connector::RecordKey::Task(owner)
        | connector::RecordKey::Subscription { task: owner, .. } => task = Some(*owner),
        connector::RecordKey::Outbox(key) | connector::RecordKey::Made(key) => task = Some(key.task),
        connector::RecordKey::ApplicationObject(_)
        | connector::RecordKey::ApplicationAnswer(_)
        | connector::RecordKey::Pool(_)
        | connector::RecordKey::Proposal(_) => {}
    }
    if let root::Record::Connector { record, .. } = record {
        match record {
            connector::Record::SettingDefault { scope, .. }
            | connector::Record::SettingChange { scope, .. }
            | connector::Record::SettingReplaced { scope, .. }
            | connector::Record::SettingProposal { scope, .. } => project = (*scope != 0).then_some(*scope),
            connector::Record::Proposal { project: owner_project, task: owner_task, .. }
            | connector::Record::Task { project: owner_project, task: owner_task, .. } => {
                project = Some(*owner_project);
                task = Some(*owner_task);
            }
            connector::Record::Procedure(row) => project = Some(row.project),
            connector::Record::ApplicationObject { .. }
            | connector::Record::ApplicationAnswer { .. }
            | connector::Record::ProcedureDelegateOutcome { .. }
            | connector::Record::Result { .. }
            | connector::Record::Adoption { .. }
            | connector::Record::Subscription { .. }
            | connector::Record::Pool { .. }
            | connector::Record::Outbox(_)
            | connector::Record::Made { .. } => {}
        }
    }
    (project.is_some() || task.is_some()).then(|| r::Naming {
        row: r::Row::Application(format!("{key:?}")),
        project,
        task,
        outlives: None,
    })
}
