use crate::engine::application;
use crate::tests::new_core;
use crate::{
    Core, CoreRecord, Limits, Restored,
    settings::*,
    tests::{RESTORE_POLICY_BYTES, config, limits, restoring_sized_policy},
};
use crate::{
    Output,
    engine::{Peer, Request},
};
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Time};

#[path = "tests/returns.rs"]
mod model_returns;

fn numbered_value(current: &Current, kind: Setting, number: u32) -> (Setting, Value) {
    let mut value = current.value(kind).unwrap().clone();
    let setting = match &mut value {
        Value::Charter(v) => {
            v.number = number;
            Setting::Charter(number)
        }
        Value::Template(v) => {
            v.number = number;
            Setting::Template(number)
        }
        Value::Policy(_) => Setting::Policy(number),
        Value::Model(v) => {
            v.number = number;
            Setting::Model(number)
        }
        Value::Overlay(_)
        | Value::Rules(_)
        | Value::Limits(_)
        | Value::Provider(_)
        | Value::Worker(_)
        | Value::Application(_) => {
            unreachable!("numbered value")
        }
    };
    (setting, value)
}

fn numbered_defaults() -> (Current, crate::Settings, Limits, Box<[u16]>) {
    let mut configured = config(1);
    let (_, settings, mut limits, mut model) = catalogue_fixture();
    limits.tasks.charters = 2;
    limits.authority.projects = 2;
    model.number = 1;
    model.source = ModelSource::Stock;
    let mut t = template();
    t.number = 2;
    configured.defaults.templates = Box::new([t]);
    configured.defaults.models = Box::new([model]);
    configured.defaults.policies = Map::with_capacity(1);
    let mut policy = configured.seed_projects[0].policy.clone();
    policy.permissions = Box::new([]);
    configured.defaults.policies.insert(1, policy).unwrap();
    (Current::new(configured.defaults, &limits, &[]), settings, limits, configured.connectors)
}

#[test]
fn settings_numbers_reserve_stock_holes_and_bound_own_items() {
    let (current, settings, limits, connectors) = numbered_defaults();
    for kind in [Setting::Charter(1), Setting::Template(2), Setting::Policy(1), Setting::Model(1)] {
        for number in [0, 32, 33, 65] {
            let (setting, mut value) = numbered_value(&current, kind, number);
            if let Value::Model(v) = &mut value {
                v.model.name = b"own".as_slice().into();
            }
            let expected =
                if number == 33 { Ok(()) } else { Err(Failure { setting, fault: Fault::Range, detail: None }) };
            assert_eq!(
                check_change(&current, &[Item { setting, edit: Edit::Set(value) }], &settings, &connectors, &limits),
                expected,
                "{setting:?}"
            );
        }
        let mut value = current.value(kind).unwrap().clone();
        match &mut value {
            Value::Template(v) => v.grace = Some(Duration::from_secs(1)),
            Value::Model(v) => v.picker = false,
            Value::Charter(_) | Value::Policy(_) => {}
            Value::Overlay(_)
            | Value::Rules(_)
            | Value::Limits(_)
            | Value::Provider(_)
            | Value::Worker(_)
            | Value::Application(_) => {
                unreachable!("numbered value")
            }
        }
        assert_eq!(
            check_change(&current, &[Item { setting: kind, edit: Edit::Set(value) }], &settings, &connectors, &limits),
            Ok(())
        );
    }
}

#[test]
fn a_kept_charter_allows_its_edits_without_opening_stock_holes() {
    let (mut current, settings, mut limits, connectors) = numbered_defaults();
    limits.tasks.charters = 3;
    let (setting, value) = numbered_value(&current, Setting::Charter(1), 17);
    assert!(current.default_value(setting).is_none());
    current.changes.insert(setting, Changed { value: Some(value.clone()), revision: 1 }).unwrap();
    let mut edited = value;
    if let Value::Charter(charter) = &mut edited {
        charter.policy.instructions = b"edited".as_slice().into();
    }
    assert_eq!(
        check_change(&current, &[Item { setting, edit: Edit::Set(edited) }], &settings, &connectors, &limits),
        Ok(())
    );
    assert_eq!(
        check_change(&current, &[Item { setting, edit: Edit::Removed }], &settings, &connectors, &limits),
        Ok(())
    );
    for (number, admitted) in [(18, false), (33, true), (65, false)] {
        let (setting, value) = numbered_value(&current, Setting::Charter(1), number);
        assert_eq!(
            check_change(&current, &[Item { setting, edit: Edit::Set(value) }], &settings, &connectors, &limits),
            if admitted { Ok(()) } else { Err(Failure { setting, fault: Fault::Range, detail: None }) }
        );
    }
}

#[test]
fn a_template_set_names_the_stock_hole_and_past_the_last_number_as_range() {
    let (current, settings, limits, connectors) = numbered_defaults();
    for number in [9, 65] {
        let (setting, value) = numbered_value(&current, Setting::Template(2), number);
        assert_eq!(
            check_change(&current, &[Item { setting, edit: Edit::Set(value) }], &settings, &connectors, &limits),
            Err(Failure { setting: Setting::Template(number), fault: Fault::Range, detail: None })
        );
    }
}

#[test]
fn old_stock_hole_changes_can_be_cleared_and_withdrawn_models_stay() {
    let (mut current, settings, limits, connectors) = numbered_defaults();
    for kind in [Setting::Charter(1), Setting::Template(2), Setting::Policy(1), Setting::Model(1)] {
        let (setting, mut value) = numbered_value(&current, kind, 9);
        if let Value::Model(v) = &mut value {
            v.model.name = b"old".as_slice().into();
        }
        current.changes.insert(setting, Changed { value: Some(value), revision: 2 }).unwrap();
        let items = [Item { setting, edit: Edit::Removed }];
        assert_eq!(check_change(&current, &items, &settings, &connectors, &limits), Ok(()));
        apply(&mut current, &items, 3);
        if kind == Setting::Model(1) {
            assert!(current.value(setting).unwrap().as_model().unwrap().withdrawn);
            assert_eq!(check_change(&current, &[], &settings, &connectors, &limits), Ok(()));
        } else {
            assert!(!current.changed(setting));
            assert!(current.value(setting).is_none());
        }
    }
}

#[test]
fn numbers_precede_references_and_defaults_have_the_stock_bound() {
    let (mut current, settings, limits, connectors) = numbered_defaults();
    let (setting, mut value) = numbered_value(&current, Setting::Template(2), 9);
    if let Value::Template(v) = &mut value {
        v.executor = people::TemplateExecutor::Charter(31);
    }
    assert_eq!(
        check_change(&current, &[Item { setting, edit: Edit::Set(value) }], &settings, &connectors, &limits),
        Err(Failure { setting, fault: Fault::Range, detail: None })
    );
    let (setting, value) = numbered_value(&current, Setting::Template(2), 40);
    current.defaults.insert(setting, Default { value, revision: 1 }).unwrap();
    assert_eq!(
        check(&current, &settings, &connectors, &limits),
        Err(Failure { setting, fault: Fault::Range, detail: None })
    );
}

fn template() -> Template {
    Template {
        cadence: None,
        name: None,
        resources: Box::new([]),
        number: 1,
        shown: Box::from(b"chat".as_slice()),
        executor: people::TemplateExecutor::Charter(1),
        contract: tasks::Contract::Report { words: 1 },
        shallower: 0,
        budget: people::TemplateBudget::Given,
        deadline: people::TemplateDeadline::None,
        tracked: None,
        flags: tasks::Flags::PLAIN,
        label: 0,
        grace: None,
        llm: None,
    }
}
fn charter(current: &mut Current) -> &mut Charter {
    match &mut current.defaults.get_mut(&Setting::Charter(1)).unwrap().value {
        Value::Charter(value) => value,
        Value::Template(_) | Value::Policy(_) | Value::Rules(_) | Value::Limits(_) => unreachable!(),
        Value::Overlay(_) | Value::Provider(_) | Value::Worker(_) | Value::Model(_) | Value::Application(_) => {
            unreachable!("an application's setting: apps-core")
        }
    }
}
#[test]
fn lookups_apply_sets_removals_additions_and_resets_without_a_third_set() {
    let mut current = Current::new(config(1).defaults, &limits(), &[]);
    let original = current.charter(1).unwrap().clone();
    let mut changed = original.clone();
    changed.spend += 1;
    current
        .changes
        .insert(Setting::Charter(1), Changed { value: Some(Value::Charter(Box::new(changed.clone()))), revision: 2 })
        .unwrap();
    assert_eq!(current.charter(1), Some(&changed));
    current.changes.insert(Setting::Charter(1), Changed { value: None, revision: 3 }).unwrap();
    assert!(current.charter(1).is_none());
    let mut added = original.clone();
    added.number = 2;
    current
        .changes
        .insert(Setting::Charter(2), Changed { value: Some(Value::Charter(Box::new(added.clone()))), revision: 4 })
        .unwrap();
    assert_eq!(current.charter(2), Some(&added));
    current.changes.remove(&Setting::Charter(1));
    assert_eq!(current.charter(1), Some(&original));
    assert_eq!(
        current.offered().as_slice(),
        &[
            Setting::Charter(1),
            Setting::Charter(2),
            Setting::Rules,
            Setting::Worker(1),
            Setting::Worker(2),
            Setting::Provider(1),
            Setting::Limits,
        ]
    );
}
#[expect(clippy::too_many_lines, reason = "one whole-set fixture case for each settings fault")]
fn fault_case(fault: Fault) {
    let mut config = config(1);
    let mut limits = limits();
    let mut policy = config.seed_projects[0].policy.clone();
    policy.permissions = Box::new([]);
    config.defaults.policies = Map::with_capacity(1);
    config.defaults.policies.insert(1, policy.clone()).unwrap();
    config.defaults.templates = Box::new([template()]);
    let mut current = Current::new(config.defaults, &limits, &[]);
    let setting = match fault {
        Fault::Shape => {
            let count = limits.run_bytes.checked_add(1).expect("one past the run bound");
            let mut bytes = List::with_capacity(count);
            for _ in 0..count {
                bytes.push(b'x').expect("instruction byte count");
            }
            charter(&mut current).policy.instructions = bytes.into_boxed();
            Setting::Charter(1)
        }
        Fault::Count => {
            limits.tasks.charters = 2;
            let original = current.charter(1).unwrap().clone();
            let extra = limits.tasks.charters.checked_add(1).expect("one past the charter bound");
            for number in 2..=extra {
                let mut value = original.clone();
                value.number = number;
                current
                    .defaults
                    .insert(Setting::Charter(number), Default { value: Value::Charter(Box::new(value)), revision: 1 })
                    .unwrap();
            }
            Setting::Charter(extra)
        }
        Fault::Reference => {
            let mut value = template();
            value.executor = people::TemplateExecutor::Charter(999);
            current
                .changes
                .insert(Setting::Template(1), Changed { value: Some(Value::Template(Box::new(value))), revision: 2 })
                .unwrap();
            Setting::Template(1)
        }
        Fault::Rules => {
            policy.policy.period_spend =
                current.rules().period_spend.checked_add(1).expect("one past the policy period bound");
            current
                .changes
                .insert(Setting::Policy(1), Changed { value: Some(Value::Policy(Box::new(policy))), revision: 2 })
                .unwrap();
            Setting::Policy(1)
        }
        Fault::Budget => {
            let value = charter(&mut current);
            value.policy.turns = value.policy.reserve_turns;
            Setting::Charter(1)
        }
        Fault::Grace => {
            let mut value = template();
            value.grace = Some(Duration::from_secs(86_400));
            current
                .changes
                .insert(Setting::Template(1), Changed { value: Some(Value::Template(Box::new(value))), revision: 2 })
                .unwrap();
            Setting::Template(1)
        }
        Fault::Owner => {
            policy.policy.roles[0].requests = authority::Requests(authority::Requests::ALL.0 & !1);
            current
                .changes
                .insert(Setting::Policy(1), Changed { value: Some(Value::Policy(Box::new(policy))), revision: 2 })
                .unwrap();
            Setting::Policy(1)
        }
        Fault::Range => {
            let mut value = template();
            value.number = 65;
            current
                .changes
                .insert(Setting::Template(65), Changed { value: Some(Value::Template(Box::new(value))), revision: 2 })
                .unwrap();
            Setting::Template(65)
        }
        Fault::Cadence => unreachable!("checked with both endings and period bounds below"),
        Fault::Accounts | Fault::Linked | Fault::Judged | Fault::Name => {
            unreachable!("an application's setting: apps-core")
        }
    };
    let detail = if fault == Fault::Shape {
        let charter = current.charter(1).unwrap();
        Some(people::SettingDetail {
            member: people::SettingMember::StoredPolicy,
            document: 0,
            segment: 0,
            rule: people::SettingRule::Maximum,
            supplied: u32::try_from(
                crate::limits::policy_owned_bytes(&charter.policy)
                    .unwrap()
                    .checked_add(crate::limits::parts_owned_bytes(&charter.parts).unwrap())
                    .unwrap(),
            )
            .unwrap(),
            bound: limits.run_bytes,
        })
    } else {
        None
    };
    assert_eq!(
        check(&current, &config.settings, &config.connectors, &limits),
        Err(Failure { setting, fault, detail }),
        "{fault:?}"
    );
}

#[test]
fn the_whole_check_names_shape_and_its_setting() {
    fault_case(Fault::Shape);
}
#[test]
fn the_whole_check_names_range_and_its_setting() {
    fault_case(Fault::Range);
}
#[test]
fn the_whole_check_names_count_and_its_setting() {
    fault_case(Fault::Count);
}
#[test]
fn the_whole_check_names_reference_and_its_setting() {
    fault_case(Fault::Reference);
}
#[test]
fn the_whole_check_names_rules_and_its_setting() {
    fault_case(Fault::Rules);
}
#[test]
fn the_whole_check_names_budget_and_its_setting() {
    fault_case(Fault::Budget);
}
#[test]
fn the_whole_check_names_grace_and_its_setting() {
    fault_case(Fault::Grace);
}
#[test]
fn the_whole_check_names_owner_and_its_setting() {
    fault_case(Fault::Owner);
}

#[test]
fn pruning_a_lowered_history_limit_uses_only_the_commits_remaining_room() {
    let (writes, oldest) = revision_writes(None, List::with_capacity(0), 1, 1, 20, 2, 4);
    assert_eq!(oldest, 4);
    assert_eq!(writes.len(), 4);
    let crate::Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Extent { oldest: stored, .. }))) =
        &writes.as_slice()[3]
    else {
        panic!("the extent closes the pruning commit")
    };
    assert_eq!(*stored, 4);
    let (writes, oldest) = revision_writes(None, List::with_capacity(0), oldest, 1, 20, 2, 32);
    assert_eq!(oldest, 18);
    assert_eq!(writes.len(), 15);
    let (writes, oldest) = revision_writes(None, List::with_capacity(0), oldest, 1, 20, 2, 32);
    assert!(writes.is_empty());
    assert_eq!(oldest, 18);
}

#[test]
fn the_whole_check_refuses_unconfigured_model_bits() {
    let config = config(1);
    let mut current = Current::new(config.defaults, &limits(), &[]);
    let mut rules = current.rules().clone();
    rules.ceiling.models = authority::Models::Named(2);
    current
        .changes
        .insert(Setting::Rules, Changed { value: Some(Value::Rules(Box::new(rules))), revision: 2 })
        .unwrap();
    assert_eq!(
        check(&current, &config.settings, &config.connectors, &limits()),
        Err(Failure { setting: Setting::Rules, fault: Fault::Reference, detail: None })
    );
}
#[test]
fn the_whole_check_refuses_unconfigured_contract_connectors() {
    let config = config(1);
    let mut current = Current::new(config.defaults, &limits(), &[]);
    let mut value = template();
    value.number = 33;
    value.contract = tasks::Contract::Change { connector: u16::MAX, kind: 1, words: 1, choices: Box::new([]) };
    current
        .changes
        .insert(Setting::Template(33), Changed { value: Some(Value::Template(Box::new(value))), revision: 2 })
        .unwrap();
    assert_eq!(
        check(&current, &config.settings, &config.connectors, &limits()),
        Err(Failure { setting: Setting::Template(33), fault: Fault::Reference, detail: None })
    );
}

/// A default charter's name that no default holds is the deployment's own model, as the
/// items leave it and with its speeds.
#[test]
fn a_default_charter_resolves_a_name_only_the_deployments_model_holds() {
    let (mut current, settings, limits, connectors) = numbered_defaults();
    let (_, _, _, mut own) = catalogue_fixture();
    own.model.name = b"own".as_slice().into();
    let named = charter(&mut current);
    named.policy.model = own.model.clone();
    named.policy.alternatives = Box::new([]);
    named.rest = false;
    let refused = Err(Failure { setting: Setting::Charter(1), fault: Fault::Reference, detail: None });
    assert_eq!(check(&current, &settings, &connectors, &limits), refused, "no default or change holds the name");
    let model = Setting::Model(own.number);
    current.changes.insert(model, Changed { value: Some(Value::Model(Box::new(own))), revision: 2 }).unwrap();
    assert_eq!(check(&current, &settings, &connectors, &limits), Ok(()));
    for edit in [Edit::Reset, Edit::Removed] {
        let items = [Item { setting: model, edit }];
        for defaults in [true, false] {
            assert_eq!(
                check::check_set(&current, defaults, &items, &settings, &connectors, &limits),
                refused,
                "{items:?}, defaults {defaults}"
            );
        }
    }
    charter(&mut current).policy.model.speed = Some(b"fast".as_slice().into());
    assert_eq!(check(&current, &settings, &connectors, &limits), refused, "the own model declares no fast speed");
}

fn requester_template_check(executor: people::TemplateExecutor, conversation: bool, fault: Option<Fault>) {
    let mut config = config(1);
    let mut value = template();
    value.executor = executor;
    value.flags = tasks::Flags {
        ended_by: tasks::EndedBy::Requester,
        conversation,
        listed: true,
        retention: tasks::Retention::Kept,
    };
    config.defaults.templates = Box::new([value.clone()]);
    let current = Current::new(config.defaults, &limits(), &[]);
    let expected = match fault {
        None => Ok(()),
        Some(fault) => Err(Failure { setting: Setting::Template(1), fault, detail: None }),
    };
    assert_eq!(check(&current, &config.settings, &config.connectors, &limits()), expected);
    let items = [Item { setting: Setting::Template(1), edit: Edit::Set(Value::Template(Box::new(value.clone()))) }];
    assert_eq!(check_change(&current, &items, &config.settings, &config.connectors, &limits()), expected);
    assert_eq!(
        templates::valid_executor(
            &value,
            executor,
            &[current.charter(1).expect("configured charter").clone()],
            &config.settings.models
        ),
        fault.is_none()
    );
    assert_eq!(templates::valid_current_executor(&current, &config.settings, &value, executor), fault.is_none());
}

#[test]
fn chosen_requester_templates_admit_gatherings_and_conversations() {
    for conversation in [false, true] {
        requester_template_check(people::TemplateExecutor::Chosen, conversation, None);
    }
}

#[test]
fn a_nonconversation_charter_template_cannot_end_by_requester() {
    requester_template_check(people::TemplateExecutor::Charter(1), false, Some(Fault::Shape));
}

#[test]
fn decision_edits_apply_each_kind_over_defaults_and_additions() {
    let limits = limits();
    let mut config = config(1);
    config.defaults.templates = Box::new([template()]);
    let policy = config.seed_projects[0].policy.clone();
    config.defaults.policies = Map::with_capacity(1);
    config.defaults.policies.insert(1, policy).unwrap();
    let mut current = Current::new(config.defaults, &limits, &[]);
    for setting in [Setting::Charter(1), Setting::Template(1), Setting::Policy(1), Setting::Rules] {
        let original = current.value(setting).unwrap().clone();
        let items = [Item { setting, edit: Edit::Set(original.clone()) }];
        assert!(!changes_current(&current, &items));
        apply(&mut current, &items, 2);
        assert_eq!(current.value(setting), Some(&original));
        assert_eq!(current.changes.get(&setting).unwrap().revision, 2);
        let reset = [Item { setting, edit: Edit::Reset }];
        let (writes, _) = apply(&mut current, &reset, 3);
        let mut saved_reset = false;
        for write in writes.as_slice() {
            if let crate::Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Default {
                setting: saved,
                default,
            }))) = write
            {
                saved_reset |= *saved == setting && default.revision == 3;
            }
        }
        assert!(saved_reset);
        assert_eq!(current.lookup(setting).1, Some((false, 3)));
        assert!(!current.changed(setting));
        if setting == Setting::Rules {
            assert_eq!(
                change_shape(&[Item { setting, edit: Edit::Removed }], &limits),
                Err(Failure { setting, fault: Fault::Shape, detail: None })
            );
        } else {
            let removed = [Item { setting, edit: Edit::Removed }];
            assert!(changes_current(&current, &removed));
            apply(&mut current, &removed, 4);
            assert!(current.value(setting).is_none());
            assert!(!changes_current(&current, &removed));
            apply(&mut current, &reset, 5);
            assert_eq!(current.value(setting), Some(&original));
        }
        let added = match original {
            Value::Charter(mut value) => {
                value.number = 33;
                Some((Setting::Charter(33), Value::Charter(value)))
            }
            Value::Template(mut value) => {
                value.number = 33;
                Some((Setting::Template(33), Value::Template(value)))
            }
            Value::Policy(value) => Some((Setting::Policy(33), Value::Policy(value))),
            Value::Rules(_) | Value::Limits(_) => None,
            Value::Overlay(_) | Value::Provider(_) | Value::Worker(_) | Value::Model(_) | Value::Application(_) => {
                unreachable!("an application's setting: apps-core")
            }
        };
        if let Some((setting, value)) = added {
            for erase in [Edit::Removed, Edit::Reset] {
                apply(&mut current, &[Item { setting, edit: Edit::Set(value.clone()) }], 6);
                assert_eq!(current.value(setting), Some(&value));
                apply(&mut current, &[Item { setting, edit: erase }], 7);
                assert!(!current.changed(setting));
                assert!(current.value(setting).is_none());
            }
        }
    }
    assert!(!changes_current(&current, &[]));
}

#[test]
fn zero_numbered_edits_and_repeated_settings_are_malformed() {
    let limits = limits();
    for setting in [Setting::Charter(0), Setting::Template(0), Setting::Policy(0)] {
        for edit in [Edit::Removed, Edit::Reset] {
            assert_eq!(
                change_shape(&[Item { setting, edit }], &limits),
                Err(Failure { setting, fault: Fault::Shape, detail: None })
            );
        }
    }
    let setting = Setting::Template(1);
    assert_eq!(
        change_shape(&[Item { setting, edit: Edit::Removed }, Item { setting, edit: Edit::Reset }], &limits),
        Err(Failure { setting, fault: Fault::Shape, detail: None })
    );
}

#[test]
fn current_lookup_keeps_each_kinds_default_change_and_removal_origin() {
    let mut config = config(1);
    config.defaults.templates = Box::new([template()]);
    config.defaults.policies = Map::with_capacity(1);
    config.defaults.policies.insert(1, config.seed_projects[0].policy.clone()).unwrap();
    let mut current = Current::new(config.defaults, &limits(), &[]);
    for setting in [Setting::Charter(1), Setting::Template(1), Setting::Policy(1), Setting::Rules] {
        let default = current.value(setting).unwrap().clone();
        assert_eq!(current.lookup(setting), (Some(&default), Some((false, 1))));
        current.changes.insert(setting, Changed { value: Some(default.clone()), revision: 2 }).unwrap();
        assert_eq!(current.lookup(setting), (Some(&default), Some((true, 2))));
        current.changes.insert(setting, Changed { value: None, revision: 3 }).unwrap();
        assert_eq!(current.lookup(setting), (None, Some((true, 3))));
        let _writes = apply(&mut current, &[Item { setting, edit: Edit::Reset }], 4);
        assert_eq!(current.lookup(setting), (Some(&default), Some((false, 4))));
    }
    assert_eq!(current.lookup(Setting::Template(999)), (None, None));
}

fn stored_policy_change(bytes: u64) -> (Core, Limits, Record) {
    let (mut core, limits, configured) = restoring_sized_policy(bytes);
    let mut defaults = List::with_capacity(core.settings.current.defaults.len());
    for (&setting, default) in &core.settings.current.defaults {
        defaults.push(Record::Default { setting, default: default.clone() }).expect("stored default count");
    }
    for record in defaults.into_boxed() {
        let _restored = core.restore_core(CoreRecord::Settings(record), &limits);
    }
    for record in [
        Record::Revision {
            history: false,
            revision: Revision {
                head: core.settings.current.head.clone(),
                items: Box::new([]),
                applications: Box::default(),
            },
        },
        Record::Extent { oldest: 0, keys: 1 },
    ] {
        let _restored = core.restore_core(CoreRecord::Settings(record), &limits);
    }
    let changed = Record::Changed {
        setting: Setting::Policy(33),
        changed: Changed { revision: 1, value: Some(Value::Policy(Box::new(configured))) },
    };
    (core, limits, changed)
}

#[test]
fn oversized_settings_policy_restore_keeps_its_named_failure() {
    let oversized = RESTORE_POLICY_BYTES.checked_add(1).expect("one past the policy byte budget");
    let (mut core, limits, record) = stored_policy_change(oversized);
    assert_eq!(core.restore_core(CoreRecord::Settings(record), &limits), Restored::Rejected);
    let failure = crate::start::Failure::Settings {
        failure: Failure { setting: Setting::Policy(33), fault: Fault::Shape, detail: None },
        changed: true,
    };
    assert_eq!(core.start_failure(), Some(failure.clone()));
    assert_eq!(core.start_failure(), Some(failure.clone()));
    assert!(!core.settings.current.changed(Setting::Policy(33)));
    assert!(!core.start_opened());
}

#[test]
fn settings_policy_restore_admits_the_policy_byte_budget() {
    let (mut core, limits, record) = stored_policy_change(RESTORE_POLICY_BYTES);
    assert_eq!(core.restore_core(CoreRecord::Settings(record), &limits), Restored::Live);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    assert!(core.settings_restored(&env));
    assert_eq!(core.start_failure(), None);
    assert!(core.settings.current.policy(33).is_some());
}

fn version_head(core: &Core, revision: u32) -> Head {
    Head { number: revision, against: revision.saturating_sub(1), ..core.settings.current.head.clone() }
}
fn held_fixture() -> (Core, Limits) {
    let (mut core, limits) = crate::tests::core();
    let mut charter = core.charter(1).unwrap().clone();
    charter.number = 7;
    charter.spend = 1;
    core.settings.current.defaults.remove(&Setting::Charter(1)).unwrap();
    core.settings
        .current
        .defaults
        .insert(Setting::Charter(7), Default { value: Value::Charter(Box::new(charter)), revision: 1 })
        .unwrap();
    (core, limits)
}
fn version_edit(core: &mut Core, limits: &Limits, number: u32, charter: u32, edit: Edit, keep_previous: bool) {
    let previous = core.settings.current.newest();
    let items = [Item { setting: Setting::Charter(charter), edit }];
    let plan = core.settings.held.plan(
        &core.settings.current,
        &items,
        number,
        if keep_previous { Some(previous) } else { None },
        limits,
    );
    assert!(plan.versions() <= limits.settings.versions);
    let mut out = skein_lib::Queue::with_capacity(64);
    core.settings.held.retain(&core.settings.current, &plan, &mut out);
    if keep_previous {
        core.settings.held.heads.insert(previous, core.settings.current.head.clone()).unwrap();
    }
    let _writes = apply(&mut core.settings.current, &items, number);
    core.settings.current.head = version_head(core, number);
}
fn version_value(core: &Core, charter: u32, spend: u64) -> Edit {
    let source = match core.charter(charter) {
        Some(charter) => charter,
        None => core.charter(7).unwrap(),
    };
    let mut value = source.clone();
    value.number = charter;
    value.spend = spend;
    Edit::Set(Value::Charter(Box::new(value)))
}
fn held_versions() -> (Core, Limits) {
    let (mut core, limits) = held_fixture();
    let edit = version_value(&core, 7, 3);
    version_edit(&mut core, &limits, 3, 7, edit, true);
    core.settings.current.head = version_head(&core, 4);
    let edit = version_value(&core, 7, 5);
    version_edit(&mut core, &limits, 5, 7, edit, true);
    core.settings.current.head = version_head(&core, 6);
    (core, limits)
}
#[test]
fn a_revision_reads_the_latest_version_at_or_before_it() {
    let (core, _) = held_versions();
    for (revision, expected) in [(1, 1), (4, 3), (6, 5)] {
        assert_eq!(core.charter_at(7, revision).unwrap().spend, expected);
    }
    assert_eq!(
        core.charter_at(7, 1),
        core.settings.held.versions.get(&VersionKey { charter: 7, revision: 1 }).unwrap().charter.as_deref()
    );
    assert!(core.charter_at(7, 2).is_none());
}
#[test]
fn a_removal_is_a_version_from_which_the_charter_is_not_offered() {
    let (mut core, limits) = held_fixture();
    let edit = version_value(&core, 8, 2);
    version_edit(&mut core, &limits, 2, 8, edit, false);
    core.settings.current.head = version_head(&core, 3);
    version_edit(&mut core, &limits, 4, 8, Edit::Removed, true);
    core.settings.current.head = version_head(&core, 5);
    assert!(!core.settings.current.changed(Setting::Charter(8)));
    assert_eq!(core.charter_at(8, 3).unwrap().spend, 2);
    assert!(core.charter_at(8, 5).is_none());
    assert!(core.charter(8).is_none());
    assert!(core.settings.held.versions.get(&VersionKey { charter: 8, revision: 4 }).unwrap().charter.is_none());
}
#[test]
fn versions_no_held_revision_reads_are_dropped() {
    let (mut core, limits) = held_versions();
    core.settings.held.heads.remove(&1).unwrap();
    let plan = core.settings.held.plan(&core.settings.current, &[], core.settings.current.newest(), None, &limits);
    let mut out = skein_lib::Queue::with_capacity(64);
    core.settings.held.retain(&core.settings.current, &plan, &mut out);
    assert!(!core.settings.held.versions.contains_key(&VersionKey { charter: 7, revision: 1 }));
    assert!(core.settings.held.versions.contains_key(&VersionKey { charter: 7, revision: 3 }));
    assert_eq!(core.charter_at(7, 4).unwrap().spend, 3);
}

#[test]
fn releasing_multiple_revisions_writes_one_extent_after_all_copies_and_erases() {
    let (mut core, mut limits) = held_versions();
    limits.settings.revisions = 2;
    limits.settings.versions = 2;
    core.settings.current.oldest = 0;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = skein_lib::Queue::with_capacity(release_writes(&limits).unwrap());
    core.release_revision(&env, 4, &mut out);
    core.release_revision(&env, 1, &mut out);

    core.finish_extent(0, &mut out);
    assert_eq!(out.len(), 7, "two copies, two Held erases, two Charter erases and one extent");
    let mut extents = 0_u32;
    for request in &out {
        if let Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(CoreRecord::Settings(
            Record::Extent { oldest, .. },
        ))))) = request
        {
            extents += 1;
            assert_eq!(*oldest, 1);
        }
    }
    assert_eq!(extents, 1);
    for _ in 0_u32..6 {
        let Some(Output::Port(Request::Write(write))) = out.pop() else { panic!("revision write") };
        if let crate::Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Extent { .. }))) = write {
            panic!("extent follows every revision write");
        }
    }
    let Some(Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(CoreRecord::Settings(
        Record::Extent { oldest: 1, .. },
    )))))) = out.pop()
    else {
        panic!("extent follows every revision write")
    };
    assert!(out.is_empty());
}
#[test]
fn a_reset_is_a_version_made_at_the_reset() {
    let (mut core, limits) = held_fixture();
    let original = core.charter(7).unwrap().clone();
    let edit = version_value(&core, 7, 3);
    version_edit(&mut core, &limits, 3, 7, edit, false);
    core.settings.current.head = version_head(&core, 4);
    version_edit(&mut core, &limits, 5, 7, Edit::Reset, true);
    assert!(!core.settings.current.changed(Setting::Charter(7)));
    assert_eq!(core.settings.current.lookup(Setting::Charter(7)).1, Some((false, 5)));
    core.settings.current.head = version_head(&core, 6);
    let edit = version_value(&core, 7, 7);
    version_edit(&mut core, &limits, 7, 7, edit, true);
    assert_eq!(core.charter_at(7, 4).unwrap().spend, 3);
    assert_eq!(core.charter_at(7, 6), Some(&original));
    assert_eq!(core.charter_at(7, 7).unwrap().spend, 7);
}
#[test]
fn an_erased_removal_bars_older_versions_from_later_revisions() {
    let (mut core, limits) = held_fixture();
    let edit = version_value(&core, 8, 2);
    version_edit(&mut core, &limits, 2, 8, edit, false);
    core.settings.current.head = version_head(&core, 3);
    version_edit(&mut core, &limits, 4, 8, Edit::Removed, true);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    core.tell_replaced_settings(&env, false, true);
    assert!(core.tasks.charter_models(8, 3).is_some());
    assert!(core.tasks.charter_models(8, 4).is_none());
    core.settings.current.head = version_head(&core, 5);
    let edit = version_value(&core, 8, 6);
    version_edit(&mut core, &limits, 6, 8, edit, true);
    assert_eq!(core.charter_at(8, 3).unwrap().spend, 2);
    assert!(core.charter_at(8, 5).is_none());
    assert_eq!(core.charter_at(8, 6).unwrap().spend, 6);
    core.settings.held.heads.remove(&3).unwrap();
    let plan = core.settings.held.plan(&core.settings.current, &[], core.settings.current.newest(), None, &limits);
    let mut out = skein_lib::Queue::with_capacity(64);
    core.settings.held.retain(&core.settings.current, &plan, &mut out);
    assert!(!core.settings.held.versions.contains_key(&VersionKey { charter: 8, revision: 2 }));
    assert!(core.charter_at(8, 5).is_none());
}

#[test]
fn a_barrier_leaves_with_the_last_older_value_even_while_absence_is_held() {
    let (mut core, limits) = held_fixture();
    let edit = version_value(&core, 8, 2);
    version_edit(&mut core, &limits, 2, 8, edit, false);
    core.settings.current.head = version_head(&core, 3);
    version_edit(&mut core, &limits, 4, 8, Edit::Removed, true);
    core.settings.held.heads.insert(4, version_head(&core, 4)).unwrap();
    core.settings.current.head = version_head(&core, 5);
    core.settings.held.heads.remove(&3).unwrap();
    let plan = core.settings.held.plan(&core.settings.current, &[], 5, None, &limits);
    let mut out = skein_lib::Queue::with_capacity(64);
    core.settings.held.retain(&core.settings.current, &plan, &mut out);
    assert!(core.settings.held.versions.is_empty());
    assert!(core.charter_at(8, 4).is_none());
    assert!(core.charter_at(8, 5).is_none());
}

#[test]
fn removal_markers_fit_beside_offered_charters_and_held_versions() {
    let (mut core, mut limits) = held_fixture();
    limits.tasks.charters = 2;
    limits.settings.versions = 1;
    let mut unchanged = core.charter(7).unwrap().clone();
    unchanged.number = 9;
    core.settings
        .current
        .defaults
        .insert(Setting::Charter(9), Default { value: Value::Charter(Box::new(unchanged)), revision: 1 })
        .unwrap();
    let items = [
        Item { setting: Setting::Charter(7), edit: Edit::Removed },
        Item { setting: Setting::Charter(8), edit: version_value(&core, 8, 2) },
    ];
    let plan = core.settings.held.plan(&core.settings.current, &items, 2, Some(1), &limits);
    assert_eq!(plan.versions(), 1, "the newest removal consumes no extra version");
    let mut out = skein_lib::Queue::with_capacity(64);
    core.settings.held.retain(&core.settings.current, &plan, &mut out);
    core.settings.held.heads.insert(1, core.settings.current.head.clone()).unwrap();
    let _writes = apply(&mut core.settings.current, &items, 2);
    core.settings.current.head = version_head(&core, 2);
    let models = charters::held_models(&core, &limits);
    assert_eq!(models.len(), 4);
    assert_eq!(core.settings.held.versions.len(), 1);
    assert!(core.charter_at(7, 1).is_some());
    assert!(core.charter_at(7, 2).is_none());
    let mut tasks_out = skein_lib::Queue::uncapped();
    tasks::step(
        &mut core.tasks,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.tasks },
        tasks::Event::Charters {
            newest: 2,
            charters: models,
            catalogue: charters::catalogue(&core.settings.configured),
        },
        &mut tasks_out,
    );
    assert!(tasks_out.is_empty());
    assert!(core.tasks.charter_models(7, 1).is_some());
    assert!(core.tasks.charter_models(7, 2).is_none());
    assert!(core.tasks.charter_models(8, 2).is_some());
    assert!(core.tasks.charter_models(9, 2).is_some());
}

fn restore_settings_fixture() -> (Core, Limits) {
    let limits = limits();
    let mut core = new_core(config(41), &limits).unwrap();
    let _start = core.start_begin(false, Wall::EPOCH);
    let mut defaults = List::with_capacity(core.settings.current.defaults.len());
    for (&setting, default) in &core.settings.current.defaults {
        let mut default = default.clone();
        if let Setting::Charter(_) = setting {
            default.revision = 2;
        }
        defaults.push(Record::Default { setting, default }).unwrap();
    }
    for row in defaults.into_boxed() {
        assert!(core.restore_setting(row, &limits));
    }
    assert!(core.restore_setting(Record::Extent { oldest: 0, keys: 1 }, &limits));
    (core, limits)
}

fn restore_head(core: &mut Core, limits: &Limits, number: u32) -> bool {
    let head = version_head(core, number);
    core.restore_setting(
        Record::Revision {
            history: false,
            revision: Revision { head, items: Box::new([]), applications: Box::default() },
        },
        limits,
    )
}

#[test]
fn two_held_rows_and_a_charter_row_restore_before_tasks() {
    for order in [[1, 2], [2, 1]] {
        let (mut core, limits) = restore_settings_fixture();
        let charter = core.charter(1).unwrap().clone();
        for number in order {
            assert!(restore_head(&mut core, &limits, number));
        }
        assert!(core.restore_setting(
            Record::Charter {
                charter: 1,
                revision: 1,
                value: CharterVersion { named: None, overlay: None, charter: Some(Box::new(charter.clone())) },
            },
            &limits
        ));
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        assert!(core.settings_restored(&env));
        assert_eq!(core.settings.current.newest(), 2);
        assert_eq!(core.settings.held.heads.len(), 1);
        assert_eq!(core.settings.held.heads.get(&1).unwrap().number, 1);
        assert_eq!(
            core.settings.held.versions.get(&VersionKey { charter: 1, revision: 1 }).unwrap().charter.as_deref(),
            Some(&charter)
        );
        assert!(core.tasks.charter_models(1, 1).is_some());
        assert!(!restore_head(&mut core, &limits, 3), "the settings range has ended");
    }
}

#[test]
fn a_charter_row_past_the_limit_refuses_without_retaining_it() {
    let (mut core, mut limits) = restore_settings_fixture();
    limits.settings.versions = 0;
    assert!(restore_head(&mut core, &limits, 2));
    assert!(!core.restore_setting(
        Record::Charter {
            charter: 1,
            revision: 1,
            value: CharterVersion {
                named: None,
                overlay: None,
                charter: Some(Box::new(core.charter(1).unwrap().clone()))
            },
        },
        &limits
    ));
    assert!(core.settings.held.versions.is_empty());
    let refusal = crate::start::Failure::HeldPastLimit { which: crate::HeldLimit::Versions, held: 1, limit: 0 };
    assert_eq!(core.start_failure(), Some(refusal));
}

#[test]
fn a_held_revision_left_without_holders_is_released_by_the_start() {
    let (mut core, limits) = restore_settings_fixture();
    assert!(restore_head(&mut core, &limits, 1));
    assert!(restore_head(&mut core, &limits, 2));
    let mut old = core.charter(1).unwrap().clone();
    old.policy.instructions = b"An orphan version".as_slice().into();
    assert!(core.restore_setting(
        Record::Charter {
            charter: 1,
            revision: 1,
            value: CharterVersion { named: None, overlay: None, charter: Some(Box::new(old)) }
        },
        &limits
    ));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = core.commit_restored_settings(&env, limits.routes);
    let mut copied = false;
    let mut erased_head = false;
    let mut erased_version = false;
    let mut saved_extent = false;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Write(write)) = request {
            if let crate::Write::CopySettingsRevision(number) = &write {
                copied |= *number == 1;
            }
            if let crate::Write::Erase(key) = &write {
                erased_head |= *key == crate::Key::Core(crate::CoreKey::Settings(Key::Held(1)));
                erased_version |=
                    *key == crate::Key::Core(crate::CoreKey::Settings(Key::Charter { charter: 1, revision: 1 }));
            }
            if let crate::Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Extent { oldest, .. }))) = write
            {
                saved_extent |= oldest == 1;
            }
        }
    }
    assert!(core.settings.held.heads.is_empty());
    assert!(core.settings.held.versions.is_empty());
    assert!(copied);
    assert!(erased_head);
    assert!(erased_version);
    assert!(saved_extent);
}

#[test]
fn a_settings_commit_before_the_first_start_seed_keeps_the_supplied_defaults() {
    let limits = limits();
    let configured = config(41);
    let rules = configured.defaults.rules.clone();
    let mut core = new_core(configured, &limits).unwrap();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let out = core.commit_restored_settings(&env, limits.routes);
    assert!(out.is_empty());
    assert_eq!(core.settings.current.rules(), &rules);
    let mut writes = skein_lib::Queue::uncapped();
    assert!(restart::first_start(&mut core, &env, &mut writes));
    assert!(!writes.is_empty());
    assert_eq!(core.settings.current.newest(), 1);
}

#[test]
fn a_charter_with_a_zero_paced_span_is_refused_as_shape() {
    let config = config(1);
    let limits = limits();
    let mut current = Current::new(config.defaults, &limits, &[]);
    let mut invalid = current.charter(1).unwrap().clone();
    invalid.wake.news = tasks::WakeRule::Paced { span: Duration::ZERO };
    let setting = Setting::Charter(1);
    let expected = Err(Failure { setting, fault: Fault::Shape, detail: None });
    let value = Value::Charter(Box::new(invalid));
    assert_eq!(check::shape(setting, &value, &limits), expected);
    let items = [Item { setting, edit: Edit::Set(value.clone()) }];
    assert_eq!(check_change(&current, &items, &config.settings, &config.connectors, &limits), expected);
    current.defaults.get_mut(&setting).unwrap().value = value;
    assert_eq!(check(&current, &config.settings, &config.connectors, &limits), expected);
}

#[test]
fn default_wake_reads_current_settings_and_falls_back_without_a_charter() {
    let limits = limits();
    let mut core = new_core(config(1), &limits).unwrap();
    let agent = tasks::Executor::Agent { charter: 1 };
    let mut changed = core.charter(1).unwrap().clone();
    changed.wake.results = tasks::ResultsWake::Each;
    let expected = changed.wake;
    core.settings
        .current
        .changes
        .insert(Setting::Charter(1), Changed { value: Some(Value::Charter(Box::new(changed))), revision: 2 })
        .unwrap();
    charters::rebuild(&mut core.settings.current, &limits);
    assert_eq!(crate::admission::amendments::default_wake(&core, &agent), expected);
    for executor in [
        tasks::Executor::Agent { charter: 999 },
        tasks::Executor::Procedure { connector: 1, code: 1 },
        tasks::Executor::Job { kind: 1 },
        tasks::Executor::Person(tasks::PersonAddress::Person(1)),
    ] {
        assert_eq!(crate::admission::amendments::default_wake(&core, &executor), tasks::WakePolicy::DEFAULT);
    }
    core.settings.current.changes.insert(Setting::Charter(1), Changed { value: None, revision: 3 }).unwrap();
    charters::rebuild(&mut core.settings.current, &limits);
    assert_eq!(crate::admission::amendments::default_wake(&core, &agent), tasks::WakePolicy::DEFAULT);
}

fn delegation_rules(count: u32) -> Value {
    let mut rules = config(1).defaults.rules;
    let mut kinds = List::with_capacity(count);
    for number in 1..=count {
        kinds.push(authority::Executor::Procedure(number)).expect("delegation count");
    }
    rules.ceiling.delegation.kinds = kinds.into_boxed();
    Value::Rules(Box::new(rules))
}

#[test]
fn delegation_count_accepts_the_limit_and_names_overflow() {
    let config = config(1);
    let limits = limits();
    let mut current = Current::new(config.defaults, &limits, &[]);
    for count in [limits.authority.executors, limits.authority.executors + 1] {
        let value = delegation_rules(count);
        let expected = if count <= limits.authority.executors {
            Ok(())
        } else {
            Err(Failure { setting: Setting::Rules, fault: Fault::Count, detail: None })
        };
        let items = [Item { setting: Setting::Rules, edit: Edit::Set(value.clone()) }];
        assert_eq!(check_change(&current, &items, &config.settings, &config.connectors, &limits), expected);
        assert_eq!(check::restore_fit(Setting::Rules, &value, &limits), expected);
        current.changes.insert(Setting::Rules, Changed { value: Some(value), revision: 2 }).unwrap();
        assert_eq!(check(&current, &config.settings, &config.connectors, &limits), expected);
    }
}

#[test]
fn malformed_rules_within_the_delegation_limit_remain_shape() {
    let limits = limits();
    let Value::Rules(mut rules) = delegation_rules(limits.authority.executors) else { unreachable!() };
    rules.minimum_run_spend = rules.maximum_run_spend;
    assert_eq!(
        check::shape(Setting::Rules, &Value::Rules(rules), &limits),
        Err(Failure { setting: Setting::Rules, fault: Fault::Shape, detail: None })
    );
}

#[test]
fn delegation_count_restore_names_overflow() {
    let limits = limits();
    let value = delegation_rules(limits.authority.executors + 1);
    assert_eq!(
        check::restore_fit(Setting::Rules, &value, &limits),
        Err(Failure { setting: Setting::Rules, fault: Fault::Count, detail: None })
    );
}

fn catalogue(name: &[u8], efforts: &[&[u8]]) -> ModelName {
    let mut result = List::with_capacity(u32::try_from(efforts.len()).unwrap());
    for effort in efforts {
        result.push(Box::from(*effort)).unwrap();
    }
    ModelName { name: name.into(), efforts: result.into_boxed() }
}

#[test]
fn remap_template_choices_follow_model_and_effort_names_and_mark_departures() {
    let kept = [catalogue(b"first", &[b"low", b"high"]), catalogue(b"left", &[])];
    for (names, expected) in [
        (
            [catalogue(b"new", &[]), catalogue(b"first", &[b"high", b"low"])],
            tasks::ModelEffort { model: 1, effort: Some(0), speed: None },
        ),
        (
            [catalogue(b"new", &[]), catalogue(b"other", &[])],
            tasks::ModelEffort { model: tasks::ModelEffort::GONE, effort: Some(1), speed: None },
        ),
        (
            [catalogue(b"first", &[b"low"]), catalogue(b"new", &[])],
            tasks::ModelEffort { model: tasks::ModelEffort::GONE, effort: Some(1), speed: None },
        ),
    ] {
        let mut template = template();
        template.llm = Some(tasks::LlmChoice {
            later: None,
            account: None,
            main: Some(tasks::ModelEffort { model: 0, effort: Some(1), speed: None }),
            subagents: Some(Box::new([tasks::ModelEffort { model: 1, effort: None, speed: None }])),
        });
        let mut value = Value::Template(Box::new(template));
        remap(&mut value, &moves(&kept, &names), &kept, &names);
        let Value::Template(template) = value else { panic!("template") };
        let choice = template.llm.unwrap();
        assert_eq!(choice.main, Some(expected));
        assert_eq!(
            choice.subagents.as_deref().unwrap()[0],
            tasks::ModelEffort { model: tasks::ModelEffort::GONE, effort: None, speed: None }
        );
    }
}

#[test]
fn remap_template_later_choices_follow_model_and_effort_names_and_mark_departures() {
    let kept = [catalogue(b"first", &[b"low", b"high"]), catalogue(b"second", &[b"low", b"high"])];
    let effort = |model, effort| tasks::ModelEffort { model, effort: Some(effort), speed: None };
    let moved = [catalogue(b"second", &[b"high", b"low"]), catalogue(b"first", &[b"high", b"low"])];
    let departed = [catalogue(b"new", &[]), catalogue(b"second", &[b"low"])];
    let gone = effort(tasks::ModelEffort::GONE, 1);
    for (names, main, subagent) in [(moved, effort(1, 0), effort(0, 0)), (departed, gone, gone)] {
        let mut template = template();
        template.llm = Some(tasks::LlmChoice {
            later: Some(tasks::LlmLater { main: Some(effort(0, 1)), subagents: Some(Box::new([effort(1, 1)])) }),
            account: None,
            main: Some(effort(0, 0)),
            subagents: Some(Box::new([])),
        });
        let mut value = Value::Template(Box::new(template));
        remap(&mut value, &moves(&kept, &names), &kept, &names);
        let Value::Template(template) = value else { panic!("template") };
        let later = template.llm.unwrap().later.unwrap();
        assert_eq!(later.main, Some(main));
        assert_eq!(later.subagents.as_deref().unwrap(), &[subagent]);
    }
}

#[test]
fn remap_named_masks_follow_names_and_drop_departures_while_all_stays() {
    let kept = [catalogue(b"first", &[]), catalogue(b"left", &[])];
    let names = [catalogue(b"new", &[]), catalogue(b"first", &[])];
    for (before, after) in
        [(authority::Models::Named(3), authority::Models::Named(2)), (authority::Models::All, authority::Models::All)]
    {
        let mut rules = config(1).defaults.rules;
        rules.ceiling.models = before;
        let mut value = Value::Rules(Box::new(rules));
        remap(&mut value, &moves(&kept, &names), &kept, &names);
        let Value::Rules(rules) = value else { panic!("rules") };
        assert_eq!(rules.ceiling.models, after);
    }
}

fn catalogue_fixture() -> (Current, crate::Settings, Limits, CatalogueModel) {
    let config = config(1);
    let mut settings = config.settings;
    settings.endpoints = Box::new([crate::EndpointFacts {
        direct: Box::new([]),
        providers: Box::new([1]),
        number: 1,
        dialect: 3,
        program: None,
    }]);
    let value = CatalogueModel {
        first_read: None,
        number: 33,
        model: settings.models[0].clone(),
        shown: Some(b"Shown".as_slice().into()),
        description: Some(b"Description".as_slice().into()),
        picker: true,
        withdrawn: false,
        source: ModelSource::Person,
        estimated: true,
    };
    let mut limits = limits();
    // The test exercises model settings, with room for the charter that resolves them.
    limits.run_bytes = 576;
    (Current::new(config.defaults, &limits, &[]), settings, limits, value)
}
fn catalogue_item(value: CatalogueModel) -> Item {
    Item { setting: Setting::Model(value.number), edit: Edit::Set(Value::Model(Box::new(value))) }
}
#[test]
fn a_model_setting_is_checked_whole() {
    let (current, settings, limits, value) = catalogue_fixture();
    assert_eq!(check_change(&current, &[catalogue_item(value.clone())], &settings, &[1, 2], &limits), Ok(()));
    for (member, fault) in [
        ("name", Fault::Shape),
        ("provider", Fault::Reference),
        ("endpoint", Fault::Reference),
        ("dialect", Fault::Shape),
        ("program", Fault::Shape),
        ("window", Fault::Shape),
        ("output", Fault::Shape),
    ] {
        let mut value = value.clone();
        match member {
            "name" => value.model.name = b"bad/name".as_slice().into(),
            "provider" => value.model.provider = 99,
            "endpoint" => value.model.endpoint = 99,
            "dialect" => value.model.dialect = 99,
            "program" => value.model.program = Some(b"other".as_slice().into()),
            "window" => value.model.window = 0,
            "output" => value.model.output = 0,
            _ => unreachable!(),
        }
        let number = value.number;
        assert_eq!(
            check_change(&current, &[catalogue_item(value)], &settings, &[1, 2], &limits),
            Err(Failure { setting: Setting::Model(number), fault, detail: None }),
            "{member}"
        );
    }
}
fn speed_shape(value: &CatalogueModel, limits: &Limits, result: Result<(), Failure>) {
    let setting = Setting::Model(value.number);
    let value = Value::Model(Box::new(value.clone()));
    assert_eq!(check::shape(setting, &value, limits), result, "{value:?}");
}

#[test]
fn a_model_setting_checks_speed_names_and_counts() {
    let (_, _, limits, mut value) = catalogue_fixture();
    crate::tests::speed_example(&mut value.model);
    speed_shape(&value, &limits, Ok(()));
    let refused = Err(Failure { setting: Setting::Model(value.number), fault: Fault::Shape, detail: None });
    let mut model = value.clone();
    for name in [b"standard".as_slice(), b"default", &[b'x'; 33], b"", b"very:fast", b"FAST"] {
        model.model.speeds[0].name = name.into();
        speed_shape(&model, &limits, refused);
        model.model.speeds[0].name = b"fast".as_slice().into();
        model.model.speeds[0].also[0] = name.into();
        speed_shape(&model, &limits, refused);
    }
    model = value.clone();
    model.model.speeds[1].name = b"fast".as_slice().into();
    model.model.speed = None;
    speed_shape(&model, &limits, refused);
    for collision in [b"fast".as_slice(), b"ultrafast"] {
        model = value.clone();
        model.model.speeds[0].also[0] = collision.into();
        speed_shape(&model, &limits, refused);
    }
    model = value.clone();
    model.model.speeds[0].also = Box::new([b"a".as_slice().into(), b"b".as_slice().into(), b"c".as_slice().into()]);
    speed_shape(&model, &limits, refused);
    model = value.clone();
    let [fast, ultra] = <&[crate::Speed; 2]>::try_from(&*value.model.speeds).unwrap();
    model.model.speeds = Box::new([
        fast.clone(),
        ultra.clone(),
        crate::Speed { name: b"third".as_slice().into(), ..ultra.clone() },
        crate::Speed { name: b"fourth".as_slice().into(), ..ultra.clone() },
        crate::Speed { name: b"fifth".as_slice().into(), ..ultra.clone() },
    ]);
    speed_shape(&model, &limits, refused);
    model.model.speeds = Box::new([fast.clone()]);
    speed_shape(&model, &limits, refused);
}

#[test]
fn a_model_setting_checks_effective_speed_prices() {
    let (_, _, limits, mut value) = catalogue_fixture();
    crate::tests::speed_example(&mut value.model);
    let refused = Err(Failure { setting: Setting::Model(value.number), fault: Fault::Shape, detail: None });
    for (input, cached, cache_write, output) in [
        (0, 200, Some(5_000), 20_000),
        (1_999, 200, Some(5_000), 20_000),
        (4_000, 0, Some(5_000), 20_000),
        (4_000, 99, Some(5_000), 20_000),
        (4_000, 200, Some(0), 20_000),
        (4_000, 200, Some(2_499), 20_000),
        (4_000, 200, Some(5_000), 0),
        (4_000, 200, Some(5_000), 9_999),
        (2_000, 100, None, 10_000),
    ] {
        let mut model = value.clone();
        let fast = &mut model.model.speeds[0];
        fast.input_price = input;
        fast.cached_price = cached;
        fast.cache_write_price = cache_write;
        fast.output_price = output;
        speed_shape(&model, &limits, refused);
    }
    value.model.cache_write_price = None;
    value.model.speeds[0].cache_write_price = Some(1_999);
    speed_shape(&value, &limits, refused);
    value.model.speeds[0].cache_write_price = Some(2_000);
    speed_shape(&value, &limits, Ok(()));
    value.model.speeds[0].cache_write_price = None;
    speed_shape(&value, &limits, Ok(()));
}

#[test]
fn a_model_setting_checks_speeds_against_its_route() {
    let (_, _, limits, mut value) = catalogue_fixture();
    crate::tests::speed_example(&mut value.model);
    let refused = Err(Failure { setting: Setting::Model(value.number), fault: Fault::Shape, detail: None });
    let fast = value.model.speeds[0].clone();
    let ultra = value.model.speeds[1].clone();
    for (dialect, program) in [(2, None), (2, Some(b"claude_code".as_slice()))] {
        value.model.dialect = dialect;
        value.model.program = match program {
            Some(name) => Some(name.into()),
            None => None,
        };
        value.model.speeds = Box::new([ultra.clone()]);
        speed_shape(&value, &limits, refused);
        value.model.speeds = Box::new([fast.clone()]);
        value.model.speed = Some(fast.name.clone());
        speed_shape(&value, &limits, Ok(()));
        value.model.speed = Some(ultra.name.clone());
    }
    value.model.speed = Some(fast.name.clone());
    value.model.program = Some(b"another-program".as_slice().into());
    speed_shape(&value, &limits, refused);
}

#[test]
fn charter_budget_checks_the_models_default_speed() {
    let mut config = config(1);
    let mut model = config.settings.models[0].clone();
    crate::tests::speed_example(&mut model);
    let mut catalogue = catalogue::defaults(&config.settings);
    catalogue[0].model = model;
    config.defaults.models = catalogue;
    let mut limits = limits();
    limits.run_bytes = 1024; // Leave room for the model and both declared speeds.
    let current = Current::new(config.defaults, &limits, &[]);
    let mut value = current.value(Setting::Model(1)).unwrap().as_model().unwrap().clone();
    // 8,192 input tokens and 1,024 output at Ultrafast cost 185 units, per turn.
    assert_eq!(crate::most_costly(&value.model), Some(185));
    assert_eq!(
        check_change(&current, &[catalogue_item(value.clone())], &config.settings, &[1, 2], &limits),
        Err(Failure { setting: Setting::Charter(1), fault: Fault::Budget, detail: None })
    );
    value.model.speed = None;
    assert_eq!(crate::most_costly(&value.model), Some(31));
    assert_eq!(check_change(&current, &[catalogue_item(value)], &config.settings, &[1, 2], &limits), Ok(()));
}

#[test]
fn a_number_keeps_its_name() {
    let (mut current, settings, limits, value) = catalogue_fixture();
    for default in [true, false] {
        let mut value = value.clone();
        value.number = if default { 9 } else { 33 };
        let setting = Setting::Model(value.number);
        if default {
            current
                .defaults
                .insert(setting, Default { value: Value::Model(Box::new(value.clone())), revision: 1 })
                .unwrap();
        } else {
            current.defaults.remove(&Setting::Model(9));
            apply(&mut current, &[catalogue_item(value.clone())], 2);
        }
        let mut renamed = value.clone();
        renamed.model.name = b"different".as_slice().into();
        assert_eq!(
            check_change(&current, &[catalogue_item(renamed)], &settings, &[1, 2], &limits),
            Err(Failure { setting, fault: Fault::Shape, detail: None })
        );
    }
}
#[test]
fn removing_a_model_withdraws_it_and_keeps_its_number() {
    let (mut current, settings, mut limits, mut value) = catalogue_fixture();
    limits.run_bytes = 1024;
    // Withdrawal is checked with another named model left in the charter.
    let mut remaining = value.clone();
    remaining.number = 1;
    remaining.model.name = b"remaining".as_slice().into();
    charter(&mut current).policy.alternatives = Box::new([remaining.model.clone()]);
    current
        .defaults
        .insert(Setting::Model(1), Default { value: Value::Model(Box::new(remaining.clone())), revision: 1 })
        .unwrap();
    apply(&mut current, &[catalogue_item(value.clone()), catalogue_item(remaining)], 2);
    let items = [Item { setting: Setting::Model(33), edit: Edit::Removed }];
    assert_eq!(check_change(&current, &items, &settings, &[1, 2], &limits), Ok(()));
    assert!(changes_current(&current, &items));
    let (writes, _) = apply(&mut current, &items, 3);
    value.withdrawn = true;
    assert_eq!(current.value(Setting::Model(33)), Some(&Value::Model(Box::new(value.clone()))));
    assert!(current.offered().as_slice().contains(&Setting::Model(33)));
    assert_eq!(current.changes.get(&Setting::Model(33)).unwrap().revision, 3);
    assert!(!changes_current(&current, &items));
    assert_eq!(writes.len(), 1);
}
#[test]
fn resetting_a_model_with_no_default_is_out_of_shape() {
    let (mut current, settings, limits, mut value) = catalogue_fixture();
    value.number = 9;
    current
        .changes
        .insert(Setting::Model(9), Changed { value: Some(Value::Model(Box::new(value.clone()))), revision: 2 })
        .unwrap();
    let items = [Item { setting: Setting::Model(9), edit: Edit::Reset }];
    assert_eq!(
        check_change(&current, &items, &settings, &[1, 2], &limits),
        Err(Failure { setting: Setting::Model(9), fault: Fault::Shape, detail: None })
    );
    current.defaults.insert(Setting::Model(9), Default { value: Value::Model(Box::new(value)), revision: 1 }).unwrap();
    assert_eq!(check_change(&current, &items, &settings, &[1, 2], &limits), Ok(()));
}
#[test]
fn valid_name_takes_the_shapes_a_provider_names_a_model_by() {
    const NAME_BYTES: u32 = 128;
    for name in [b"claude-opus-5-5".as_slice(), b"openai:gpt_6.1", b"A0", b"-._:"] {
        assert!(catalogue::valid_name(name));
    }
    let mut name = List::with_capacity(NAME_BYTES.checked_add(1).unwrap());
    for _ in 0..NAME_BYTES {
        name.push(b'a').unwrap();
    }
    assert!(catalogue::valid_name(name.as_slice()));
    for name in [b"".as_slice(), b"space name", b"slash/name", b"new\nline", "modèle".as_bytes(), &[0]] {
        assert!(!catalogue::valid_name(name));
    }
    name.push(b'a').unwrap();
    assert!(!catalogue::valid_name(name.as_slice()));
    assert!(crate::Model::hole().is_hole());
    assert!(!config(1).settings.models[0].is_hole());
}

#[test]
fn overlay_replaces_fields_and_appends_text_and_parts() {
    let current = Current::new(config(1).defaults, &limits(), &[]);
    let mut default = current.charter(1).unwrap().clone();
    default.policy.instructions = Box::from(b"A".as_slice());
    let part = |text: &[u8]| charters::CharterPart { on: tasks::Reasons::FIRST, instructions: Box::from(text) };
    default.parts = Box::new([part(b"p1"), part(b"p2")]);
    let mut overlay = Overlay {
        shell: Some(!default.policy.shell),
        instructions: Box::from(b"B".as_slice()),
        parts: Box::new([part(b"q1")]),
        ..Overlay::empty()
    };
    let mut expected = default.clone();
    expected.policy.shell = !default.policy.shell;
    expected.policy.instructions = Box::from(b"A\n\nB".as_slice());
    expected.parts = Box::new([part(b"p1"), part(b"p2"), part(b"q1")]);
    assert_eq!(overlaid(&default, &overlay), expected);
    overlay.instructions = Box::new([]);
    assert_eq!(overlaid(&default, &overlay).policy.instructions.as_ref(), b"A");
    default.policy.instructions = Box::new([]);
    overlay.instructions = Box::from(b"B".as_slice());
    assert_eq!(overlaid(&default, &overlay).policy.instructions.as_ref(), b"B");
}

#[test]
fn overlay_requires_a_default_and_keeps_its_stored_identity() {
    let configured = config(1);
    let mut limits = limits();
    limits.tasks.charters = 2;
    let mut current = Current::new(configured.defaults, &limits, &[]);
    let value = Value::Overlay(Box::new(Overlay::empty()));
    let mut item = Item { setting: Setting::Charter(33), edit: Edit::Set(value.clone()) };
    let failure =
        check_change(&current, &[item.clone()], &configured.settings, &configured.connectors, &limits).unwrap_err();
    assert_eq!((failure.setting, failure.fault), (item.setting, Fault::Reference));
    item.setting = Setting::Charter(1);
    check_change(&current, &[item.clone()], &configured.settings, &configured.connectors, &limits).unwrap();
    assert!(changes_current(&current, &[item.clone()]), "even an empty overlay follows its default");
    drop(apply(&mut current, &[item.clone()], 2));
    charters::rebuild(&mut current, &limits);
    assert_eq!(current.value(item.setting), Some(&value));
    assert!(!changes_current(&current, &[item]));
    assert_eq!(current.replaced(Setting::Charter(1)), Replaced::Value(value));
    let default = current.default_value(Setting::Charter(1)).unwrap().clone();
    for edit in [Edit::Reset, Edit::Set(default.clone()), Edit::Removed] {
        drop(apply(&mut current, &[Item { setting: Setting::Charter(1), edit: edit.clone() }], 3));
        charters::rebuild(&mut current, &limits);
        assert!(current.overlay(Setting::Charter(1)).is_none());
        match edit {
            Edit::Reset | Edit::Set(_) => assert_eq!(current.value(Setting::Charter(1)), Some(&default)),
            Edit::Removed => assert!(current.charter(1).is_none()),
        }
    }
}

#[test]
fn a_linked_charter_keeps_its_own_host_families_and_models() {
    let (mut current, _, limits, _) = numbered_defaults();
    let source = Setting::Charter(1);
    let (_, mut value) = numbered_value(&current, source, 2);
    let Value::Charter(target) = &mut value else { panic!("charter default") };
    target.policy.tools = jig_domain_tasks::Tools(target.policy.tools.0 ^ 2);
    let expected = target.policy.tools;
    target.policy.model.effort = Some(b"low".as_slice().into());
    let model = target.policy.model.clone();
    current.defaults.insert(Setting::Charter(2), Default { value, revision: 1 }).unwrap();
    current.charter_capabilities = Some(CharterCapabilities { source: 1, target: 2 });
    let mut overlay = Overlay::empty();
    overlay.shell = Some(!current.charter(1).unwrap().policy.shell);
    let edits = [Item { setting: source, edit: Edit::Set(Value::Overlay(Box::new(overlay))) }];
    drop(apply(&mut current, &edits, 2));
    charters::rebuild(&mut current, &limits);
    let source = &current.resolved_charter(1).unwrap().policy;
    let target = &current.resolved_charter(2).unwrap().policy;
    assert_eq!(target.model, model);
    assert_ne!(target.model, source.model);
    assert_eq!(target.shell, source.shell);
    assert_eq!(target.tools, expected);
    assert_ne!(target.tools, source.tools);
}

#[test]
fn an_inherited_capability_change_versions_the_target_without_setting_it() {
    let (mut current, _, limits, _) = numbered_defaults();
    let source = Setting::Charter(1);
    let target = Setting::Charter(2);
    let (_, value) = numbered_value(&current, source, 2);
    current.defaults.insert(target, Default { value: value.clone(), revision: 1 }).unwrap();
    current.charter_capabilities = Some(CharterCapabilities { source: 1, target: 2 });
    charters::rebuild(&mut current, &limits);
    let old = current.resolved_charter(2).unwrap().clone();
    let mut overlay = Overlay::empty();
    overlay.shell = Some(!old.policy.shell);
    let edits = [Item { setting: source, edit: Edit::Set(Value::Overlay(Box::new(overlay))) }];
    let versioned = charters::version_items(&current, &edits, None, &limits);
    assert_eq!(versioned.len(), 2, "a source edit also versions the target");
    assert_eq!(versioned[1].setting, target);
    drop(apply(&mut current, &edits, 2));
    drop(charters::stamp(&mut current, &versioned[1..], 2));
    charters::rebuild(&mut current, &limits);
    assert_eq!(current.lookup(target), (Some(&value), Some((false, 2))));
    assert_ne!(current.resolved_charter(2).unwrap().policy.shell, old.policy.shell);
}

fn worker_value(number: u32, name: &[u8]) -> WorkerSetting {
    WorkerSetting { number, name: name.into(), places: 4, digest: Some([7; 32]), withdrawn: false }
}
fn worker_item(value: WorkerSetting) -> Item {
    Item { setting: Setting::Worker(value.number), edit: Edit::Set(Value::Worker(Box::new(value))) }
}
#[test]
fn worker_settings_check_shape_count_identity_and_digest() {
    let mut configured = config(1);
    configured.defaults.workers = Box::new([]);
    let mut limits = limits();
    limits.fleet.slots = 4;
    limits.fleet.worker_name_bytes = 8;
    let mut current = Current::new(configured.defaults, &limits, &[]);
    let good = worker_value(1, b"w1");
    let check = |current: &Current, items: &[Item]| {
        check_change(current, items, &configured.settings, &configured.connectors, &limits)
    };
    assert_eq!(check(&current, &[worker_item(good.clone())]), Ok(()));
    for (case, fault) in [
        ("empty", Fault::Shape),
        ("space", Fault::Shape),
        ("first", Fault::Shape),
        ("long", Fault::Shape),
        ("zero places", Fault::Shape),
        ("places", Fault::Shape),
        ("withdrawn", Fault::Shape),
        ("digest", Fault::Shape),
        ("count", Fault::Count),
    ] {
        let mut value = good.clone();
        match case {
            "empty" => value.name = Box::new([]),
            "space" => value.name = b"w 1".as_slice().into(),
            "first" => value.name = b"-w1".as_slice().into(),
            "long" => value.name = b"123456789".as_slice().into(),
            "zero places" => value.places = 0,
            "places" => value.places = 5,
            "withdrawn" => value.withdrawn = true,
            "digest" => value.digest = None,
            "count" => value.number = limits.fleet.configured_workers + 1,
            _ => unreachable!(),
        }
        let setting = Setting::Worker(value.number);
        assert_eq!(check(&current, &[worker_item(value)]), Err(Failure { setting, fault, detail: None }), "{case}");
    }
    let reset = Item { setting: Setting::Worker(1), edit: Edit::Reset };
    assert_eq!(
        check(&current, &[reset]),
        Err(Failure { setting: Setting::Worker(1), fault: Fault::Shape, detail: None })
    );
    for default in [true, false] {
        current.defaults.remove(&Setting::Worker(1));
        current.changes.remove(&Setting::Worker(1));
        if default {
            current
                .defaults
                .insert(Setting::Worker(1), Default { value: Value::Worker(Box::new(good.clone())), revision: 1 })
                .unwrap();
        } else {
            apply(&mut current, &[worker_item(good.clone())], 2);
            apply(&mut current, &[Item { setting: Setting::Worker(1), edit: Edit::Removed }], 3);
        }
        for value in [worker_value(1, b"other"), worker_value(2, b"w1"), WorkerSetting { digest: None, ..good.clone() }]
        {
            let setting = Setting::Worker(value.number);
            assert_eq!(
                check(&current, &[worker_item(value)]),
                Err(Failure { setting, fault: Fault::Shape, detail: None })
            );
        }
    }
    current.changes.remove(&Setting::Worker(1));
    let local = WorkerSetting { digest: None, ..good };
    current
        .defaults
        .insert(Setting::Worker(1), Default { value: Value::Worker(Box::new(local.clone())), revision: 1 })
        .unwrap();
    assert_eq!(check(&current, &[worker_item(local)]), Ok(()));
    assert_eq!(
        check(&current, &[worker_item(worker_value(1, b"w1"))]),
        Err(Failure { setting: Setting::Worker(1), fault: Fault::Shape, detail: None })
    );
    assert_eq!(
        check(&current, &[Item { setting: Setting::Worker(1), edit: Edit::Removed }]),
        Err(Failure { setting: Setting::Worker(1), fault: Fault::Shape, detail: None })
    );
    assert_eq!(workers::check_defaults(&current, true, None), Ok(()));
    assert_eq!(workers::check_defaults(&current, false, Some(1)), Ok(()));
    for own_worker in [None, Some(2)] {
        assert_eq!(
            workers::check_defaults(&current, false, own_worker),
            Err(Failure { setting: Setting::Worker(1), fault: Fault::Shape, detail: None })
        );
    }
}

fn decide_staying(
    core: &mut Core,
    env: &Env<Limits>,
    items: Box<[Item]>,
) -> (Result<u32, people::Refusal>, skein_lib::Queue<Output>) {
    let mut work = skein_lib::Queue::uncapped();
    let mut routed = crate::routing::party::dispatch::Routed::new(&mut work);
    let against = core.settings.current.newest();
    let result = crate::routing::settings::dispatch::decide(
        core,
        env,
        &mut routed,
        Decider::FirstStart,
        None,
        Change { against, items, running: Running::Stays },
        crate::routing::settings::dispatch::route_writes(&env.limits).expect("decision room"),
    );
    (result, routed.finish(&mut work))
}
#[test]
fn a_model_edit_projects_each_charter_versions_own_effort_order() {
    use skein_lib::Name;
    const CHARTER: u32 = 1;
    const TASK: u64 = 1;
    const HELD: u32 = 1;
    const NEWEST: u32 = 2;
    const EDITED: u32 = 2;
    const ORDER: &[u8] = &[1, 0];
    const EFFORT_BYTES: usize = 32;
    const EFFORTS: u32 = crate::EFFORTS;
    let mut declared = List::with_capacity(EFFORTS);
    let mut names = List::with_capacity(EFFORTS);
    for ordinal in (0..EFFORTS).rev() {
        let mut bytes = [b'e'; EFFORT_BYTES];
        let suffix = u8::try_from(ordinal).expect("sixteen levels");
        *bytes.last_mut().expect("name has a suffix") = b'a'.checked_add(suffix).expect("ASCII suffix");
        declared.push(Box::from(bytes.as_slice())).expect("attain the effort count bound");
        names.push(Name::from_checked(&bytes).expect("inline effort bound")).expect("one per declaration");
    }
    let mut configured = config(7);
    let mut first = configured.settings.models.first().expect("stock main").clone();
    first.efforts = Box::default();
    let second = crate::Model { name: b"second".as_slice().into(), efforts: declared.into_boxed(), ..first.clone() };
    let policy = &mut configured.defaults.charters.first_mut().expect("stock charter").policy;
    policy.model = second.clone();
    policy.alternatives = Box::new([first.clone()]);
    configured.settings.models = Box::new([first, second]);
    // Leave room for both models including the full effort list on the main.
    let limits = Limits { run_bytes: 4096, ..limits() };
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = crate::tests::core_with_config(configured, &limits);
    crate::tests::make_task(&mut core, &limits, TASK);
    let value = core.settings.current.value(Setting::Model(EDITED)).expect("stock setting");
    let mut edited = value.as_model().expect("model setting").clone();
    edited.model.efforts = Box::new([b"new".as_slice().into()]);
    decide_staying(&mut core, &env, Box::new([catalogue_item(edited)])).0.expect("model change");

    let replacement: Box<[Name<32>]> = Box::new([Name::from_checked(b"new").expect("new level")]);
    for (revision, names) in [(HELD, names.into_boxed()), (NEWEST, replacement)] {
        let mut found = false;
        for version in core.tasks.charters() {
            if version.number == CHARTER && version.revision == revision {
                assert_eq!(version.models.as_deref(), Some(ORDER));
                let [main, alternate] = version.efforts.as_ref() else { panic!("two declarations") };
                for (position, &name) in names.iter().enumerate() {
                    assert_eq!(main.get(u8::try_from(position).expect("bounded position")), Some(name));
                }
                assert_eq!(main.get(u8::try_from(names.len()).expect("bounded count")), None);
                assert_eq!(alternate.get(0), None);
                found = true;
                break;
            }
        }
        assert!(found, "published charter version {revision}");
    }
}

fn workers_told(out: &skein_lib::Queue<Output>) -> Option<&[WorkerSetting]> {
    for request in out {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Application(application::Out::Workers(workers)) = now
        {
            return Some(workers);
        }
    }
    None
}
#[test]
fn worker_replacement_reports_now_after_the_revision_write() {
    use crate::engine::{Peer, Request};
    let limits = limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = new_core(config(1), &limits).expect("default workers");
    let mut new = worker_value(1, b"alpha");
    new.places = 1;
    new.digest = Some([8; 32]);
    let (result, requests) = decide_staying(&mut core, &env, Box::new([worker_item(new.clone())]));
    let number = result.expect("worker replacement accepted");
    let mut out = skein_lib::Queue::uncapped();
    crate::engine::hosts::emit(&mut core, &env, requests, &mut out);
    let mut written = false;
    let mut told = false;
    for output in &out {
        if let Request::Write(crate::Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Revision {
            revision,
            history: false,
        })))) = output
            && revision.head.number == number
        {
            written = true;
        }
        if let Request::Now(Peer::Application(application::Out::Workers(table))) = output {
            assert!(written, "the table stays after the revision write: {out:?}");
            assert!(!told, "one replacement table is given now: {out:?}");
            assert_eq!(table.first(), Some(&new));
            told = true;
        }
    }
    assert!(told, "the replacement table is given now: {out:?}");
}

#[test]
fn workers_restore_replace_and_refuse_removing_a_linked_channel() {
    let limits = limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = new_core(config(1), &limits).expect("default workers");
    assert_eq!(core.fleet.worker_name(0), Some(b"alpha".as_slice()));
    let mut changed = worker_value(1, b"alpha");
    changed.places = 1;
    changed.digest = Some([8; 32]);
    assert!(core.restore_setting(
        Record::Changed {
            setting: Setting::Worker(1),
            changed: Changed { value: Some(Value::Worker(Box::new(changed.clone()))), revision: 2 }
        },
        &limits
    ));
    let mut restored = skein_lib::Queue::uncapped();
    assert!(core.finish_restored_settings(&env, &mut restored));
    let told = workers_told(&restored).expect("restore asks the admission component");
    assert_eq!(told.first().expect("first worker"), &changed);
    assert_eq!(core.fleet.configured_worker(0).expect("restored member").number(), 0);
    let channel = skein_lib::Token::new(50);
    let mut fleet_out = skein_lib::Queue::uncapped();
    jig_domain_fleet::step(
        &mut core.fleet,
        &Env { now: env.now, wall: env.wall, limits: limits.fleet },
        jig_domain_fleet::Event::Hello {
            channel,
            worker: 0,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: crate::tests::fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
        &mut fleet_out,
    );
    assert!(core.fleet.worker_link_at(0).0, "the hello is admitted");
    for draining in [false, true] {
        if draining {
            jig_domain_fleet::step(
                &mut core.fleet,
                &Env { now: env.now, wall: env.wall, limits: limits.fleet },
                jig_domain_fleet::Event::Draining { channel },
                &mut fleet_out,
            );
        }
        let (result, _) = decide_staying(
            &mut core,
            &env,
            Box::new([
                worker_item(WorkerSetting {
                    number: 2,
                    name: b"beta".as_slice().into(),
                    places: 1,
                    digest: Some([9; 32]),
                    withdrawn: false,
                }),
                Item { setting: Setting::Worker(1), edit: Edit::Removed },
            ]),
        );
        assert_eq!(
            result,
            Err(people::Refusal::NotWellFormed {
                at: 1,
                why: people::Malformed::Settings { setting: Setting::Worker(1), fault: Fault::Linked, detail: None }
            })
        );
    }
    jig_domain_fleet::step(
        &mut core.fleet,
        &Env { now: env.now, wall: env.wall, limits: limits.fleet },
        jig_domain_fleet::Event::Lost { channel },
        &mut fleet_out,
    );
    let (result, out) =
        decide_staying(&mut core, &env, Box::new([Item { setting: Setting::Worker(1), edit: Edit::Removed }]));
    result.expect("worker decision accepted");
    let told = workers_told(&out).expect("withdrawal replaces admission");
    assert_eq!(told.len(), 1);
    assert_eq!(told.first().expect("remaining worker").number, 2);
    assert!(core.fleet.configured_worker(0).is_none());
    let (result, out) = decide_staying(&mut core, &env, Box::new([worker_item(changed.clone())]));
    result.expect("worker decision accepted");
    assert_eq!(workers_told(&out).expect("resurrection replaces admission").first(), Some(&changed));
    changed.digest = Some([10; 32]);
    let (result, out) = decide_staying(&mut core, &env, Box::new([worker_item(changed.clone())]));
    result.expect("worker decision accepted");
    assert_eq!(workers_told(&out).expect("digest replaces admission").first(), Some(&changed));
}

fn provider_item(value: ProviderSetting) -> Item {
    Item { setting: Setting::Provider(value.provider.number), edit: Edit::Set(Value::Provider(Box::new(value))) }
}
fn providers_told(out: &skein_lib::Queue<Output>) -> Option<&[ProviderSetting]> {
    for request in out {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Application(application::Out::Providers(values)) = now
        {
            return Some(values);
        }
    }
    None
}
#[test]
fn providers_check_current_models_and_keep_running_facts_until_start() {
    let limits = limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = new_core(config(1), &limits).unwrap();
    let local = crate::tests::provider_setting(4, b"local", 5);
    let mut model = core.settings.current.value(Setting::Model(1)).unwrap().as_model().unwrap().clone();
    model.number = 33;
    model.model.name = b"local-model".as_slice().into();
    model.model.provider = 4;
    model.model.endpoint = 5;
    let mut header = local.clone();
    header.endpoints.first_mut().unwrap().headers =
        Box::new([Header { name: b"AUTHORIZATION".as_slice().into(), value: b"not-a-credential".as_slice().into() }]);
    for (value, fault) in [
        (header, Fault::Shape),
        (crate::tests::provider_setting(1, b"other", 5), Fault::Shape),
        (crate::tests::provider_setting(17, b"local", 5), Fault::Count),
        (crate::tests::provider_setting(4, b"local", 1), Fault::Shape),
    ] {
        let number = value.provider.number;
        let (result, _) = decide_staying(
            &mut core,
            &env,
            Box::new([Item { setting: Setting::Template(1), edit: Edit::Reset }, provider_item(value)]),
        );
        assert_eq!(
            result,
            Err(people::Refusal::NotWellFormed {
                at: 1,
                why: people::Malformed::Settings { setting: Setting::Provider(number), fault, detail: None }
            })
        );
    }
    let (result, out) = decide_staying(
        &mut core,
        &env,
        Box::new([
            provider_item(local.clone()),
            Item { setting: Setting::Model(33), edit: Edit::Set(Value::Model(Box::new(model.clone()))) },
        ]),
    );
    result.unwrap();
    assert_eq!(providers_told(&out).unwrap().last(), Some(&local));
    assert_eq!(core.settings.current.value(Setting::Provider(4)).unwrap().as_provider(), Some(&local));
    assert!(core.settings.configured.llm_providers.get(4).is_none());
    assert_eq!(core.settings.configured.endpoints.len(), 1);
    assert!(core.offer(jig_domain_tasks::Payer::Project(1), 1, jig_domain_tasks::Models::ALL).is_empty());
    let (result, _) =
        decide_staying(&mut core, &env, Box::new([Item { setting: Setting::Provider(4), edit: Edit::Removed }]));
    assert_eq!(
        result,
        Err(people::Refusal::NotWellFormed {
            at: 0,
            why: people::Malformed::Settings { setting: Setting::Model(33), fault: Fault::Reference, detail: None }
        })
    );
    let (result, out) = decide_staying(
        &mut core,
        &env,
        Box::new([
            Item { setting: Setting::Provider(4), edit: Edit::Removed },
            Item { setting: Setting::Model(33), edit: Edit::Removed },
        ]),
    );
    result.unwrap();
    assert!(core.settings.current.value(Setting::Provider(4)).unwrap().as_provider().unwrap().withdrawn);
    assert_eq!(providers_told(&out).unwrap().len(), 1);
    let (result, out) = decide_staying(
        &mut core,
        &env,
        Box::new([Item {
            setting: Setting::Model(33),
            edit: Edit::Set(Value::Model(Box::new(CatalogueModel { withdrawn: true, picker: false, ..model }))),
        }]),
    );
    result.unwrap();
    assert!(providers_told(&out).is_none());
    let mut restarted = new_core(config(1), &limits).unwrap();
    assert!(restarted.restore_setting(
        Record::Changed {
            setting: Setting::Provider(4),
            changed: Changed { revision: 2, value: Some(Value::Provider(Box::new(local.clone()))) }
        },
        &limits
    ));
    let mut out = skein_lib::Queue::uncapped();
    assert!(restarted.finish_restored_settings(&env, &mut out));
    assert_eq!(providers_told(&out).unwrap().last(), Some(&local));
    assert!(restarted.settings.configured.llm_providers.get(4).is_none());
}
#[test]
fn providers_with_accounts_are_not_removed_and_fixed_providers_are_references_only() {
    let limits = limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut configured = config(1);
    configured.fixed_providers = Box::new([crate::tests::provider_setting(3, b"fixed", 3)]);
    let mut core = new_core(configured, &limits).unwrap();
    let local = crate::tests::provider_setting(4, b"local", 5);
    decide_staying(&mut core, &env, Box::new([provider_item(local)])).0.unwrap();
    crate::tests::restore_key_account(&mut core, &limits, 1, 1, 4);
    let (result, _) = decide_staying(
        &mut core,
        &env,
        Box::new([
            Item { setting: Setting::Template(1), edit: Edit::Reset },
            Item { setting: Setting::Provider(4), edit: Edit::Removed },
        ]),
    );
    assert_eq!(
        result,
        Err(people::Refusal::NotWellFormed {
            at: 1,
            why: people::Malformed::Settings { setting: Setting::Provider(4), fault: Fault::Accounts, detail: None }
        })
    );
    let (result, _) =
        decide_staying(&mut core, &env, Box::new([Item { setting: Setting::Provider(3), edit: Edit::Reset }]));
    assert_eq!(
        result,
        Err(people::Refusal::NotWellFormed {
            at: 0,
            why: people::Malformed::Settings { setting: Setting::Provider(3), fault: Fault::Shape, detail: None }
        })
    );
    let mut model = core.settings.current.value(Setting::Model(1)).unwrap().as_model().unwrap().clone();
    model.number = 33;
    model.model.name = b"fixed-model".as_slice().into();
    model.model.provider = 3;
    model.model.endpoint = 3;
    let (result, out) = decide_staying(
        &mut core,
        &env,
        Box::new([Item { setting: Setting::Model(33), edit: Edit::Set(Value::Model(Box::new(model))) }]),
    );
    result.unwrap();
    assert!(providers_told(&out).is_none());
    let mut out = skein_lib::Queue::uncapped();
    core.tell_providers(&mut out);
    assert_eq!(providers_told(&out).unwrap().len(), 2);
    for value in providers_told(&out).unwrap() {
        assert_ne!(value.provider.number, 3);
    }
}

fn named_item(current: &Current, source: Setting, number: u32, name: Option<&[u8]>) -> Item {
    let (setting, mut value) = numbered_value(current, source, number);
    value.set_name(name);
    Item { setting, edit: Edit::Set(value) }
}

#[test]
fn setting_names_reserve_defaults_even_when_removed() {
    let (mut current, settings, limits, connectors) = numbered_defaults();
    let goal = Setting::Template(2);
    let chat = Setting::Template(1);
    let (_, mut chat_value) = numbered_value(&current, goal, 1);
    chat_value.set_name(Some(b"chat"));
    current.defaults.insert(chat, Default { value: chat_value, revision: 1 }).unwrap();
    current.defaults.get_mut(&goal).unwrap().value.set_name(Some(b"goal"));
    for (number, name, fault) in [
        (33, Some(b"lean-goal".as_slice()), None),
        (33, Some(b"chat".as_slice()), Some(Fault::Name)),
        (2, Some(b"goal".as_slice()), None),
        (2, None, None),
        (2, Some(b"other".as_slice()), Some(Fault::Name)),
        (33, Some(b"Goal".as_slice()), Some(Fault::Shape)),
        (9, Some(b"x".as_slice()), Some(Fault::Range)),
        (9, Some(b"Goal".as_slice()), Some(Fault::Range)),
    ] {
        let item = named_item(&current, goal, number, name);
        let setting = item.setting;
        assert_eq!(
            check_change(&current, core::slice::from_ref(&item), &settings, &connectors, &limits),
            match fault {
                Some(fault) => Err(Failure { setting, fault, detail: None }),
                None => Ok(()),
            },
            "{number} {name:?}"
        );
        if number == 2 && name.is_none() {
            apply(&mut current, &[item], 2);
            assert_eq!(current.template(2).unwrap().name.as_deref(), Some(b"goal".as_slice()));
        }
    }
    let removal = [Item { setting: chat, edit: Edit::Removed }];
    check_change(&current, &removal, &settings, &connectors, &limits).unwrap();
    apply(&mut current, &removal, 3);
    assert!(current.template(1).is_none());
    assert_eq!(
        check_change(&current, &[named_item(&current, goal, 33, Some(b"chat"))], &settings, &connectors, &limits),
        Err(Failure { setting: Setting::Template(33), fault: Fault::Name, detail: None })
    );
}

#[test]
fn an_own_name_refuses_the_later_claim_and_can_be_reused_after_rename() {
    let (mut current, settings, mut limits, connectors) = numbered_defaults();
    limits.tasks.charters = 3;
    let stock = Setting::Charter(1);
    let first = named_item(&current, stock, 33, Some(b"a"));
    let second = named_item(&current, stock, 34, Some(b"a"));
    let failure = Err(Failure { setting: second.setting, fault: Fault::Name, detail: None });
    assert_eq!(check_change(&current, &[first.clone(), second.clone()], &settings, &connectors, &limits), failure);
    check_change(&current, core::slice::from_ref(&first), &settings, &connectors, &limits).unwrap();
    apply(&mut current, &[first], 2);
    assert_eq!(check_change(&current, core::slice::from_ref(&second), &settings, &connectors, &limits), failure);
    let renamed = named_item(&current, stock, 33, Some(b"b"));
    check_change(&current, core::slice::from_ref(&renamed), &settings, &connectors, &limits).unwrap();
    // The name can also change hands atomically, in either edit order.
    check_change(&current, &[second.clone(), renamed.clone()], &settings, &connectors, &limits).unwrap();
    apply(&mut current, &[renamed], 3);
    check_change(&current, &[second], &settings, &connectors, &limits).unwrap();
}

fn cadence_template_check(ending: tasks::EndedBy, period: Duration, expected: Result<(), Failure>) {
    let mut configured = config(1);
    let mut value = template();
    value.flags.ended_by = ending;
    value.cadence = Some(tasks::Cadence { anchor: Wall::from_nanos(0), period });
    configured.defaults.templates = Box::new([value.clone()]);
    let setting = Setting::Template(value.number);
    let current = Current::new(configured.defaults, &limits(), &[]);
    assert_eq!(check(&current, &configured.settings, &configured.connectors, &limits()), expected);
    let items = [Item { setting, edit: Edit::Set(Value::Template(Box::new(value))) }];
    assert_eq!(check_change(&current, &items, &configured.settings, &configured.connectors, &limits()), expected);
}

const SHORTEST_CADENCE: Duration = Duration::from_secs(3_600);
const LONGEST_CADENCE: Duration = Duration::from_secs(366 * 24 * 3_600);

#[test]
fn standing_templates_accept_both_inclusive_cadence_bounds() {
    for period in [SHORTEST_CADENCE, LONGEST_CADENCE] {
        cadence_template_check(tasks::EndedBy::Standing, period, Ok(()));
    }
}

#[test]
fn the_settings_check_names_the_template_and_its_bad_cadence() {
    for (ending, period) in [
        (tasks::EndedBy::Result, SHORTEST_CADENCE),
        (tasks::EndedBy::Standing, Duration::from_nanos(SHORTEST_CADENCE.as_nanos() - 1)),
        (tasks::EndedBy::Standing, Duration::from_nanos(LONGEST_CADENCE.as_nanos() + 1)),
    ] {
        cadence_template_check(
            ending,
            period,
            Err(Failure { setting: Setting::Template(1), fault: Fault::Cadence, detail: None }),
        );
    }
}

#[test]
fn a_project_charter_sets_followers_take_the_configured_charter_bound() {
    const BOUND: u32 = 9;
    let mut limits = limits();
    limits.tasks.charters = BOUND;
    let mut followers = List::with_capacity(BOUND + 1);
    for suffix in b'a'..=b'j' {
        followers.push(Box::from([b'f', suffix].as_slice())).expect("one name per fixture row");
    }
    let followers = followers.as_slice();
    let fits = usize::try_from(BOUND).expect("index fits");
    assert_eq!(project_charters::check_followers(&followers[..fits], &limits), Ok(()));
    assert_eq!(
        project_charters::check_followers(followers, &limits),
        Err(ProjectChartersFault::FollowerCount { follower: followers[fits].clone(), bound: BOUND })
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Copy(u32),
    EraseHeld(u32),
    EraseHistory(u32),
    SaveRevision,
    Extent(u32),
    Other,
}

fn steps(writes: List<crate::Write>) -> ([Step; 8], usize) {
    use crate::Write;
    let mut said = [Step::Other; 8];
    let mut count = 0_usize;
    for write in &writes.into_boxed() {
        said[count] = match write {
            Write::CopySettingsRevision(number) => Step::Copy(*number),
            Write::Erase(crate::Key::Core(crate::CoreKey::Settings(Key::Held(number)))) => Step::EraseHeld(*number),
            Write::Erase(crate::Key::Core(crate::CoreKey::Settings(Key::History(number)))) => {
                Step::EraseHistory(*number)
            }
            Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Revision { .. }))) => Step::SaveRevision,
            Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Extent { oldest, .. }))) => {
                Step::Extent(*oldest)
            }
            Write::Erase(_)
            | Write::Save(_)
            | Write::Output { .. }
            | Write::DropTranscript { .. }
            | Write::DropHistory { .. }
            | Write::Wires => Step::Other,
        };
        count = count.checked_add(1).expect("a few writes");
    }
    (said, count)
}

#[test]
fn a_revisions_old_held_row_is_copied_before_its_erase_and_older_history_is_pruned() {
    let (core, _limits) = crate::tests::core();
    let head = |number: u32| {
        Some(Revision { head: version_head(&core, number), items: Box::new([]), applications: Box::default() })
    };
    // Room for one history revision: revision 2 archives revision 1; revision 3 archives revision 2 and
    // prunes revision 1.
    let (writes, oldest) = revision_writes(head(2), List::with_capacity(0), 0, 2, 2, 1, 16);
    assert_eq!(oldest, 1);
    let (said, count) = steps(writes);
    assert_eq!(said[..count], [Step::Copy(1), Step::EraseHeld(1), Step::SaveRevision, Step::Extent(1)]);
    let (writes, oldest) = revision_writes(head(3), List::with_capacity(0), oldest, 3, 3, 1, 16);
    assert_eq!(oldest, 2);
    let (said, count) = steps(writes);
    assert_eq!(
        said[..count],
        [Step::Copy(2), Step::EraseHeld(2), Step::SaveRevision, Step::EraseHistory(1), Step::Extent(2)],
        "the copy precedes the held erase, and the revision past the kept history goes"
    );
}
