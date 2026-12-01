//! Byte-for-byte history, with registry, job and startup differences named.
//! Live task puts use the current layout (`jig/docs/design/protocol/store/layouts.md`, 4).
use super::{Maps, Wall};
use crate::referee::durable::MapReader;
use jig_domain_authority::Executor;
use jig_domain_core::{Key, WaitKind};
use jig_domain_tasks as tasks;
use jig_protocol_store::{codec, keys, tasks_v13 as wire};
use skein_lib::Reader;
use wire::Record as _;
/// Every key is compared; exceptions are enumerated and checked, never removed silently.
pub(super) fn history(before: &Maps, after: &Maps, upgrade_started: Wall, delegation: &RestartDelegation) {
    assert_eq!(after.active, before.active + 1, "one whole copied generation");
    assert_eq!(before.secrets, after.secrets, "every secret record preserved");
    let registry = crate::upgrade::registry_upgrade(before, after);
    let mut registry_seen = std::collections::BTreeSet::new();
    let keys: std::collections::BTreeSet<_> = before.store.keys().chain(after.store.keys()).collect();
    let mut source = MapReader::new(&before.store);
    let mut target = MapReader::new(&after.store);
    let mut release = chat_release(before, after, &mut source, &mut target, upgrade_started);
    let mut allowed = Vec::new();
    for key in keys {
        let old = before.store.get(key);
        let new = after.store.get(key);
        if old == new {
            continue;
        }
        if release.remove(key) {
            allowed.push("the stock copy chat's release");
            continue;
        }
        if registry.contains(key) {
            registry_seen.insert(key.clone());
            continue;
        }
        let named = keys::decode(key);
        if let Some(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)) = named {
            let mut expected =
                Maps::read_deployment(&mut source).unwrap_or_else(|problem| panic!("old header: {problem}"));
            let found = Maps::read_deployment(&mut target).unwrap_or_else(|problem| panic!("new header: {problem}"));
            assert!(found.commits > expected.commits, "upgrade commits carry on");
            expected.commits = found.commits;
            allowed.push("registry, job, restore and wires commit position");
            if expected.wait_floors.is_none() {
                // Only jig's own kinds acquire floors at startup (waits.md, 7).
                for kind in [
                    WaitKind::Party,
                    WaitKind::Question,
                    WaitKind::Dependency,
                    WaitKind::Resource,
                    WaitKind::Account,
                    WaitKind::Host,
                    WaitKind::Delegate,
                    WaitKind::News,
                ] {
                    let at = found.wait_floor(kind).unwrap_or_else(|| panic!("missing startup floor for {kind:?}"));
                    assert!(at >= upgrade_started, "{kind:?} floor {at:?} precedes upgrade start {upgrade_started:?}");
                    assert!(expected.set_wait_floor(kind, at));
                }
                allowed.push("wait floors set at the upgrade's first start");
            }
            assert_eq!(found, expected, "all other header fields, including any previously kept floors, preserved");
        } else if let Some(Key::Tasks(tasks::Key::Live(task))) = named
            && live_layout(before, after, &mut source, &registry, key, task)
        {
            allowed.push("startup wrote the unchanged hot part of a task with widened delegation at its new layout");
        } else {
            let own = jig_protocol_store::keys::decode_own(key);
            if own == Some(jig_protocol_store::keys::Own::Wires) {
                use jig_protocol_store::component_v3::{CEILINGS, Record as _, Wires};
                let mut expected =
                    Wires::decode(&CEILINGS, &mut skein_lib::Reader::new(old.expect("wires kept"))).expect("old wires");
                let found = Wires::decode(&CEILINGS, &mut skein_lib::Reader::new(new.expect("wires kept")))
                    .expect("current wires");
                let mut seen = false;
                for wire in expected.wires.iter_mut() {
                    if wire.name.as_ref() == b"jig-worker-wire" {
                        let current = u32::from(jig_protocol_worker_wire::VERSION);
                        if wire.version != current {
                            assert_eq!(wire.version, 21, "the kept image's worker wire");
                            wire.version = current;
                        }
                        seen = true;
                    } else if wire.name.as_ref() == b"smith-transcript" && wire.version != 8 {
                        assert_eq!(wire.version, 7, "the kept image's transcript");
                        wire.version = 8;
                    } else if wire.name.as_ref() == b"temper-host-tools" {
                        let current = u32::from(temper_engine_smith::wire::VERSION);
                        if wire.version != current {
                            assert_eq!(wire.version, 17, "the kept image's host tools");
                            wire.version = current;
                        }
                    }
                }
                assert!(seen, "the worker wire is kept");
                assert_eq!(found, expected, "only the named startup wire versions move");
                allowed.push("startup's current worker wire, transcript and host tools");
            } else if matches!(own, Some(jig_protocol_store::keys::Own::Opening(_))) {
                assert!(old.is_some() && new.is_none(), "the start's wires clear the previous worker opening");
                allowed.push("wires cleared the previous worker opening");
            } else if let Some(Key::Tasks(tasks::Key::LiveCold(task))) = named
                && delegation.brought_row(&mut source, task, old.map(Vec::as_slice), new.map(Vec::as_slice))
            {
                allowed.push("startup appended release-brought executors to a live task's cold authority");
            } else {
                panic!("unlisted history difference key {key:02x?}: {named:?}, {own:?}");
            }
        }
    }
    assert!(release.is_empty(), "every expected release row changed");
    assert_eq!(registry_seen, registry, "only the named current layouts, their texts and jobs' done rows change");
    eprintln!("upgrade history allowed: {allowed:?}");
}

/// Bringing delegation writes both parts. The cold change is checked separately;
/// the hot put only re-encodes its fields, including `Word.each = false` for old words.
fn live_layout(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    registry: &std::collections::BTreeSet<Vec<u8>>,
    key: &[u8],
    task: u64,
) -> bool {
    let cold = keys::encode(&Key::Tasks(tasks::Key::LiveCold(task)), 64).expect("cold task key");
    let (Some(old_cold), Some(new_cold)) = (before.store.get(cold.as_ref()), after.store.get(cold.as_ref())) else {
        return false;
    };
    if old_cold == new_cold {
        return false;
    }
    let (Some(old), Some(new)) = (before.store.get(key), after.store.get(key)) else { return false };
    let family = crate::upgrade::CURRENT_SETS
        .sets
        .iter()
        .flat_map(|set| set.families)
        .find(|f| f.name == "jig-store-tasks")
        .expect("task family");
    let ty = family
        .types
        .iter()
        .find(|ty| ty.keys.iter().any(|range| range.from <= key && key < range.to))
        .expect("live task value type");
    let layout = |id| {
        keys::encode_own(&keys::Own::Layout { family: family.name.into(), number: ty.number, id }, 1024)
            .expect("task layout key")
    };
    let (Some(old_id), Some(new_id)) = (Reader::new(old).u16(), Reader::new(new).u16()) else { return false };
    let new_layout = layout(new_id);
    if !before.store.contains_key(layout(old_id).as_ref())
        || before.store.contains_key(new_layout.as_ref())
        || !registry.contains(new_layout.as_ref())
    {
        return false;
    }
    let mut expected = source.serving(key).expect("source live task converts");
    expected[..2].copy_from_slice(&new_id.to_be_bytes());
    assert!(new.as_slice() == expected.as_ref(), "live task {task} retains every field after layout conversion");
    true
}

/// Release the new stock instructions, holding the source's charter for live tasks.
fn chat_release(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    upgrade_started: Wall,
) -> std::collections::BTreeSet<Vec<u8>> {
    use jig_domain_core::{CoreKey, Key, settings};
    use jig_protocol_store::{keys, settings_v3 as wire};
    use skein_codec::Record;
    use skein_lib::Reader;
    let charter_number = temper_engine_domain::room::COPY_CHAT_CHARTER;
    let key = |setting| keys::encode(&Key::Core(CoreKey::Settings(setting)), 64).expect("settings key").into_vec();
    let default = key(settings::Key::Default(settings::Setting::Charter(charter_number)));
    if before.store.get(&default) == after.store.get(&default) {
        return std::collections::BTreeSet::new();
    }
    let old = source.serving(&default).expect("stock release row");
    let mut expected = wire::Default::decode(&wire::CEILINGS, &mut Reader::new(&old)).expect("stock charter default");
    let previous = expected.revision;
    let newest = previous.checked_add(1).expect("one release revision");
    let wire::Value::Charter(charter) = &mut expected.value else { panic!("charter default") };
    assert_eq!(charter.number, charter_number);
    let engine = temper_playground::documents::settings::configuration(&temper_playground::stories::A.configuration());
    let stock = temper_engine_service::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes);
    let copy_chat = stock.charters.iter().find(|charter| charter.number == charter_number).expect("stock copy chat");
    let instructions = &copy_chat.policy.instructions;
    assert_ne!(&charter.policy.instructions, instructions);
    charter.policy.instructions.clone_from(instructions);
    expected.revision = newest;
    let bytes = target.serving(&default).expect("stock release row");
    assert!(
        wire::Default::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("released charter default") == expected,
        "only the stock copy chat's instructions and revision change"
    );

    let kept = key(settings::Key::Charter { charter: charter_number, revision: previous });
    assert!(!before.store.contains_key(&kept), "the prior default was not archived yet");
    let limits = crate::stories::playground::codec();
    let names = jig_protocol_store::codec::names(&engine.llm.models());
    let settings::Record::Default { default: old, .. } = jig_protocol_store::codec::settings::decode(
        &settings::Key::Default(settings::Setting::Charter(charter_number)),
        &old,
        &limits.settings,
        &names,
    )
    .expect("the source charter decodes") else {
        panic!("source charter default")
    };
    let settings::Value::Charter(old) = old.value else { panic!("source charter") };
    let models = source_models(before, source, &limits.settings, &names);
    let resolved = settings::charters::resolved(&old, &models, &engine.limits.core).expect("resolved source charter");
    let bytes = target.serving(&kept).expect("stock release row");
    let settings::Record::Charter { value, .. } = jig_protocol_store::codec::settings::decode(
        &settings::Key::Charter { charter: charter_number, revision: previous },
        &bytes,
        &limits.settings,
        &names,
    )
    .expect("the prior charter version decodes") else {
        panic!("archived charter version")
    };
    assert!(
        value.overlay.is_none() && value.charter.as_deref() == Some(&resolved),
        "the old resolved charter is kept whole"
    );

    let held = key(settings::Key::Held(newest));
    assert!(!before.store.contains_key(&held), "the release is a new head");
    let bytes = target.serving(&held).expect("stock release row");
    let revision = wire::Revision::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("held release revision");
    assert_eq!((revision.head.number, revision.head.against), (newest, previous));
    assert_eq!(revision.head.by, wire::Decider::Release);
    assert!(revision.head.at >= upgrade_started.as_nanos(), "released during startup");
    assert!(revision.head.proposal.is_none() && !revision.head.moved);
    let settings::Record::Revision { revision: recorded, .. } =
        jig_protocol_store::codec::settings::decode(&settings::Key::Held(newest), &bytes, &limits.settings, &names)
            .expect("structured release revision")
    else {
        panic!("release revision")
    };
    let [item] = recorded.items.as_ref() else { panic!("the stock chat is the only release item") };
    assert_eq!(item.setting, settings::Setting::Charter(charter_number));
    let mut new = old;
    new.policy.instructions.clone_from(instructions);
    assert!(item.edit == settings::Edit::Set(settings::Value::Charter(new)), "release records the new stock chat");
    assert_eq!(item.replaced, settings::Replaced::Default);
    assert!(recorded.applications.is_empty(), "no application overrides change");
    std::collections::BTreeSet::from([default, kept, held])
}

fn source_models(
    before: &Maps,
    source: &mut MapReader<'_>,
    limits: &jig_protocol_store::settings_v3::Limits,
    names: &[jig_domain_core::settings::ModelName],
) -> Vec<jig_domain_core::settings::CatalogueModel> {
    use jig_domain_core::{CoreKey, Key, settings};
    use jig_protocol_store::{codec, keys};
    let mut defaults = std::collections::BTreeMap::new();
    let mut changes = std::collections::BTreeMap::new();
    for key in before.store.keys() {
        let Some(Key::Core(CoreKey::Settings(
            setting @ (settings::Key::Default(settings::Setting::Model(number))
            | settings::Key::Changed(settings::Setting::Model(number))),
        ))) = keys::decode(key)
        else {
            continue;
        };
        let bytes = source.serving(key).expect("source model row");
        match codec::settings::decode(&setting, &bytes, limits, names).expect("source model setting") {
            settings::Record::Default { default, .. } => {
                let settings::Value::Model(model) = default.value else { panic!("model default") };
                defaults.insert(number, *model);
            }
            settings::Record::Changed { changed, .. } => {
                let model = changed.value.map(|value| {
                    let settings::Value::Model(model) = value else { panic!("model change") };
                    *model
                });
                changes.insert(number, model);
            }
            _ => panic!("model setting"),
        }
    }
    for (number, model) in changes {
        if let Some(model) = model {
            defaults.insert(number, model);
        } else {
            defaults.remove(&number);
        }
    }
    defaults.into_values().collect()
}

/// The startup allowance for live delegation (jig/docs/design/domain/engine/settings-store.md, 1).
pub(super) struct RestartDelegation {
    brought: Box<[wire::AuthorityExecutor]>,
    limits: wire::Limits,
}

impl RestartDelegation {
    pub(super) fn from_engine(engine: &jig_protocol_config::Engine) -> Self {
        let brought = engine
            .brought
            .iter()
            .map(|executor| match *executor {
                Executor::Charter(charter) => wire::AuthorityExecutor::Charter(wire::Charter { charter }),
                Executor::Procedure(code) => wire::AuthorityExecutor::Procedure(wire::Code { code }),
                Executor::Role(role) => wire::AuthorityExecutor::Role(wire::Role { role }),
                Executor::Job(kind) => wire::AuthorityExecutor::Job(wire::AuthorityJob { kind }),
            })
            .collect();
        let limits = codec::tasks::limits(&engine.limits.core.tasks).expect("task row limits");
        Self { brought, limits }
    }

    fn brought_row(&self, source: &mut MapReader<'_>, task: u64, old: Option<&[u8]>, new: Option<&[u8]>) -> bool {
        let (Some(old), Some(new)) = (old, new) else { return false };
        if !self.brought_cold_row(old, new) {
            return false;
        }
        // Authority lives entirely in the cold part. The hot part's fields
        // are checked separately; its source project and phase qualify this task.
        let hot = keys::encode(&Key::Tasks(tasks::Key::Live(task)), 64).expect("live task key");
        let bytes = source.serving(&hot).expect("source live task converts");
        let Ok(wire::Row { value: wire::Value::LiveHot(hot), .. }) =
            wire::Row::decode(&self.limits, &mut Reader::new(&bytes))
        else {
            return false;
        };
        hot.run.number == task
            && hot.run.project != jig_domain_people::DEPLOYMENT
            && !matches!(hot.outcome.phase, wire::Phase::Ended(_))
    }

    fn brought_cold_row(&self, before: &[u8], after: &[u8]) -> bool {
        // Both builds keep the same cold layout. Compare wire rows to retain
        // even the stored model-name table.
        let (Ok(mut old), Ok(new)) = (
            wire::Row::decode(&self.limits, &mut Reader::new(before)),
            wire::Row::decode(&self.limits, &mut Reader::new(after)),
        ) else {
            return false;
        };
        let (wire::Value::LiveCold(left), wire::Value::LiveCold(right)) = (&mut old.value, &new.value) else {
            return false;
        };
        let held = &mut left.authority.delegation.kinds;
        let found = &right.authority.delegation.kinds;
        let Some(added) = found.as_slice().strip_prefix(held.as_slice()) else { return false };
        if held.is_empty() || added.is_empty() || found.len() > self.limits.delegation_kinds {
            return false;
        }
        // Project and creator ceilings can exclude entries; those gained are
        // distinct and follow the release's order, even when some are skipped.
        let mut brought = self.brought.iter();
        if !added.iter().enumerate().all(|(at, kind)| {
            !held.as_slice().contains(kind) && !added[..at].contains(kind) && brought.any(|allowed| allowed == kind)
        }) {
            return false;
        }
        held.clone_from(found);
        old.encode(&self.limits).is_ok_and(|expected| expected.as_ref() == after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::List;

    #[test]
    fn only_brought_kinds_can_differ_in_a_live_tasks_cold_row() {
        let charter = |charter| wire::AuthorityExecutor::Charter(wire::Charter { charter });
        let job = |kind| wire::AuthorityExecutor::Job(wire::AuthorityJob { kind });
        let delegation = RestartDelegation {
            brought: Box::new([charter(17), job(5), job(6)]),
            limits: wire::Limits { delegation_kinds: 4, ..wire::CEILINGS },
        };
        let row = |kinds: &[wire::AuthorityExecutor], depth| {
            wire::Row {
                value: wire::Value::LiveCold(wire::LiveCold {
                    spec: wire::Spec {
                        words: b"held task".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: List::with_capacity(0),
                        asks: false,
                        job: None,
                    },
                    contract: wire::Contract::Report(wire::Report { words: 128 }),
                    authority: wire::Authority {
                        tools: wire::Tools { bits: 0 },
                        models: wire::Models { bits: 0, all: false },
                        grants: Box::new([]),
                        delegation: wire::Delegation { kinds: List::from_boxed(kinds.into()), tasks: 4, depth },
                        budget: wire::Budget { spend: 10, deadline: None },
                        notes: wire::Scopes { bits: 0 },
                        note_resources: Box::new([]),
                    },
                    instructions: None,
                }),
                models: List::with_capacity(0),
            }
            .encode(&wire::CEILINGS)
            .expect("encoded cold task row")
        };
        let before = row(&[charter(1), charter(2)], 1);
        assert!(delegation.brought_cold_row(&before, &row(&[charter(1), charter(2), job(5), job(6)], 1)));
        for (case, after) in [
            ("unbrought executor", row(&[charter(1), charter(2), job(7)], 1)),
            ("reordered prefix", row(&[charter(2), charter(1), job(5)], 1)),
            ("removed executor", row(&[charter(1), job(5)], 1)),
            ("reordered gains", row(&[charter(1), charter(2), job(6), job(5)], 1)),
            ("duplicate gain", row(&[charter(1), charter(2), job(5), job(5)], 1)),
            ("over bound", row(&[charter(1), charter(2), charter(17), job(5), job(6)], 1)),
            ("changed depth", row(&[charter(1), charter(2), job(5)], 2)),
        ] {
            assert!(!delegation.brought_cold_row(&before, &after), "{case}");
        }
        assert!(!delegation.brought_cold_row(&row(&[], 1), &row(&[job(5)], 1)), "empty delegation stays empty");
    }
}
