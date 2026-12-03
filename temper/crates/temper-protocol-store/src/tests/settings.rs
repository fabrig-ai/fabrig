//! Settings rows and their bounds (temper/docs/design/protocol/store.md, sections 2 to 3, and temper/docs/design/protocol/store-versions.md, section 1).
use super::fixtures;
use crate::{Undecodable, keys, records, v25 as w};
use skein_codec::Record;
use temper_engine_domain_forge_vocabulary::{self as forge, settings as d};

fn rule() -> d::LandingRule {
    d::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern {
            segments: Box::new([Box::from(b"forge".as_slice()), Box::from(b"branch".as_slice())]),
            last: forge::GateLast::Exact(Box::from(b"main".as_slice())),
        },
        enforce: true,
        ci: false,
        up_to_date: true,
        gates: Box::new([
            d::RuleGate { number: 7, blocking: true, freshness: forge::JudgeFreshness::Exact },
            d::RuleGate { number: 9, blocking: false, freshness: forge::JudgeFreshness::Clean },
        ]),
        approvals: Box::new([
            d::RuleApproval { role: 1, people: 2, freshness: forge::JudgeFreshness::Clean },
            d::RuleApproval { role: 2, people: 3, freshness: forge::JudgeFreshness::Exact },
        ]),
    }
}
fn row(edit: d::Edit) -> forge::Stored {
    forge::Stored::Setting(d::SettingRow {
        key: d::SettingKey { kind: 1, scope: 0, number: 1, slot: d::SettingSlot::Default },
        edit,
    })
}
#[test]
fn settings_round_trip_every_slot_edit_value_and_pattern_last_and_match_their_key() {
    use temper_protocol_reaches::{Class, Classes, Item, PathSet, Subject};
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let classes = Classes {
        items: Box::new([Item {
            subject: Subject::Set(6),
            words: b"keep the wire format".as_slice().into(),
            class: Class::Ask,
            act: None,
        }]),
        sets: Box::new([PathSet {
            number: 6,
            name: b"protocol".as_slice().into(),
            patterns: Box::new([b"src/**".as_slice().into(), b"docs/*.md".as_slice().into()]),
        }]),
    };
    let mut open = rule();
    open.pattern.last = forge::GateLast::Open(Box::from(b"feature".as_slice()));
    open.sets = Box::new([6, 5, 4, 3, 2, 1]);
    for (kind, value) in [
        (1, d::Value::Rule(rule())),
        (2, d::Value::Rule(open)),
        (3, d::Value::Charter(u32::MAX)),
        (
            4,
            d::Value::Landing(d::ProjectLanding {
                by: temper_engine_domain_forge_change::Way::Turn,
                batch: 2,
                combine_main: temper_engine_domain_forge_landing::Combine::Squash,
                combine_other: temper_engine_domain_forge_landing::Combine::Merge,
                landing_attempts: 7,
                hook_timeout_max_seconds: 1_800,
                temper_dir_sign_off: false,
                copy_idle_ask_seconds: 3_600,
                live_copies_per_person: 1_024,
                flakes: Some(d::Flakes::Rerun(3)),
                gate_retries: 3,
                gate_timeout_ms: 70000,
                tier_retries: 4,
                verification_bound_ms: 90000,
                wait: temper_engine_domain_forge_change::Wait::Landed,
                repairs: None,
            }),
        ),
        (
            5,
            d::Value::Gates(d::ProjectGates {
                repositories: Box::new([forge::RepositoryGates {
                    repository: skein_forge::api::Repository { forge: 1, repository: 1 },
                    gates: Box::new([temper_engine_domain_forge_landing::Gate {
                        name: b"gate".as_slice().into(),
                        workflow: b"gate.yml".as_slice().into(),
                        ignored: Box::new([b"docs".as_slice().into()]),
                        blocking: true,
                        base: true,
                        report: Some(temper_engine_domain_forge_landing::GateReport {
                            artifact: b"report".as_slice().into(),
                            format: temper_engine_domain_forge_tiers::Format::Lines,
                            fuzzy: Some(b"fuzzy_".as_slice().into()),
                            matched: Some(b"slow".as_slice().into()),
                            rest: Some(b"quick".as_slice().into()),
                        }),
                    }]),
                    tiers: Box::new([forge::Tier {
                        name: b"slow".as_slice().into(),
                        workflow: b"slow.yml".as_slice().into(),
                        ignored: Box::new([]),
                        artifact: b"report".as_slice().into(),
                        format: temper_engine_domain_forge_tiers::Format::Junit,
                        follows: forge::Follows::Goals,
                        span: Some(skein_lib::Duration::from_millis(60000)),
                        description: b"slow tests".as_slice().into(),
                    }]),
                }]),
            }),
        ),
        (6, d::Value::Questions(temper_engine_domain_forge_change::Route::None)),
        (6, d::Value::Questions(temper_engine_domain_forge_change::Route::Up)),
        (7, d::Value::Ways(d::ProjectWays { drafts: true, goals: false, changes: true, way: u32::MAX })),
        (9, d::Value::CharterWords(Box::from([b'l'; 120].as_slice()))),
        (
            10,
            d::Value::ProjectWords(d::ProjectWords {
                headline: Box::from([b'h'; 120].as_slice()),
                lede: Box::from([b'l'; 480].as_slice()),
            }),
        ),
        (8, d::Value::Classes(classes.clone())),
        (
            14,
            d::Value::ProjectAreas(d::ProjectAreas {
                areas: Box::new([d::Area {
                    name: b"tests".as_slice().into(),
                    words: b"C tests".as_slice().into(),
                    owner: d::AreaOwner::Task(u64::MAX),
                }]),
            }),
        ),
        (15, d::Value::ProjectTriager(d::ProjectTriager { owner: d::AreaOwner::Task(u64::MAX) })),
        (
            14,
            d::Value::ProjectAreas(d::ProjectAreas {
                areas: Box::new([d::Area {
                    name: b"tests".as_slice().into(),
                    words: b"C tests".as_slice().into(),
                    owner: d::AreaOwner::Party(u64::MAX),
                }]),
            }),
        ),
        (15, d::Value::ProjectTriager(d::ProjectTriager { owner: d::AreaOwner::Party(u64::MAX) })),
        (
            14,
            d::Value::ProjectAreas(d::ProjectAreas {
                areas: Box::new([d::Area {
                    name: b"tests".as_slice().into(),
                    words: b"C tests".as_slice().into(),
                    owner: d::AreaOwner::Role(u32::MAX),
                }]),
            }),
        ),
        (15, d::Value::ProjectTriager(d::ProjectTriager { owner: d::AreaOwner::Role(u32::MAX) })),
        (
            14,
            d::Value::ProjectAreas(d::ProjectAreas {
                areas: Box::new([d::Area {
                    name: b"tests".as_slice().into(),
                    words: b"C tests".as_slice().into(),
                    owner: d::AreaOwner::Charter(u32::MAX),
                }]),
            }),
        ),
        (15, d::Value::ProjectTriager(d::ProjectTriager { owner: d::AreaOwner::Charter(u32::MAX) })),
        (
            14,
            d::Value::ProjectAreas(d::ProjectAreas {
                areas: Box::new([d::Area {
                    name: b"tests".as_slice().into(),
                    words: b"C tests".as_slice().into(),
                    owner: d::AreaOwner::CharterNamed(b"triager".as_slice().into()),
                }]),
            }),
        ),
        (
            15,
            d::Value::ProjectTriager(d::ProjectTriager {
                owner: d::AreaOwner::CharterNamed(b"triager".as_slice().into()),
            }),
        ),
        (11, d::Value::Goal(d::TemplateGoal { design: false, close_out: false })),
        (11, d::Value::Goal(d::TemplateGoal { design: true, close_out: true })),
        (11, d::Value::Goal(d::TemplateGoal { design: true, close_out: false })),
        (11, d::Value::Goal(d::TemplateGoal { design: false, close_out: true })),
    ] {
        for slot in [
            d::SettingSlot::Default,
            d::SettingSlot::Change,
            d::SettingSlot::Proposal(u64::MAX),
            d::SettingSlot::Replaced(u64::MAX),
        ] {
            for edit in
                [d::Edit::Set(d::SizedValue { value: value.clone(), size: 123 }), d::Edit::Remove, d::Edit::Reset]
            {
                let setting = d::SettingRow { key: d::SettingKey { kind, scope: 5, number: 2, slot }, edit };
                let row = forge::Stored::Setting(setting.clone());
                let meter = skein_world::domain::heap::Meter::new();
                meter.start();
                let cloned = row.clone();
                let held = meter.end().held();
                assert_eq!(forge::stored_bytes(&cloned), Some(held));
                drop(cloned);
                let bytes = records::encode(&row);
                assert_eq!(&bytes[..3], &[0, 25, 25]); // The current Value tag for settings.
                assert_eq!(records::decode(&bytes, &bounds), Ok(row.clone()));
                let key = keys::encode(&forge::stored_key(&row), u32::MAX).unwrap();
                assert_eq!(records::row(&key, &bytes, &bounds), Ok(row));
                let wrong =
                    keys::encode(&forge::Key::Setting(d::SettingKey { number: 3, ..setting.key }), u32::MAX).unwrap();
                assert_eq!(records::row(&wrong, &bytes, &bounds), Err(Undecodable::Malformed));
                for end in 0..bytes.len() {
                    assert_eq!(records::decode(&bytes[..end], &bounds), Err(Undecodable::Malformed));
                }
                let mut trailing = skein_lib::Writer::new(bytes.len() + 1);
                trailing.put(&bytes).unwrap();
                trailing.put(&[0]).unwrap();
                assert_eq!(records::decode(&trailing.finish(), &bounds), Err(Undecodable::Malformed));
            }
        }
    }
    for invalid in [
        Classes {
            items: Box::new([Item {
                subject: Subject::Kind(temper_protocol_reaches::Kind::Money),
                words: Box::new([]),
                class: Class::Ask,
                act: None,
            }]),
            ..classes.clone()
        },
        Classes { sets: Box::new([]), ..classes },
    ] {
        assert_eq!(
            records::decode(
                &records::encode(&row(d::Edit::Set(d::SizedValue { value: d::Value::Classes(invalid), size: 1 }))),
                &bounds
            ),
            Err(Undecodable::Malformed)
        );
    }
}
#[test]
fn setting_rules_decode_at_each_bound_and_refuse_one_more() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(bounds.limits().landing_rule_gates, fixtures::LIMITS.change_policy.gates);
    assert_eq!(bounds.limits().landing_rule_approvals, fixtures::LIMITS.roles);
    assert_eq!(
        bounds.limits().rule_pattern_segments,
        fixtures::LIMITS.authority_segments * (fixtures::LIMITS.name_bytes + 8)
    );
    for (field, bound) in [
        (0_u8, fixtures::LIMITS.change_policy.gates),
        (1, fixtures::LIMITS.roles),
        (2, fixtures::LIMITS.authority_segments),
        (3, fixtures::LIMITS.name_bytes),
        (4, fixtures::LIMITS.name_bytes),
    ] {
        for extra in [0, 1] {
            let count = bound + extra;
            let mut rule = rule();
            match field {
                0 => {
                    let mut gates = skein_lib::List::with_capacity(count);
                    for _ in 0..count {
                        gates.push(rule.gates[0]).unwrap();
                    }
                    rule.gates = gates.into_boxed();
                }
                1 => {
                    let mut approvals = skein_lib::List::with_capacity(count);
                    for _ in 0..count {
                        approvals.push(rule.approvals[0]).unwrap();
                    }
                    rule.approvals = approvals.into_boxed();
                }
                2 => {
                    let mut segments = skein_lib::List::with_capacity(count);
                    for _ in 0..count {
                        segments.push(Box::<[u8]>::default()).unwrap();
                    }
                    rule.pattern.segments = segments.into_boxed();
                }
                3 => rule.pattern.segments = Box::new([skein_lib::bytes::zeroed(usize::try_from(count).unwrap())]),
                4 => {
                    rule.pattern.last =
                        forge::GateLast::Open(skein_lib::bytes::zeroed(usize::try_from(count).unwrap()));
                }
                _ => unreachable!("table field"),
            }
            let row = row(d::Edit::Set(d::SizedValue { value: d::Value::Rule(rule), size: 1 }));
            let decoded = records::decode(&records::encode(&row), &bounds);
            if extra == 0 {
                assert_eq!(decoded, Ok(row));
            } else {
                assert_eq!(decoded, Err(Undecodable::Malformed));
            }
        }
    }
}
#[test]
fn setting_records_refuse_unknown_kinds_and_slot_tags() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for kind in [0, u32::MAX] {
        let row =
            w::SettingRow { kind, scope: 0, number: 1, slot: w::SettingSlot::Default, edit: w::SettingEdit::Remove };
        let row = w::Row { value: w::Value::Setting(row) };
        let bytes = row.encode(&w::CEILINGS).unwrap();
        assert_eq!(records::decode(&bytes, &bounds), Err(Undecodable::Malformed));
    }
    for (kind, value) in [
        (9, d::Value::CharterWords(Box::from(b"".as_slice()))),
        (9, d::Value::CharterWords(Box::from(b"line\n".as_slice()))),
        (
            10,
            d::Value::ProjectWords(d::ProjectWords {
                headline: Box::from(b"".as_slice()),
                lede: Box::from(b"lede".as_slice()),
            }),
        ),
        (
            10,
            d::Value::ProjectWords(d::ProjectWords {
                headline: Box::from(b"headline".as_slice()),
                lede: Box::from(b"lede\t".as_slice()),
            }),
        ),
    ] {
        let row = forge::Stored::Setting(d::SettingRow {
            key: d::SettingKey { kind, scope: 0, number: 1, slot: d::SettingSlot::Default },
            edit: d::Edit::Set(d::SizedValue { value, size: 1 }),
        });
        assert_eq!(
            records::decode(&records::encode(&row), &bounds),
            Err(Undecodable::Malformed),
            "invalid words for kind {kind}"
        );
    }
    let mut bytes = records::encode(&row(d::Edit::Remove));
    bytes[15] = 4; // Version, Value tag, kind, scope and number precede the slot.
    assert_eq!(records::decode(&bytes, &bounds), Err(Undecodable::Malformed));
}

#[test]
fn a_replaced_row_has_store_v25_golden_bytes() {
    let row = forge::Stored::Setting(d::SettingRow {
        key: d::SettingKey { kind: 3, scope: 0, number: 1, slot: d::SettingSlot::Replaced(3) },
        edit: d::Edit::Set(d::SizedValue { value: d::Value::Charter(2), size: 4 }),
    });
    let bytes: &[u8] =
        &[0, 25, 25, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 1, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 1, 0, 0, 0, 2, 0, 0, 0, 4];
    assert_eq!(records::encode(&row).as_ref(), bytes);
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(bytes, &bounds), Ok(row));
}

pub(super) fn follow_value() -> d::Follow {
    d::Follow {
        source: d::FollowSource {
            repository: skein_forge::api::Repository { forge: 1, repository: 12 },
            branch: b"main".as_slice().into(),
            paths: Box::new([b"src".as_slice().into(), b"include".as_slice().into()]),
        },
        target: d::FollowTarget {
            repository: skein_forge::api::Repository { forge: 1, repository: 13 },
            branch: b"stable".as_slice().into(),
        },
        owner: d::FollowOwner::Person(4),
        start: d::FollowStart::Code,
        way: Some(b"change".as_slice().into()),
        check: d::FollowCheck {
            workflow: b"tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Lines,
        },
    }
}

#[test]
fn a_follow_setting_round_trips_its_wire_value_and_every_slot() {
    follow_round_trip(follow_value());
}

#[test]
fn a_task_owned_follow_round_trips_stored_and_wire_values() {
    let mut follow = follow_value();
    follow.owner = d::FollowOwner::Task(52);
    let wire = d::follow_record(&follow).unwrap();
    let mut writer = skein_lib::Writer::new(9);
    wire.owner.write(&temper_client_protocol_wire::v1::CEILINGS, &mut writer).unwrap();
    assert_eq!(writer.finish().as_ref(), &[1, 0, 0, 0, 0, 0, 0, 0, 52]);
    let owner = w::FollowOwner::Task(w::FollowOwnerTask { task: 52 });
    let bytes = owner.encode(&w::CEILINGS).unwrap();
    assert_eq!(bytes.as_ref(), &[1, 0, 0, 0, 0, 0, 0, 0, 52]);
    follow_round_trip(follow);
}

fn follow_round_trip(follow: d::Follow) {
    use skein_lib::{Reader, Writer};
    use temper_client_protocol_wire::v1;
    let wire = d::follow_record(&follow).unwrap();
    let mut writer = Writer::new(usize::try_from(wire.measure(&v1::CEILINGS).expect("within ceilings")).unwrap());
    wire.write(&v1::CEILINGS, &mut writer).unwrap();
    let bytes = writer.finish();
    assert_eq!(d::follow_from(v1::Follow::decode(&v1::CEILINGS, &mut Reader::new(&bytes)).unwrap()), follow);
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for slot in [d::SettingSlot::Change, d::SettingSlot::Proposal(7), d::SettingSlot::Replaced(2)] {
        for edit in [
            d::Edit::Set(d::SizedValue {
                value: d::Value::Follow(follow.clone()),
                size: wire.measure(&v1::CEILINGS).expect("within ceilings"),
            }),
            d::Edit::Remove,
            d::Edit::Reset,
        ] {
            let key = d::SettingKey { kind: 12, scope: 2, number: 1, slot };
            let row = forge::Stored::Setting(d::SettingRow { key, edit });
            let meter = skein_world::domain::heap::Meter::new();
            meter.start();
            let cloned = row.clone();
            let held = meter.end().held();
            assert_eq!(forge::stored_bytes(&cloned), Some(held));
            drop(cloned);
            let bytes = records::encode(&row);
            assert_eq!(records::decode(&bytes, &bounds), Ok(row.clone()));
            let key = keys::encode(&forge::Key::Setting(key), u32::MAX).unwrap();
            assert_eq!(records::row(&key, &bytes, &bounds), Ok(row));
        }
    }
}

#[test]
fn retired_setting_tags_refuse_with_the_setting_identity() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let tag = w::Route::Retired.encode(&w::CEILINGS).unwrap();
    assert_eq!(tag.as_ref(), &[1], "the retired route retains the old tag");
    let tag = w::Route::Up.encode(&w::CEILINGS).unwrap();
    assert_eq!(tag.as_ref(), &[2], "up is never read as the retired route");
    for (kind, scope, number, value) in [
        (6, 2, 1, w::SettingValue::Questions(w::ProjectQuestions { route: w::Route::Retired })),
        (3, 0, 3, w::SettingValue::Charter(w::CharterValue { number: 6 })),
    ] {
        for slot in [d::SettingSlot::Change, d::SettingSlot::Replaced(2)] {
            let key = d::SettingKey { kind, scope, number, slot };
            let stored_slot = match slot {
                d::SettingSlot::Change => w::SettingSlot::Change,
                d::SettingSlot::Replaced(number) => w::SettingSlot::Replaced(w::Number { number }),
                d::SettingSlot::Default | d::SettingSlot::Proposal(_) => {
                    unreachable!("the test exercises current and replaced rows")
                }
            };
            let row = w::SettingRow {
                kind,
                scope,
                number,
                slot: stored_slot,
                edit: w::SettingEdit::Set(Box::new(w::SizedValue { value: value.clone(), size: 1 })),
            };
            let row = w::Row { value: w::Value::Setting(row) };
            let bytes = row.encode(&w::CEILINGS).unwrap();
            assert_eq!(records::decode(&bytes, &bounds), Err(Undecodable::Setting(key)));
            let encoded_key = keys::encode(&forge::Key::Setting(key), u32::MAX).unwrap();
            assert_eq!(records::row(&encoded_key, &bytes, &bounds), Err(Undecodable::Setting(key)));
            assert_eq!(records::row(b"wrong key", &bytes, &bounds), Err(Undecodable::Malformed));
        }
    }
}

#[test]
fn temper_limits_rows_keep_overrides_and_refuse_bad_order() {
    use jig_domain_core_vocabulary::settings::Override;
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let overrides = Box::new([Override {
        name: b"forge.entries".as_slice().into(),
        value: u64::MAX,
        reason: "développement".as_bytes().into(),
    }]);
    let row = forge::Stored::Setting(d::SettingRow {
        key: d::SettingKey { kind: 22, scope: 0, number: 1, slot: d::SettingSlot::Change },
        edit: d::Edit::Set(d::SizedValue { value: d::Value::Limits(overrides.clone()), size: 50 }),
    });
    let meter = skein_world::domain::heap::Meter::new();
    meter.start();
    let cloned = row.clone();
    let held = meter.end().held();
    assert_eq!(forge::stored_bytes(&cloned), Some(held));
    drop(cloned);
    let bytes = records::encode(&row);
    assert_eq!(records::decode(&bytes, &bounds), Ok(row));
    let twice = forge::Stored::Setting(d::SettingRow {
        key: d::SettingKey { kind: 22, scope: 0, number: 1, slot: d::SettingSlot::Change },
        edit: d::Edit::Set(d::SizedValue {
            value: d::Value::Limits(Box::new([overrides[0].clone(), overrides[0].clone()])),
            size: 100,
        }),
    });
    assert_eq!(records::decode(&records::encode(&twice), &bounds), Err(Undecodable::Malformed));
}

#[test]
fn agents_setting_round_trips_and_accounts_for_owned_bytes() {
    use temper_client_protocol_wire::v1;
    let mut profile = skein_lib::List::with_capacity(1);
    profile.push(v1::AgentFigure { name: b"policy.max_turns".as_slice().into(), value: 900 }).unwrap();
    let limits = v1::AgentLimits {
        window: u32::MAX,
        output: 1,
        reasoning_item: 1,
        head_ms: u64::MAX,
        idle_ms: 1,
        oversized: v1::Oversized::Drop,
    };
    let mut endpoints = skein_lib::List::with_capacity(1);
    endpoints.push(v1::AgentEndpointLimits { endpoint: b"openai".as_slice().into(), limits: limits.clone() }).unwrap();
    let value = v1::AgentFigures { profile, endpoints, fallback: limits };
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for slot in
        [d::SettingSlot::Default, d::SettingSlot::Change, d::SettingSlot::Proposal(7), d::SettingSlot::Replaced(2)]
    {
        let key = d::SettingKey { kind: 20, scope: 0, number: 1, slot };
        let row = forge::Stored::Setting(d::SettingRow {
            key,
            edit: d::Edit::Set(d::SizedValue {
                size: value.measure(&v1::CEILINGS).expect("within ceilings"),
                value: d::Value::AgentFigures(value.clone()),
            }),
        });
        let meter = skein_world::domain::heap::Meter::new();
        meter.start();
        let cloned = row.clone();
        let held = meter.end().held();
        assert_eq!(forge::stored_bytes(&cloned), Some(held));
        drop(cloned);
        let bytes = records::encode(&row);
        assert_eq!(records::decode(&bytes, &bounds), Ok(row.clone()));
        let key = keys::encode(&forge::Key::Setting(key), u32::MAX).unwrap();
        assert_eq!(records::row(&key, &bytes, &bounds), Ok(row));
    }
}

#[test]
fn kind_four_reads_an_earlier_repair_goal_by_skipping_it() {
    use skein_codec::{
        layout::{Plan, Workspace},
        schema,
    };
    let repairs = d::RepairSettings { goals: 16, attempts: 8, deadline_ms: 604_800_000 };
    let stored = forge::Stored::Setting(d::SettingRow {
        key: d::SettingKey { kind: 4, scope: 7, number: 1, slot: d::SettingSlot::Change },
        edit: d::Edit::Set(d::SizedValue {
            value: d::Value::Landing(d::ProjectLanding {
                wait: temper_engine_domain_forge_change::Wait::Landed,
                repairs: Some(repairs),
                ..d::ProjectLanding::default()
            }),
            size: 123,
        }),
    });
    let current = fixtures::layouts::BINARY;
    let previous = current.replace(
        "record RepairSettings { goals: u8 attempts: u8 deadline_ms: u64 }",
        concat!(
            "record NamedModel { model: bytes 4096 effort: option bytes 32 speed: option bytes 32 = none }\n",
            "record NamedLater { main: NamedModel subagents: list 64 NamedModel }\n",
            "record NamedLlm { account: option u32 main: NamedModel subagents: list 64 NamedModel later: option NamedLater }\n",
            "record RepairGoalSettings { charter: u32 llm: option NamedLlm priority: u32 budget: u64 }\n",
            "record RepairSettings { goals: u8 attempts: u8 deadline_ms: u64 goal: RepairGoalSettings }",
        ),
    );
    let old = schema::parse(previous.as_bytes()).unwrap();
    let new = schema::parse(current.as_bytes()).unwrap();
    let plan = Plan::derive(
        &old,
        old.root(b"Row", Some(b"setting")).unwrap(),
        &[],
        &new,
        new.root(b"Row", Some(b"setting")).unwrap(),
        &[],
    )
    .unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let bytes = records::encode(&stored);
    let prefix =
        w::RepairSettings { goals: repairs.goals, attempts: repairs.attempts, deadline_ms: repairs.deadline_ms }
            .encode(&w::CEILINGS)
            .unwrap();
    let mut end = None;
    for (at, part) in bytes.windows(prefix.len()).enumerate() {
        if part == prefix.as_ref() {
            assert!(end.is_none(), "one repair record");
            end = at.checked_add(prefix.len());
        }
    }
    let (head, tail) = bytes.split_at_checked(end.expect("repair record")).unwrap();
    // The old record followed the same three limits with charter, no LLM, priority and budget.
    let earlier = skein_lib::bytes::concat(&[
        head,
        &5u32.to_be_bytes(),
        &[0],
        &42u32.to_be_bytes(),
        &100_000u64.to_be_bytes(),
        tail,
    ]);
    let mut out = skein_lib::Buffer::with_capacity(4096);
    plan.convert(&earlier, &mut out, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(out.as_slice(), &bounds), Ok(stored));
}

#[test]
fn stored_classes_round_trip_and_the_earlier_layout_defaults_the_act() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema::parse,
    };
    use temper_protocol_reaches::{Classes, Way};

    let classes = Classes::stock(Way::AgentsReview);
    let row = |classes| {
        forge::Stored::Setting(d::SettingRow {
            key: d::SettingKey { kind: 8, scope: 3, number: 1, slot: d::SettingSlot::Change },
            edit: d::Edit::Set(d::SizedValue { value: d::Value::Classes(classes), size: 128 }),
        })
    };
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let marked = row(classes.clone());
    let encoded = records::encode(&marked);
    assert_eq!(records::decode(&encoded, &bounds), Ok(marked));

    let source = crate::OWNER_SET.families.first().unwrap().current;
    let (prefix, field) = source.split_once(" class: ReachClass act:").unwrap();
    let (_, suffix) = field.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" class: ReachClass }", suffix.as_bytes()]);
    let old = parse(&previous).unwrap();
    let new = parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"Row", None).unwrap();
    let new_root = new.root(b"Row", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("act defaults to none");
    let mut work = Workspace::new();
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    let mut current = skein_lib::Buffer::with_capacity(4096);
    assert!(work.fit(&write_old));
    write_old.convert(&encoded, &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let mut unmarked = classes;
    unmarked.items[7].act = None;
    assert_eq!(records::decode(current.as_slice(), &bounds), Ok(row(unmarked)));
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the previous schema text is a test-only store fixture")]
fn numeric_area_and_triager_owners_read_from_the_preceding_store_layout() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema::parse,
    };
    // No deployed layout has repairs.goal, so this fixture uses the current kind 4 shape.
    let before = include_bytes!("fixtures/store-before-named-owners.schema");
    let old = parse(before).unwrap();
    let new = parse(crate::OWNER_SET.families.first().unwrap().current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", None).unwrap();
    let new_root = new.root(b"Row", None).unwrap();
    let to_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let to_current = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    let owner = d::AreaOwner::Charter(14);
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for (kind, value, size) in [
        (
            14,
            d::Value::ProjectAreas(d::ProjectAreas {
                areas: Box::new([d::Area {
                    name: b"tests".as_slice().into(),
                    words: b"C tests".as_slice().into(),
                    owner: owner.clone(),
                }]),
            }),
            4 + (4 + 5) + (4 + 7) + 5,
        ),
        (15, d::Value::ProjectTriager(d::ProjectTriager { owner }), 5),
    ] {
        let row = forge::Stored::Setting(d::SettingRow {
            key: d::SettingKey { kind, scope: 3, number: 1, slot: d::SettingSlot::Change },
            edit: d::Edit::Set(d::SizedValue { value, size }),
        });
        let mut workspace = Workspace::new();
        let mut previous = skein_lib::Buffer::with_capacity(131_072);
        assert!(workspace.fit(&to_old));
        to_old.convert(&records::encode(&row), &mut previous, &mut workspace).unwrap();
        let mut converted = skein_lib::Buffer::with_capacity(131_072);
        assert!(workspace.fit(&to_current));
        to_current.convert(previous.as_slice(), &mut converted, &mut workspace).unwrap();
        assert_eq!(records::decode(converted.as_slice(), &bounds), Ok(row));
    }
}
