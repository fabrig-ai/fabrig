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
#[expect(
    clippy::too_many_lines,
    reason = "history reports every permitted source-to-target difference in one comparison"
)]
pub(super) fn history(before: &Maps, after: &Maps, upgrade_started: Wall, delegation: &RestartDelegation) {
    assert_eq!(after.active, before.active + 1, "one whole copied generation");
    assert_eq!(before.secrets, after.secrets, "every secret record preserved");
    let registry = crate::upgrade::registry_upgrade(before, after);
    let mut registry_seen = std::collections::BTreeSet::new();
    let keys: std::collections::BTreeSet<_> = before.store.keys().chain(after.store.keys()).collect();
    let mut source = MapReader::new(&before.store);
    let mut target = MapReader::new(&after.store);
    let mut release = stock_release(before, after, &mut source, &mut target, upgrade_started);
    let mut allowed = Vec::new();
    for key in keys {
        let old = before.store.get(key);
        let new = after.store.get(key);
        if old == new {
            continue;
        }
        if release.remove(key) {
            allowed.push("the stock charter, write-delegation and agent figures release");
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
            } else if matches!(named, Some(Key::Tasks(_)))
                && tasks_relayout(before, after, key, &registry)
                && serving_task(&mut source, key) == serving_task(&mut target, key)
            {
                allowed.push("a tasks row rewritten at the current tasks layout, its value unchanged");
            } else if let Some(Key::Tasks(tasks::Key::LiveCold(task))) = named
                && delegation.brought_row(before, after, &mut source, &mut target, key, &registry, task)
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

const IMPLEMENTER: u32 = 2;

/// Release the named stock defaults, holding prior charter revisions for live tasks.
#[expect(clippy::too_many_lines, reason = "the release comparison names every allowed setting row change")]
fn stock_release(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    upgrade_started: Wall,
) -> std::collections::BTreeSet<Vec<u8>> {
    use jig_domain_core::{CoreKey, Key, settings};
    use jig_protocol_store::{codec, keys, settings_v3 as wire};
    use skein_codec::Record;
    use skein_lib::Reader;
    const STATUS: u32 = 9;
    const CHAT: u32 = temper_engine_domain::room::COPY_CHAT_CHARTER;
    // The earlier release moves these charters together with write delegation.
    // Each number is paired with the parts whose words change in addition to the shared words.
    const EARLIER_CHARTERS: [(u32, &[usize]); 7] = [
        (5, &[0, 2, 3]), // Designer's first wake, results and reds.
        (STATUS, &[]),
        (13, &[1]),
        (14, &[0, 1]), // Triager also gains the holding lines on the first wake.
        (15, &[1]),
        (16, &[1]),
        (CHAT, &[]),
    ];
    let key = |setting| keys::encode(&Key::Core(CoreKey::Settings(setting)), 64).expect("settings key").into_vec();
    let default_key = |number| key(settings::Key::Default(settings::Setting::Charter(number)));
    let earlier_delegation = [settings::Setting::Policy(1), settings::Setting::Rules];
    let earlier_release = EARLIER_CHARTERS
        .into_iter()
        .map(|(number, _)| default_key(number))
        .chain(earlier_delegation.map(|setting| key(settings::Key::Default(setting))))
        .any(|key| before.store.get(&key) != after.store.get(&key));
    let read_default =
        |bytes: &[u8]| wire::Default::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("stock charter default");
    let engine = temper_playground::documents::settings::configuration(&temper_playground::stories::A.configuration());
    let stock = temper_engine_service::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes);
    let stock_implementer = stock.charters.iter().find(|charter| charter.number == IMPLEMENTER).expect("implementer");
    let prior_implementer = read_default(&source.serving(&default_key(IMPLEMENTER)).expect("kept implementer"));
    let wire::Value::Charter(prior_implementer) = prior_implementer.value else { panic!("implementer default") };
    let mut charters: Vec<(u32, &[usize])> = Vec::new();
    if prior_implementer.policy.instructions != stock_implementer.policy.instructions {
        charters.push((IMPLEMENTER, &[]));
    }
    let delegation = if earlier_release {
        charters.extend(EARLIER_CHARTERS);
        earlier_delegation.as_slice()
    } else {
        &[]
    };
    if charters.is_empty() {
        return std::collections::BTreeSet::new();
    }
    let previous = read_default(&source.serving(&default_key(CHAT)).expect("stock release row")).revision;
    let newest = previous.checked_add(1).expect("one release revision");
    let held = key(settings::Key::Held(newest));
    assert!(!before.store.contains_key(&held), "the release is a new head");
    let bytes = target.serving(&held).expect("stock release row");
    let revision = wire::Revision::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("held release revision");
    assert_eq!((revision.head.number, revision.head.against), (newest, previous));
    assert_eq!(revision.head.by, wire::Decider::Release);
    assert!(revision.head.at >= upgrade_started.as_nanos(), "released during startup");
    assert!(revision.head.proposal.is_none() && !revision.head.moved);

    let limits = crate::stories::playground::codec();
    let names = codec::names(&engine.llm.models());
    let models = source_models(before, source, &limits.settings, &names);
    let decode = |key, bytes: &[u8]| {
        codec::settings::decode(&key, bytes, &limits.settings, &names).expect("stock release record decodes")
    };
    let settings::Record::Revision { revision: recorded, .. } = decode(settings::Key::Held(newest), &bytes) else {
        panic!("release revision")
    };
    assert_eq!(recorded.items.len(), charters.len() + delegation.len(), "only the named settings are released");
    let (charter_items, delegation_items) = recorded.items.split_at(charters.len());
    let mut changed = std::collections::BTreeSet::from([held]);
    release_agents(source, target, newest, &recorded.applications, &mut changed);
    for ((number, parts), item) in charters.into_iter().zip(charter_items) {
        let setting = settings::Setting::Charter(number);
        assert_eq!(item.setting, setting);
        assert_eq!(item.replaced, settings::Replaced::Default);
        let stock = stock.charters.iter().find(|charter| charter.number == number).expect("stock charter");
        let default = default_key(number);
        let bytes = source.serving(&default).expect("stock release row");
        let mut expected = read_default(&bytes);
        let prior = expected.revision;
        let wire::Value::Charter(charter) = &mut expected.value else { panic!("charter default") };
        assert_eq!(charter.number, number);
        release_words(charter, stock, parts);
        if number == STATUS {
            // The status agent reads its project's live work itself (temper/docs/design/domain/forge/attention.md, 3).
            assert_eq!(charter.policy.tools, 0);
            assert_eq!(stock.policy.tools.0, jig_domain_core::ToolFamilies::JIG.ask.0);
            charter.policy.tools = stock.policy.tools.0;
        }
        expected.revision = newest;
        assert!(
            read_default(&target.serving(&default).expect("stock release row")) == expected,
            "only the named stock fields change for {number}"
        );

        let settings::Record::Default { default: old, .. } = decode(settings::Key::Default(setting), &bytes) else {
            panic!("source charter default")
        };
        let settings::Value::Charter(mut old) = old.value else { panic!("source charter") };
        let resolved =
            settings::charters::resolved(&old, &models, &engine.limits.core).expect("resolved source charter");
        let kept_setting = settings::Key::Charter { charter: number, revision: prior };
        let kept = key(kept_setting);
        assert!(!before.store.contains_key(&kept), "the prior default was not archived yet");
        let settings::Record::Charter { value, .. } =
            decode(kept_setting, &target.serving(&kept).expect("stock release row"))
        else {
            panic!("archived charter version")
        };
        assert!(
            value.overlay.is_none() && value.charter.as_deref() == Some(&resolved),
            "the old resolved charter is kept whole"
        );

        old.policy.instructions.clone_from(&stock.policy.instructions);
        if number == STATUS {
            old.policy.tools = stock.policy.tools;
        }
        for &index in parts {
            old.parts[index].instructions.clone_from(&stock.parts[index].instructions);
        }
        assert!(
            item.edit == settings::Edit::Set(settings::Value::Charter(old)),
            "release records the stock charter {number}"
        );
        changed.extend([default, kept]);
    }
    for (&setting, item) in delegation.iter().zip(delegation_items) {
        let setting_key = settings::Key::Default(setting);
        let row = key(setting_key);
        let mut expected = read_default(&source.serving(&row).expect("source delegation default"));
        release_write_executor(&mut expected.value);
        expected.revision = newest;
        let bytes = expected.encode(&wire::CEILINGS).expect("new delegation default");
        let settings::Record::Default { default, .. } = decode(setting_key, &bytes) else {
            panic!("delegation default")
        };
        assert_eq!(item.setting, setting);
        assert_eq!(item.replaced, settings::Replaced::Default);
        assert_eq!(item.edit, settings::Edit::Set(default.value));
        assert!(
            read_default(&target.serving(&row).expect("new delegation row")) == expected,
            "only job 7 joins {setting:?}"
        );
        changed.insert(row);
    }
    if earlier_release {
        // The kept project gains the job at the end of each already-delegating list,
        // rather than taking the stock default's executor order.
        let project = keys::encode(&Key::People(jig_domain_people::Key::Policy(1)), 64).expect("project policy key");
        project_write_executor(source, target, &project);
        changed.insert(project.into_vec());
    }
    changed
}

// Only deployments following the stock default take the new agent figures
// (temper/docs/design/protocol/configuration/stock.md, 8). The byte comparison
// still guards all overrides, alongside the other stored rows.
fn release_agents(
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    newest: u32,
    applications: &[jig_domain_core::settings::application::RevisionRecorded],
    changed: &mut std::collections::BTreeSet<Vec<u8>>,
) {
    use jig_domain_core::settings::application::{Replaced, RevisionRecorded, SizedEdit};
    use temper_engine_domain_forge::{self as forge, settings as own};
    let kind = own::Kind::Agents.number();
    let key = |slot| {
        let key = forge::Key::Setting(own::SettingKey { kind, scope: 0, number: 1, slot });
        let key = temper_protocol_store::keys::encode(&key, 64).expect("agent figures key");
        keys::application(&key, 64).expect("application key").into_vec()
    };
    let default = key(own::SettingSlot::Default);
    let bounds = temper_protocol_store::bounds(
        &temper_limits_fixtures::small().forge,
        jig_protocol_config_fixtures::small().core.tasks.spec_bytes,
    )
    .expect("application codec bounds");
    let read = |map: &mut MapReader<'_>, key: &[u8]| {
        let bytes = map.serving(key).expect("stored agent figures");
        let forge::Stored::Setting(row) =
            temper_protocol_store::records::decode(&bytes, &bounds).expect("agent figures")
        else {
            panic!("agent figures setting row");
        };
        row.edit
    };
    let stock = temper_engine_service::stock::agents();
    let value = own::Value::AgentFigures(stock.clone());
    let size = temper_engine_smith::kinds::size(&value);
    let expected = own::Edit::Set(own::SizedValue { size, value });
    assert_eq!(read(target, &default), expected, "the released default is the stock agent");
    let before = read(source, &default);
    if before == expected {
        assert!(applications.is_empty(), "no application overrides change");
        return;
    }

    assert_eq!(
        applications,
        [RevisionRecorded { kind, scope: 0, number: 1, edit: SizedEdit::Set { size }, replaced: Replaced::Default }]
    );

    let mut previous = stock;
    previous.fallback.output = 48_000;
    for endpoint in previous.endpoints.iter_mut() {
        endpoint.limits.output = 48_000;
    }
    previous
        .profile
        .iter_mut()
        .find(|row| row.name.as_ref() == b"declared.tool_payload")
        .expect("payload figure")
        .value = 63_740;
    let value = own::Value::AgentFigures(previous);
    let size = temper_engine_smith::kinds::size(&value);
    assert_eq!(before, own::Edit::Set(own::SizedValue { size, value }), "only output and payload change");
    let archive = key(own::SettingSlot::Replaced(u64::from(newest)));
    assert_eq!(read(target, &archive), before, "the prior agent default is kept whole");
    changed.extend([default, archive]);
}

fn project_write_executor(source: &mut MapReader<'_>, target: &mut MapReader<'_>, key: &[u8]) {
    use jig_protocol_store::people_v17 as wire;
    use skein_codec::Record;
    let read = |bytes: &[u8]| wire::Row::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("project policy");
    let mut expected = read(&source.serving(key).expect("source project policy"));
    let wire::Value::Policy(policy) = &mut expected.value else { panic!("project policy row") };
    let write = wire::Executor::Job(wire::ExecutorJob { kind: temper_engine_domain_forge::WRITE_KIND })
        .encode(&wire::CEILINGS)
        .expect("write executor");
    // A project policy keeps its executors as length-prefixed pieces.
    let length = u32::try_from(write.len()).expect("executor length").to_be_bytes();
    let append = |kinds: &mut Box<[u8]>| *kinds = [kinds.as_ref(), &length, &write].concat().into_boxed_slice();
    append(&mut policy.value.ceiling.delegation.kinds);
    for role in policy.value.roles.iter_mut() {
        if !role.authority.delegation.kinds.is_empty() {
            append(&mut role.authority.delegation.kinds);
        }
    }
    assert!(
        read(&target.serving(key).expect("target project policy")) == expected,
        "only job 7 joins the project policy"
    );
}

fn release_write_executor(value: &mut jig_protocol_store::settings_v3::Value) {
    use jig_protocol_store::settings_v3 as wire;
    fn insert(kinds: &mut skein_lib::List<wire::Executor>) {
        let write = wire::Executor::Job(wire::ExecutorJob { kind: temper_engine_domain_forge::WRITE_KIND });
        assert!(!kinds.as_slice().contains(&write), "the source does not delegate the write job");
        let at =
            kinds.iter().position(|kind| matches!(kind, wire::Executor::Role(_))).expect("stock roles follow jobs");
        let mut next = kinds.as_slice().to_vec();
        next.insert(at, write);
        *kinds = skein_lib::List::from_boxed(next.into_boxed_slice());
    }
    match value {
        wire::Value::Rules(rules) => insert(&mut rules.ceiling.delegation.kinds),
        wire::Value::Policy(policy) => {
            insert(&mut policy.policy.ceiling.delegation.kinds);
            for role in policy.policy.roles.iter_mut() {
                if !role.authority.delegation.kinds.is_empty() {
                    insert(&mut role.authority.delegation.kinds);
                }
            }
        }
        _ => panic!("only the rules and policy defaults are expected to gain delegation"),
    }
}

fn release_words(
    charter: &mut jig_protocol_store::settings_v3::Charter,
    stock: &jig_domain_core::Charter,
    parts: &[usize],
) {
    assert_ne!(charter.policy.instructions, stock.policy.instructions);
    if stock.number == IMPLEMENTER {
        const NEXT: &str = " `finish` runs the delivery checks.";
        const SENTENCE: &str = " Run checks in the foreground unless you have other work; if `shell` yields, collect its exit with `job`, not `wait`.";
        let old = core::str::from_utf8(&charter.policy.instructions).expect("kept implementer words");
        let expected = old.replacen(NEXT, &format!("{SENTENCE}{NEXT}"), 1);
        assert_eq!(stock.policy.instructions.as_ref(), expected.as_bytes(), "only the test rule gains a sentence");
    }
    charter.policy.instructions.clone_from(&stock.policy.instructions);
    assert_eq!(charter.parts.as_slice().len(), stock.parts.len());
    for (index, (old, new)) in charter.parts.iter_mut().zip(&stock.parts).enumerate() {
        assert_eq!(old.on, new.on.0, "charter {} part {index} keeps its wake", stock.number);
        let changes = parts.contains(&index);
        assert_eq!(
            old.instructions != new.instructions,
            changes,
            "charter {} part {index} changes words only on named wakes",
            stock.number
        );
        if changes {
            old.instructions.clone_from(&new.instructions);
        }
    }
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

/// A tasks row may move from its source layout to the current registered layout
/// (jig/docs/design/protocol/store/layouts.md, 5).
fn tasks_relayout(before: &Maps, after: &Maps, key: &[u8], registry: &std::collections::BTreeSet<Vec<u8>>) -> bool {
    let Some(old) = before.store.get(key).and_then(|bytes| Reader::new(bytes).u16()) else { return false };
    let Some(new) = after.store.get(key).and_then(|bytes| Reader::new(bytes).u16()) else { return false };
    if old == new {
        return false;
    }
    let family = crate::upgrade::CURRENT_SETS
        .sets
        .iter()
        .flat_map(|owner| owner.families)
        .find(|family| family.name == "jig-store-tasks")
        .expect("tasks family");
    let Some(ty) = family.types.iter().find(|ty| ty.keys.iter().any(|range| range.from <= key && key < range.to))
    else {
        return false;
    };
    let layout = |id| {
        keys::encode_own(&keys::Own::Layout { family: family.name.into(), number: ty.number, id }, 1024)
            .expect("tasks layout key")
    };
    let source = layout(old);
    let target = layout(new);
    // registry_upgrade verifies that a newly registered tasks layout names the current fingerprint.
    before.store.contains_key(source.as_ref())
        && !before.store.contains_key(target.as_ref())
        && after.store.contains_key(target.as_ref())
        && registry.contains(target.as_ref())
}

fn serving_task(reader: &mut MapReader<'_>, key: &[u8]) -> Box<[u8]> {
    reader.serving(key).expect("tasks row converts through its generation's registry")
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

    #[expect(clippy::too_many_arguments, reason = "both generation maps and their readers verify each rewritten task")]
    fn brought_row(
        &self,
        before: &Maps,
        after: &Maps,
        source: &mut MapReader<'_>,
        target: &mut MapReader<'_>,
        key: &[u8],
        registry: &std::collections::BTreeSet<Vec<u8>>,
        task: u64,
    ) -> bool {
        let (Some(old), Some(new)) = (before.store.get(key), after.store.get(key)) else { return false };
        if old.get(..2) != new.get(..2) && !tasks_relayout(before, after, key, registry) {
            return false;
        }
        if !self.brought_cold_row(
            &source.serving(key).expect("source cold task converts"),
            &target.serving(key).expect("target cold task converts"),
        ) {
            return false;
        }
        // Authority lives entirely in the cold part. The hot value must still
        // compare byte for byte, and its project and phase qualify this task.
        let hot = keys::encode(&Key::Tasks(tasks::Key::Live(task)), 64).expect("live task key");
        if !before.store.contains_key(hot.as_ref()) {
            return false;
        }
        let bytes = serving_task(source, &hot);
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
        // Compare serving bytes in the current layout to retain even the stored model-name table.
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
