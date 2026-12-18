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
pub(super) fn history(
    before: &Maps,
    after: &Maps,
    upgrade_started: Wall,
    delegation: &RestartDelegation,
    source_killed: bool,
) {
    assert_eq!(after.active, before.active + 1, "one whole copied generation");
    assert_eq!(before.secrets, after.secrets, "every secret record preserved");
    let registry = crate::upgrade::registry_upgrade(before, after);
    let mut registry_seen = std::collections::BTreeSet::new();
    let keys: std::collections::BTreeSet<_> = before.store.keys().chain(after.store.keys()).collect();
    let mut source = MapReader::new(&before.store);
    let mut target = MapReader::new(&after.store);
    let indexes = ended_indexes(before, after, &mut source, &mut target, &delegation.limits, source_killed);
    let mut release = stock_release(before, &mut source, &mut target, upgrade_started);
    let mut allowed = Vec::new();
    for key in keys {
        let old = before.store.get(key);
        let new = after.store.get(key);
        if old == new {
            continue;
        }
        if release.remove(key) {
            allowed.push("the named stock settings release (including the empty confinement policy)");
            continue;
        }
        if registry.contains(key) {
            registry_seen.insert(key.clone());
            continue;
        }
        if let Some(reason) = indexes.get(key) {
            allowed.push(*reason);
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
                            assert_eq!(wire.version, 23, "the kept image's host tools");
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

/// Check the ended indexes against the source's retained summaries. Only
/// missing rows count as history differences (jig/docs/design/protocol/store/jobs.md, 3).
/// The live source keeps already-written indexes byte for byte.
fn ended_indexes(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    limits: &wire::Limits,
    source_killed: bool,
) -> std::collections::BTreeMap<Vec<u8>, &'static str> {
    use jig_domain_people::Key as PeopleKey;
    use std::collections::{BTreeMap, BTreeSet};

    let forgotten: BTreeSet<_> = before
        .store
        .keys()
        .filter_map(|key| match keys::decode(key) {
            Some(Key::Tasks(tasks::Key::Retention { stage: tasks::RetentionStage::Forgotten, number, .. })) => {
                Some(number)
            }
            _ => None,
        })
        .collect();
    let mut indexed = BTreeMap::new();
    let mut kept_csv = false;
    let mut check = |key: Key, row: wire::Value, reason| {
        let encoded = keys::encode(&key, 64).expect("ended index key");
        let new = after.store.get(encoded.as_ref()).unwrap_or_else(|| panic!("the target keeps {key:?}"));
        index_value(target, limits, &encoded, &key, &row);
        if let Some(old) = before.store.get(encoded.as_ref()) {
            assert!(source_killed, "the settled source does not keep {key:?}");
            assert_eq!(new, old, "the live source's index is kept byte for byte: {key:?}");
            true
        } else {
            assert!(indexed.insert(encoded.into_vec(), reason).is_none());
            false
        }
    };
    for key in before.store.keys() {
        let Some(Key::Tasks(tasks::Key::Summary(task))) = keys::decode(key) else { continue };
        if forgotten.contains(&task) {
            continue;
        }
        let bytes = serving_task(source, key);
        let wire::Value::Summary(summary) =
            wire::Row::decode(limits, &mut Reader::new(&bytes)).expect("source summary").value
        else {
            panic!("task {task} has a summary at its summary key")
        };
        assert_eq!(summary.number, task);
        let project_has = |key| {
            let key = keys::encode(&Key::People(key), 64).expect("project key");
            before.store.contains_key(key.as_ref())
        };
        let project = summary.project;
        if !project_has(PeopleKey::Policy(project)) || project_has(PeopleKey::Deletion(project)) {
            continue;
        }
        let ended_at = summary.ended_at;
        let newest = tasks::Newest::of(ended_at);
        if summary.work != 0 && summary.work == task {
            let key = Key::Tasks(tasks::Key::EndedWorkByProject { project, ended_at: newest, task });
            let row = wire::Value::EndedWorkByProject(wire::EndedWorkByProject { project, ended_at, task });
            let kept = check(key, row, "ended-work-by-project indexed a retained work root at its original end time");
            if project == 1 && task == 2 {
                // The live source ends the CSV change before the kill probe.
                kept_csv = kept;
            }
        }
        if summary.tracked.is_some() {
            let key = tasks::Key::EndedTrackedByProject { project, ended_at: newest, task };
            let row = wire::Value::EndedTrackedByProject(wire::EndedTrackedByProject { project, ended_at, task });
            check(
                Key::Tasks(key),
                row,
                "ended-tracked-by-project indexed a retained tracked task at its original end time",
            );
        }
    }
    assert_eq!(kept_csv, source_killed, "the killed source keeps the ended CSV work root");
    indexed
}

fn index_value(target: &mut MapReader<'_>, limits: &wire::Limits, encoded: &[u8], key: &Key, row: &wire::Value) {
    let bytes = serving_task(target, encoded);
    let found = wire::Row::decode(limits, &mut Reader::new(&bytes)).expect("ended index row");
    assert_eq!(&found.value, row, "index value for {key:?}");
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
const REVIEWER: u32 = 4;
const COORDINATOR: u32 = 5;
const STATUS: u32 = 9;
const TRIAGER: u32 = 14;
const DESIGNER_PART: usize = 0;
const QUESTION_PART: usize = 1;
const RESULTS_PART: usize = 2;
const NEWS_PART: usize = 3;

/// Release the named stock defaults, holding prior charter revisions for live tasks.
#[expect(clippy::too_many_lines, reason = "the release comparison names every allowed setting row change")]
fn stock_release(
    before: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    upgrade_started: Wall,
) -> std::collections::BTreeSet<Vec<u8>> {
    use jig_domain_core::{CoreKey, Key, settings};
    use jig_protocol_store::{codec, keys, settings_v3 as wire};
    use skein_codec::Record;
    use skein_lib::Reader;
    const CHAT: u32 = temper_engine_domain::room::COPY_CHAT_CHARTER;
    // Charter number, whether shared instructions change, and which parts change words.
    const CHARTERS: [(u32, bool, &[usize]); 10] = [
        (IMPLEMENTER, true, &[]),
        (REVIEWER, true, &[]),
        (COORDINATOR, true, &[DESIGNER_PART, QUESTION_PART, RESULTS_PART]),
        (STATUS, true, &[]),
        (11, true, &[]), // Ask temper points to .temper/ways.toml for what reaches a person.
        // Each standing role drops its subscription and timer instructions; cadence wakes it.
        (13, true, &[0, 1]),
        (TRIAGER, true, &[0, 1]),
        (15, true, &[0, 1]),
        (16, true, &[0, 1]),
        (CHAT, true, &[]),
    ];
    let key = |setting| keys::encode(&Key::Core(CoreKey::Settings(setting)), 64).expect("settings key").into_vec();
    let default_key = |number| key(settings::Key::Default(settings::Setting::Charter(number)));
    let cadence_template = settings::Setting::Template(7);
    // The playground keeps an unnamed copy of stock policy 1 at policy 2.
    let delegation = [settings::Setting::Policy(1), settings::Setting::Policy(2), settings::Setting::Rules];
    let read_default =
        |bytes: &[u8]| wire::Default::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("stock default");
    let engine = temper_playground::documents::settings::configuration(&temper_playground::stories::A.configuration());
    let stock = temper_engine_service::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes);
    assert_eq!(
        stock.brought.as_ref(),
        [
            Executor::Charter(17),
            Executor::Job(5),
            Executor::Job(temper_engine_domain_forge::LAND_KIND),
            Executor::Job(6),
            Executor::Job(7),
            Executor::Procedure(8),
            Executor::Job(8),
            Executor::Procedure(9),
            Executor::Job(9),
            Executor::Procedure(temper_engine_domain_forge::WARM_CODE),
            Executor::Job(temper_engine_domain_forge::WARM_KIND),
        ],
        "release's ordered brought list"
    );
    let limits = crate::stories::playground::codec();
    let names = codec::names(&engine.llm.models());
    let decode = |key, bytes: &[u8]| {
        codec::settings::decode(&key, bytes, &limits.settings, &names).expect("stock release record decodes")
    };
    // A kept image may already have the stock words. Determine whether each
    // named charter needs that release from its source default, not the result.
    let charters: Vec<_> = CHARTERS
        .into_iter()
        .filter(|&(number, _, _)| {
            let old = read_default(&source.serving(&default_key(number)).expect("source charter"));
            let wire::Value::Charter(old) = &old.value else { panic!("source charter default") };
            let stock = stock.charters.iter().find(|c| c.number == number).expect("stock charter");
            old.policy.instructions != stock.policy.instructions
                || old.policy.tools != stock.policy.tools.0
                || (number == CHAT && (old.policy.turns != stock.policy.turns || old.policy.time != stock.policy.time))
                || old
                    .parts
                    .iter()
                    .map(|p| (p.on, &p.instructions))
                    .ne(stock.parts.iter().map(|p| (p.on.0, &p.instructions)))
        })
        .collect();
    let defaults: Vec<_> = [cadence_template]
        .into_iter()
        .chain(delegation)
        .filter_map(|setting| {
            let row = key(settings::Key::Default(setting));
            let mut expected = read_default(&source.serving(&row).expect("source default"));
            let previous = expected.value.clone();
            if setting == cadence_template {
                let wire::Value::Template(template) = &mut expected.value else { panic!("standing-role template") };
                // The file names its charter; template 7 retains the settings executor
                // (roles-as-code.status.md, departure from section 4).
                template.executor = wire::TemplateExecutor::Charter(wire::TemplateCharter { number: 13 });
                template.cadence = Some(wire::Cadence {
                    anchor: 1_796_623_200_000_000_000, // Monday 2026-12-07 at 06:00 UTC.
                    period: skein_lib::Duration::from_secs(604_800),
                });
            } else {
                release_authority(&mut expected.value);
            }
            (expected.value != previous).then_some((setting, row, expected))
        })
        .collect();
    if charters.is_empty() && defaults.is_empty() {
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

    let settings::Record::Revision { revision: recorded, .. } = decode(settings::Key::Held(newest), &bytes) else {
        panic!("release revision")
    };
    let expected_settings: Vec<_> = charters
        .iter()
        .map(|&(n, _, _)| settings::Setting::Charter(n))
        .chain(defaults.iter().map(|(setting, _, _)| *setting))
        .collect();
    let recorded_settings: Vec<_> = recorded.items.iter().map(|item| item.setting).collect();
    assert_eq!(recorded_settings, expected_settings, "only the source's named stock changes are released");
    let (charter_items, default_items) = recorded.items.split_at(charters.len());
    let mut changed = std::collections::BTreeSet::from([held]);
    release_application(source, target, newest, &recorded.applications, &mut changed);
    let models = if charters.is_empty() { Vec::new() } else { source_models(before, source, &limits.settings, &names) };
    for ((number, shared_changes, parts), item) in charters.into_iter().zip(charter_items) {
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
        release_words(charter, stock, shared_changes, parts);
        charter.policy.tools = released_tools(number, charter.policy.tools);
        assert_eq!(charter.policy.tools, stock.policy.tools.0, "charter {number} changes tools only as named");
        if number == IMPLEMENTER {
            assert!(stock.policy.shell, "the stock implementer grants shell");
        }
        charter.policy.shell = released_shell(number, charter.policy.shell);
        if number == CHAT {
            // Charter 17 leaves turns and time to the receiving agent; its reserve stays as kept.
            charter.policy.turns = 0;
            charter.policy.time = skein_lib::Duration::ZERO;
        }
        expected.revision = newest;
        assert!(
            read_default(&target.serving(&default).expect("stock release row")) == expected,
            "only the named stock fields change for {number}"
        );
        let released = expected.encode(&wire::CEILINGS).expect("new stock charter default");
        let settings::Record::Default { default: released, .. } = decode(settings::Key::Default(setting), &released)
        else {
            panic!("stock charter default")
        };
        assert!(item.edit == settings::Edit::Set(released.value), "release records the stock charter {number}");

        let settings::Record::Default { default: old, .. } = decode(settings::Key::Default(setting), &bytes) else {
            panic!("source charter default")
        };
        let settings::Value::Charter(old) = old.value else { panic!("source charter") };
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

        changed.extend([default, kept]);
    }
    let delegation_released = defaults.iter().any(|(setting, _, _)| delegation.contains(setting));
    for ((setting, row, mut expected), item) in defaults.into_iter().zip(default_items) {
        let setting_key = settings::Key::Default(setting);
        expected.revision = newest;
        let bytes = expected.encode(&wire::CEILINGS).expect("new stock default");
        let settings::Record::Default { default, .. } = decode(setting_key, &bytes) else { panic!("stock default") };
        assert_eq!(item.setting, setting);
        assert_eq!(item.replaced, settings::Replaced::Default);
        assert!(item.edit == settings::Edit::Set(default.value), "the release records the named edits to {setting:?}");
        assert_eq!(
            target.serving(&row).expect("new stock row").as_ref(),
            bytes.as_ref(),
            "only the named stock fields change for {setting:?}"
        );
        changed.insert(row);
    }
    if delegation_released {
        let project = keys::encode(&Key::People(jig_domain_people::Key::Policy(1)), 64).expect("project policy key");
        if project_executors(source, target, &project) {
            changed.insert(project.into_vec());
        }
    }
    changed
}

// Only deployments following stock take the new defaults
// (temper/docs/design/protocol/configuration/stock.md, 8). All other rows are
// still compared byte for byte.
fn release_application(
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    newest: u32,
    applications: &[jig_domain_core::settings::application::RevisionRecorded],
    changed: &mut std::collections::BTreeSet<Vec<u8>>,
) {
    use jig_domain_core::settings::application::{Replaced, RevisionRecorded, SizedEdit};
    use temper_engine_domain_forge::{self as forge, settings as own};
    let stock = temper_engine_service::stock::agents();
    let mut previous = stock.clone();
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
    let edits = [
        (
            own::Kind::CharterWords,
            13,
            own::Value::CharterWords(b"owns its work for the project's life and keeps its status".as_slice().into()),
            Some(own::Value::CharterWords(b"owns its work for the project's life and keeps its Now".as_slice().into())),
        ),
        (own::Kind::Agents, 1, own::Value::AgentFigures(stock), Some(own::Value::AgentFigures(previous))),
        (own::Kind::RunConfinement, 1, own::Value::RunConfinement([].into()), None),
    ];
    let bounds = temper_protocol_store::bounds(
        &temper_limits_fixtures::small().forge,
        jig_protocol_config_fixtures::small().core.tasks.spec_bytes,
    )
    .expect("application codec bounds");
    let read = |map: &mut MapReader<'_>, key: &[u8]| {
        let bytes = map.serving(key).expect("stored application setting");
        let forge::Stored::Setting(row) =
            temper_protocol_store::records::decode(&bytes, &bounds).expect("application setting")
        else {
            panic!("application setting row");
        };
        row.edit
    };
    let mut expected = Vec::new();
    for (setting, number, value, previous) in edits {
        let kind = setting.number();
        let key = |slot| {
            let key = forge::Key::Setting(own::SettingKey { kind, scope: 0, number, slot });
            let key = temper_protocol_store::keys::encode(&key, 64).expect("setting key");
            keys::application(&key, 64).expect("application key").into_vec()
        };
        let default = key(own::SettingSlot::Default);
        let size = temper_engine_smith::kinds::size(&value);
        let current = own::Edit::Set(own::SizedValue { size, value });
        assert_eq!(read(target, &default), current, "{setting:?} is the released stock default");
        let before = source.contains(&default).then(|| read(source, &default));
        if before.as_ref() == Some(&current) {
            continue;
        }
        expected.push(RevisionRecorded {
            kind,
            scope: 0,
            number,
            edit: SizedEdit::Set { size },
            replaced: Replaced::Default,
        });
        let archive = key(own::SettingSlot::Replaced(u64::from(newest)));
        let Some(previous) = previous else {
            assert!(before.is_none(), "the new default did not exist in the source");
            assert!(!target.contains(&archive), "a new default replaces no stored value");
            assert_eq!(size, 4, "the stock confinement value is one empty project list");
            let state = released_application_state(source, target, (kind, number), None, size);
            changed.extend([default, state]);
            continue;
        };
        let before = before.expect("the named default was already stored");
        let previous_size = temper_engine_smith::kinds::size(&previous);
        assert_eq!(
            before,
            own::Edit::Set(own::SizedValue { size: previous_size, value: previous }),
            "the prior {setting:?} default"
        );
        assert_eq!(read(target, &archive), before, "the prior {setting:?} default is kept whole");
        changed.extend([default, archive]);
        if size != previous_size {
            changed.insert(released_application_state(source, target, (kind, number), Some(previous_size), size));
        }
    }
    assert_eq!(applications, expected, "only the named application defaults are released");
}

fn released_application_state(
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
    (kind, number): (u32, u32),
    previous_size: Option<u32>,
    size: u32,
) -> Vec<u8> {
    use jig_domain_core::{CoreKey, settings};
    use jig_protocol_store::settings_v3 as wire;
    let setting = settings::Setting::Application { kind, scope: 0, number };
    let key = keys::encode(&Key::Core(CoreKey::Settings(settings::Key::Changed(setting))), 64)
        .expect("application state key");
    let read = |map: &mut MapReader<'_>| {
        let bytes = map.serving(&key).expect("application state row");
        wire::ApplicationState::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("application state")
    };
    let found = read(target);
    assert_eq!(found.follows, wire::Follows::Default);
    assert_eq!(found.size, size);
    if let Some(previous_size) = previous_size {
        let mut previous = read(source);
        assert_eq!(previous.size, previous_size);
        previous.size = size;
        assert_eq!(found, previous, "only the following default's size changes");
    } else {
        assert!(!source.contains(&key), "the source does not track the new default");
        assert!(found.charters.is_empty(), "confinement names projects, not charters");
    }
    key.into_vec()
}

fn project_executors(source: &mut MapReader<'_>, target: &mut MapReader<'_>, key: &[u8]) -> bool {
    use jig_protocol_store::people_v17 as wire;
    use skein_codec::Record;
    let old = source.serving(key).expect("source project policy");
    let mut expected = wire::Row::decode(&wire::CEILINGS, &mut Reader::new(&old)).expect("project policy");
    let wire::Value::Policy(policy) = &mut expected.value else { panic!("project policy row") };
    let subscribe = jig_domain_core::ToolFamilies::JIG.subscribe.0;
    let fits_rules = policy.value.ceiling.tools & subscribe == 0;
    append_release_executors(&mut policy.value.ceiling.delegation.kinds);
    for role in policy.value.roles.iter_mut() {
        append_release_executors(&mut role.authority.delegation.kinds);
    }
    // A widening is checked against the released rules. If the kept ceiling
    // still grants `subscribe`, the widening is refused and the policy stays
    // whole (jig/docs/design/domain/engine/settings-store.md, 1).
    let found = target.serving(key).expect("target project policy");
    if fits_rules {
        let bytes = expected.encode(&wire::CEILINGS).expect("new project policy");
        assert_eq!(found, bytes, "only missing release executors append to nonempty delegations");
    } else {
        assert_eq!(found, old, "a project policy outside the released tool ceiling stays whole");
    }
    fits_rules
}

fn append_release_executors(kinds: &mut Box<[u8]>) {
    use jig_protocol_store::people_v17 as wire;
    use skein_codec::Record;
    if kinds.is_empty() {
        return;
    }
    // A project policy keeps its executors as length-prefixed pieces.
    let mut reader = Reader::new(kinds);
    let mut held = Vec::new();
    while !reader.is_empty() {
        let len = reader.u32().expect("executor length");
        let piece = reader.bytes(len).expect("kept executor piece");
        held.push(piece);
    }
    let job = |kind| wire::Executor::Job(wire::ExecutorJob { kind });
    let mut next = kinds.to_vec();
    for (executor, kept) in [
        (wire::Executor::Charter(wire::ExecutorCharter { value: 17 }), true),
        (job(5), true),
        (job(temper_engine_domain_forge::LAND_KIND), false),
        (job(6), true),
        (job(7), true),
        (wire::Executor::Procedure(wire::ExecutorProcedure { value: 8 }), false),
        (job(8), false),
        (wire::Executor::Procedure(wire::ExecutorProcedure { value: 9 }), false),
        (job(9), false),
        (wire::Executor::Procedure(wire::ExecutorProcedure { value: temper_engine_domain_forge::WARM_CODE }), false),
        (job(temper_engine_domain_forge::WARM_KIND), false),
    ] {
        let piece = executor.encode(&wire::CEILINGS).expect("executor piece");
        let present = held.contains(&piece.as_ref());
        assert_eq!(present, kept, "the kept project does not have land, Save, trials or warm");
        if !present {
            let len = u32::try_from(piece.len()).expect("executor length");
            next.extend_from_slice(&len.to_be_bytes());
            next.extend_from_slice(&piece);
        }
    }
    *kinds = next.into_boxed_slice();
}

fn release_authority(value: &mut jig_protocol_store::settings_v3::Value) {
    use jig_protocol_store::settings_v3 as wire;
    fn insert(kinds: &mut skein_lib::List<wire::Executor>) {
        let old = kinds.as_slice();
        let at =
            kinds.iter().position(|kind| matches!(kind, wire::Executor::Role(_))).expect("stock roles follow jobs");
        assert!(
            old[..at].contains(&wire::Executor::Job(wire::ExecutorJob { kind: 7 })),
            "the kept default already holds the write job before the roles"
        );
        let mut missing = Vec::new();
        for (number, kind) in
            [(8, 8), (9, 9), (temper_engine_domain_forge::WARM_CODE, temper_engine_domain_forge::WARM_KIND)]
        {
            let procedure = wire::Executor::Procedure(wire::ExecutorProcedure { number });
            let job = wire::Executor::Job(wire::ExecutorJob { kind });
            assert_eq!(old.contains(&procedure), old.contains(&job), "procedure {number} and its job join together");
            if !old.contains(&procedure) {
                missing.extend([procedure, job]);
            }
        }
        let mut next: Vec<_> = old[..at].iter().cloned().chain(missing).chain(old[at..].iter().cloned()).collect();
        let job = |kind| wire::Executor::Job(wire::ExecutorJob { kind });
        let land = job(temper_engine_domain_forge::LAND_KIND);
        if !next.contains(&land) {
            let finish = next.iter().position(|kind| *kind == job(5)).expect("the kept default holds finish");
            next.insert(finish + 1, land);
        }
        *kinds = skein_lib::List::from_boxed(next.into_boxed_slice());
    }
    let subscribe = jig_domain_core::ToolFamilies::JIG.subscribe.0;
    match value {
        wire::Value::Rules(rules) => {
            rules.ceiling.tools &= !subscribe;
            insert(&mut rules.ceiling.delegation.kinds);
        }
        wire::Value::Policy(policy) => {
            policy.policy.ceiling.tools &= !subscribe;
            insert(&mut policy.policy.ceiling.delegation.kinds);
            for role in policy.policy.roles.iter_mut() {
                role.authority.tools &= !subscribe;
                if !role.authority.delegation.kinds.is_empty() {
                    insert(&mut role.authority.delegation.kinds);
                }
            }
        }
        _ => panic!("only the rules and policy defaults are expected to change authority"),
    }
}

fn released_tools(charter: u32, tools: u64) -> u64 {
    let families = jig_domain_core::ToolFamilies::JIG;
    match charter {
        // The status agent reads its project's live work itself (temper/docs/design/domain/forge/status-agent.md, 1).
        STATUS => {
            assert!(tools == 0 || tools == families.ask.0, "source status tools");
            families.ask.0
        }
        COORDINATOR => {
            assert_ne!(tools & families.subscribe.0, 0, "the kept charter had the subscribe family");
            tools & !families.subscribe.0
        }
        // Roles propose a landing of their files, not a settings edit (roles-as-code.md, 5).
        13..=16 => {
            assert_ne!(tools & families.subscribe.0, 0, "the kept charter had the subscribe family");
            tools & !(families.subscribe.0 | families.settings)
        }
        // Copy chats steer their milestones' goals (temper/docs/design/protocol/configuration/stock.md, 3).
        temper_engine_domain::room::COPY_CHAT_CHARTER => tools | families.control.0 | families.propose.0,
        _ => tools,
    }
}

fn released_shell(charter: u32, shell: bool) -> bool {
    charter == IMPLEMENTER || shell
}

fn released_wake(charter: u32, part: usize, on: u32) -> u32 {
    match (charter, part) {
        (COORDINATOR, NEWS_PART) => on & !tasks::Reasons::TIMER.0,
        (13..=16, 1) => (on & !tasks::Reasons::TIMER.0) | tasks::Reasons::CADENCE.0,
        _ => on,
    }
}

fn release_words(
    charter: &mut jig_protocol_store::settings_v3::Charter,
    stock: &jig_domain_core::Charter,
    shared_changes: bool,
    parts: &[usize],
) {
    assert_eq!(
        charter.policy.instructions != stock.policy.instructions,
        shared_changes,
        "charter {} shared instructions change only as named",
        stock.number
    );
    if stock.number == IMPLEMENTER {
        const NEXT: &str = " `finish` runs the delivery checks.";
        const SENTENCE: &str = " Run checks in the foreground unless you have other work; if `shell` yields, collect its exit with `job`, not `wait`.";
        assert_word_edits(
            &charter.policy.instructions,
            &stock.policy.instructions,
            &[
                (NEXT, &format!("{SENTENCE}{NEXT}")),
                (
                    concat!(
                        "- **A red you didn't cause:** one your spec or the project lists as known passes. ",
                        "One listed nowhere refuses the check: if it isn't yours, `save`, then ask as below, ",
                        "naming the test and why it isn't yours.",
                    ),
                    concat!(
                        "- **An inherited red:** a failure recorded for the goal passes the check once your base ",
                        "contains the commit it was recorded at. If the check refuses a failure you did not cause, ",
                        "`save`, then ask your requester. In a goal's change, ask the goal to record it, giving ",
                        "the exact failure key and base commit the check reports and why it is inherited.",
                    ),
                ),
                (
                    "- **Not yours:** the project's design documents and drafts: what the code taught goes in your report.",
                    concat!(
                        "- **Documents follow the project's convention;** the design's decisions stay its designer's. ",
                        "Edit a document where your spec or the project's guide has you do so. In `finish`'s `raised`, ",
                        "one line each naming the document and section, give each place where what you built departs ",
                        "from the design or your spec, and each sentence you found false in a document you read; ",
                        "leave `raised` out when there is none.",
                    ),
                ),
            ],
        );
    }
    if stock.number == REVIEWER {
        assert_word_edits(
            &charter.policy.instructions,
            &stock.policy.instructions,
            &[
                (
                    "Then give your verdict: approve it, or request changes, saying what to change and why.",
                    concat!(
                        "Submit your verdict by calling `finish` with form `verdict` and label `1` to approve ",
                        "or `2` to request changes. Put your reasons in `text`, including what to change for label `2`."
                    ),
                ),
                (
                    "finish failed and say why: never request changes for that.",
                    "call `finish` with form `failure` and give the reason.",
                ),
            ],
        );
    }
    if stock.number == TRIAGER {
        release_triager(&charter.policy.instructions, &stock.policy.instructions);
    }
    if shared_changes {
        charter.policy.instructions.clone_from(&stock.policy.instructions);
    }
    assert_eq!(charter.parts.as_slice().len(), stock.parts.len());
    let changed_parts: Vec<_> = charter
        .parts
        .iter()
        .zip(&stock.parts)
        .enumerate()
        .filter_map(|(index, (old, new))| (old.instructions != new.instructions).then_some(index))
        .collect();
    assert_eq!(changed_parts, parts, "charter {} changes words only on named wakes", stock.number);
    for (index, (old, new)) in charter.parts.iter_mut().zip(&stock.parts).enumerate() {
        old.on = released_wake(stock.number, index, old.on);
        assert_eq!(old.on, new.on.0, "charter {} part {index} changes its wake only as named", stock.number);
        if parts.contains(&index) {
            match (stock.number, index) {
                (COORDINATOR, DESIGNER_PART) => release_designer(&old.instructions, &new.instructions),
                (COORDINATOR, QUESTION_PART) => release_question(&old.instructions, &new.instructions),
                (COORDINATOR, RESULTS_PART) => release_results(&old.instructions, &new.instructions),
                (13..=16, _) => release_role(stock.number, index, &old.instructions, &new.instructions),
                _ => {}
            }
            old.instructions.clone_from(&new.instructions);
        }
    }
}

fn release_designer(old: &[u8], stock: &[u8]) {
    assert_word_edits(
        old,
        stock,
        &[
            (
                "don't arrive: read the tree for state or `subscribe` to the change.",
                "don't arrive by default: read the tree for state, or mark the change `wake` (`amend` with `wake: true`).",
            ),
            (
                "; start independent surveys together to read in parallel. Usually ask per family of sites for readers of the touched",
                ", with independent surveys in parallel. Usually ask by family for readers of touched",
            ),
            (
                "failure, subscribed task, escalation, words or red wakes it.",
                concat!(
                    "failure, change marked `wake` or raising lines, escalation, words or red wakes it: ",
                    "a change with something to report wakes it by itself, so mark none `wake` just for that.",
                ),
            ),
            (
                "While waiting, even for your person's answer or a change that must land before delivery, `subscribe` and go on with independent work.",
                "While waiting for a change that must land before delivery, mark it `wake`. Go on with independent work while waiting for it or for your person's answer.",
            ),
            (
                "Patterns, not a procedure: take what fits this goal, skip what would be overkill, and do otherwise where you see a better way.",
                "Patterns, not a procedure: use what fits, skip overkill, and take a better way if you see one.",
            ),
            (
                "While they wait on design, send easy, certain work within minutes (an independent fix or a draft-given contract surface).",
                "Send easy, certain work within minutes (an independent fix or draft-given contract surface).",
            ),
            (
                "Send each as soon as certain; never hold a ready change for the rest of the design.",
                "Send each as soon as certain, without waiting for the rest of the design.",
            ),
            (
                "If cutting several changes, cut the first before designing the next part.\n",
                concat!(
                    "If cutting several changes, cut the first before designing the next part.\n",
                    "- **Shares:** give each live sibling its share of what both allocate (id ranges, style tokens, ",
                    "a count), since implementers can't reach each other.\n",
                ),
            ),
            (
                "- **Once delivered, a design section binds**",
                concat!(
                    "- **A spec repeats the standing rules** its change works under (fakes, fixtures, what not to ",
                    "touch): its implementer starts from the spec alone.\n",
                    "- **Once delivered, a design section binds**",
                ),
            ),
        ],
    );
}

fn release_results(old: &[u8], stock: &[u8]) {
    assert_word_edits(
        old,
        stock,
        &[
            (
                concat!(
                    ", or one subscribed to): check it against what your design assumes. Where it changes the plan, ",
                    "revise the design and deliver it, then amend or cut what follows, and update your note.",
                ),
                concat!(
                    ", one marked `wake`, or one whose result raises lines): check design assumptions. On a plan change, ",
                    "revise and deliver the design, then amend or cut what follows and update your note.",
                ),
            ),
            (") shows gaps or errors in design or spec", ") or its raised lines show gaps or errors in design or spec"),
            (
                "- **A failure:**",
                concat!(
                    "- **Raised lines:** read every result that raises lines, under `Raised:` after its words. ",
                    "For each line, fix the design, record the departure as **How this project keeps design** says, ",
                    "or amend what follows, and note it in your report note as handled.\n",
                    "- **A failure:**",
                ),
            ),
            (
                concat!(
                    "Release it when the cause has passed; amend it, then release it, when it needs more ",
                    "(a bound, a budget, a wider scope, a dependency); cancel it when its work is no longer the goal's; ",
                    "or pass it up to your person with `decide_escalation`, saying why. A change held past its questions ",
                    "passes its question up to you once you release it.",
                ),
                concat!(
                    "Release once its cause passes; amend before release if it needs more (bound, budget, scope, dependency); ",
                    "cancel it if its work isn't the goal's; or pass it up to your person with `decide_escalation`, saying why. ",
                    "A change held past its questions passes its question up to you when released.",
                ),
            ),
            (
                concat!(
                    "landing past its bounds, or closer held): read what failed and why. Release once the cause passes ",
                    "or an amendment naming it suffices. For landing work, cut into g, then release: ",
                    "the closer waits for it and lands the new head.",
                ),
                concat!(
                    "landing past bounds, or closer held): read what failed and why. Release once that cause ends ",
                    "or an amendment naming it suffices. Cut landing work into g before release: ",
                    "the closer waits and lands the new head.",
                ),
            ),
            (
                concat!(
                    "their answer. It settles that choice now: apply it before anything else (revise and deliver the design, ",
                    "amend or cut what it decides, answer the change waiting for it) and mark it settled in your note. ",
                    "Never park with an answer you have received written up as pending: record it with",
                ),
                concat!(
                    "apply their answer first: revise and deliver the design, amend or cut what it decides, answer the waiting change. ",
                    "Note it settled; never park with it pending. Record it with",
                ),
            ),
        ],
    );
}

fn release_triager(old: &[u8], stock: &[u8]) {
    // Starting work on its files replaces a role's proposal of settings (roles-as-code.md, 5).
    const OLD: &str = "Propose changes to your own rules, wakes or budget with `propose_settings`.";
    assert_word_edits(
        old,
        stock,
        &[
            (
                OLD,
                concat!(
                    "Use `start` to propose a change of your role's file in `.temper/roles/` for its wakes, topics, grant or budget, or of your charter's file in `.temper/charters/` for its rules.",
                    " Your person reviews and lands these changes through the project's rules."
                ),
            ),
            (
                concat!(
                    "`finding` tool's `defer`: `why` in a line, and `until` an answer you asked for, a task's end or a time at most six hours ahead. ",
                    "Defer what you mean to act on together rather than leave it, as \"grouping with 2/162 and 2/163\".",
                ),
                concat!(
                    "`finding` tool's `defer` until an answer you asked for, `why` in a line. ",
                    "Findings you mean to act on together go together: route them as one, or put them on the backlog.",
                ),
            ),
            (
                "description exactly `now`. Write it whole the first time,",
                concat!(
                    "description exactly `now`. Give `headline` in plain words: one line of at most 80 characters saying what this session did and where things stand. ",
                    "It becomes your Now's first line and your status on Team and in a talk. Give the rest in `body`. Write it whole the first time,",
                ),
            ),
            (
                "its spec your question, and subscribe to its result; a person has no task to message.",
                "its spec your question; its result reaches you by itself. A person has no task to message.",
            ),
        ],
    );
}

fn release_role(charter: u32, index: usize, old: &[u8], stock: &[u8]) {
    let edits: &[(&str, &str)] = match (charter, index) {
        (13, 0) => &[(
            "Subscribe to what concerns your work and set your timers. Set a timer for Mondays at 06:00 UTC, repeating every week, for your weekly report, and say in your Now that it is set. ",
            "",
        )],
        (_, 0) => &[("Subscribe to what concerns your work and set your timers. ", "")],
        (13, 1) => &[
            ("If your Now doesn't say that your weekly report's timer is set, set it. ", ""),
            ("Set the subscriptions and timers for what comes next, revise", "Revise"),
        ],
        (_, 1) => &[("Set the subscriptions and timers for what comes next, revise", "Revise")],
        _ => panic!("unnamed standing role part {index}"),
    };
    assert_word_edits(old, stock, edits);
}

fn release_question(old: &[u8], stock: &[u8]) {
    const EDITS: [(&str, &str); 4] = [
        (
            "- **Dependency failures:**",
            concat!(
                "- **An inherited red:** verify that it fails on the goal's branch and no live change owns it. ",
                "Call `red` with `act: record`, the exact failure key from the check, its reported base commit as ",
                "`at`, and why it is inherited. Answer that the change can run its check again.\n",
                "- **Dependency failures:**"
            ),
        ),
        (
            "An implementer checks its spec, asks, then waits idle: answer or defer before you go on with anything else. Read its words, question and only the cited code or design.",
            "An implementer checks its spec before asking, then waits idle: answer before you go on with anything else. Read its words, question and only the code or design they cite.",
        ),
        (
            concat!(
                "  defer the question until the dependency ends; answer only once it lands.\n",
                "  The engine relays your answer at once to the producer that started from it;\n",
                "  its next run first merges g's landing tip, then delivers.\n",
                "- **A question you can't answer yet:** defer it, with `message`'s `defer` form\n",
                "  to its asker, naming what you wait for (the answer to the question you\n",
                "  passed up, a task, or a time) and why. Never leave a question open without\n",
                "  answering or deferring it.",
            ),
            concat!(
                "  defer the question until the dependency's end (`message`'s `defer`, `until`\n",
                "  that task); answer only once it lands. The engine relays your\n",
                "  answer at once to the producer that started from it; its next run first merges\n",
                "  g's landing tip, then delivers.",
            ),
        ),
        (
            "\n\nRecord each answer, and whether the design changed, in your report note.",
            concat!(
                "\n- Never answer what you have not settled; an unresolved choice of your person's parks only what it names.\n",
                "\nRecord each answer, and whether the design changed, in your report note.",
            ),
        ),
    ];
    assert_word_edits(old, stock, &EDITS);
}

fn assert_word_edits(old: &[u8], stock: &[u8], edits: &[(&str, &str)]) {
    let mut expected = core::str::from_utf8(old).expect("kept charter words").to_owned();
    for &(before, after) in edits {
        assert_eq!(expected.matches(before).count(), 1, "each named words edit has one source: {before}");
        expected = expected.replacen(before, after, 1);
    }
    assert_eq!(
        expected,
        core::str::from_utf8(stock).expect("stock charter words"),
        "only the named edits change the instructions"
    );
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
