//! Kinds judged, kept and used.
use jig_domain_core::settings as s;
use jig_domain_people as people;
use skein_fake_forge_domain::api as raw;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, Record};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_world::kinds;

fn rule() -> settings::LandingRule {
    settings::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: forge::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }
}

fn kept(
    driver: &temper_engine_domain_world::direct::Driver,
    kind: u32,
    scope: u32,
    number: u32,
    slot: settings::SettingSlot,
) -> Option<&settings::Edit> {
    driver.store.rows.values().find_map(|record| {
        if let Record::Forge { row } = record
            && let forge::Stored::Setting(row) = row.as_ref()
            && row.key == (settings::SettingKey { kind, scope, number, slot })
        {
            Some(&row.edit)
        } else {
            None
        }
    })
}

#[test]
fn a_restart_holds_the_rules_and_finds_the_stock_unchanged() {
    use temper_engine_domain_forge_change::State;
    let mut world = kinds::forge_world();
    let goal = kinds::goal(&mut world);
    let mut initial = goal_rule();
    initial.ci = true;
    initial.up_to_date = true;
    world.advance_home_file(temper_protocol_temper_dir::LANDING_TOML, &temper_landing_fixtures::rule_text(&[initial]));
    let (change, producer) = kinds::goal_change(&mut world, &goal);
    kinds::produce(&mut world, change, &producer);
    for _ in 0..200 {
        world.tick();
        if matches!(kinds::change_row(&world, change).change.state, State::Checking { .. }) {
            break;
        }
    }
    assert!(matches!(kinds::change_row(&world, change).change.state, State::Checking { .. }));
    world.until(temper_engine_domain_world::forge_routes::Until::Ready);
    let defaults: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| {
            if let Record::Forge { row } = record
                && let forge::Stored::Setting(row) = row.as_ref()
                && row.key.slot == settings::SettingSlot::Default
            {
                Some(row.clone())
            } else {
                None
            }
        })
        .collect();
    let revision = kinds::revision(&world.store.rows);
    world.restart_with_landing_file(1, &temper_landing_fixtures::rule_text(&[goal_rule()]));
    assert_eq!(world.merges, 0, "no merge precedes the restart cut");
    for _ in 0..200 {
        world.tick();
        if matches!(kinds::change_row(&world, change).change.state, State::Landed { .. }) {
            break;
        }
    }
    assert!(
        matches!(kinds::change_row(&world, change).change.state, State::Landed { .. }),
        "the first restored change steps use the kept rule, before any new settings input"
    );
    assert_eq!(world.merges, 1);
    assert_eq!(
        kinds::revision(&world.store.rows),
        revision,
        "the core is told no default differs, so no release revision is made"
    );
    for row in defaults {
        assert_eq!(
            world.store.rows.get(&engine::Key::Forge(forge::Key::Setting(row.key))),
            Some(&Record::Forge { row: Box::new(forge::Stored::Setting(row)) })
        );
    }
    world.close();
}

fn goal_rule() -> settings::LandingRule {
    settings::LandingRule {
        pattern: forge::GatePattern {
            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from).into(),
            last: forge::GateLast::Open(b"temper".as_slice().into()),
        },
        ..rule()
    }
}

fn world_change(world: &mut temper_engine_domain_world::forge_routes::World, key: u8, items: Box<[s::Item]>) {
    let against = kinds::revision(&world.store.rows);
    world.send(kinds::change(world.signed_in.expect("owner"), against, key, items));
    world.until(temper_engine_domain_world::forge_routes::Until::Ready);
    assert_eq!(kinds::revision(&world.store.rows), against + 1, "{:?}", world.web_replies);
}

#[test]
fn the_forges_charter_change_leaves_the_goals_recipe_producer_held() {
    let mut world = kinds::forge_world();
    let goal = kinds::goal(&mut world);
    assert!(
        world.store.rows.values().any(|record| matches!(record,
            Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Setting(settings::SettingRow {
                key: settings::SettingKey { kind: 3, scope: 0, number: 1, slot: settings::SettingSlot::Default },
                edit: settings::Edit::Set(settings::SizedValue { value: settings::Value::Charter(2), .. }),
            }))
        )),
        "the forge starts with producer charter 2"
    );
    world_change(&mut world, 31, Box::new([kinds::item(3, 0, 1, &settings::Value::Charter(1))]));
    let (change, producer) = kinds::goal_change(&mut world, &goal);
    assert!(matches!(forge_kept(&world, 3, 1, settings::SettingSlot::Change),
        settings::Edit::Set(value) if value.value == settings::Value::Charter(1)));
    assert_eq!(producer.charter, 2);
    assert_eq!(kinds::change_row(&world, change).producing_charter, 2);
    assert_eq!(kinds::change_row(&world, change).review_charter, 4);

    let against = kinds::revision(&world.store.rows);
    world.send(kinds::change(
        world.signed_in.expect("owner"),
        against,
        32,
        Box::new([kinds::item(3, 0, 1, &settings::Value::Charter(3))]),
    ));
    world.until(temper_engine_domain_world::forge_routes::Until::Ready);
    assert!(
        world.web_replies.iter().any(|reply| matches!(
            reply,
            people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                at: None,
                why: people::Why::Refusal(people::Refusal::NotWellFormed {
                    at: 0,
                    why: people::Malformed::Settings {
                        setting: people::Setting::Application { kind: 3, scope: 0, number: 1 },
                        fault: people::SettingFault::Reference,
                        detail: None
                    },
                })
            }))
        )),
        "the core refuses the unoffered charter, naming kind 3: {:?}",
        world.web_replies
    );
    assert_eq!(kinds::revision(&world.store.rows), against);
    assert_eq!(kinds::change_row(&world, change).producing_charter, 2);
    world.advance_home_file(
        temper_protocol_temper_dir::LANDING_TOML,
        &temper_landing_fixtures::rule_text(&[goal_rule()]),
    );
    kinds::produce(&mut world, change, &producer);
    for _ in 0..200 {
        world.tick();
        if matches!(
            kinds::change_row(&world, change).change.state,
            temper_engine_domain_forge_change::State::Landed { .. }
        ) {
            break;
        }
    }
    assert!(matches!(
        kinds::change_row(&world, change).change.state,
        temper_engine_domain_forge_change::State::Landed { .. }
    ));
    world.close();
}

fn proposal_key(rows: &std::collections::BTreeMap<engine::Key, Record>, proposal: u64) -> u64 {
    rows.values()
        .find_map(|record| {
            if let Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                s::Record::Proposal { proposer: people::Proposer::Party(1), proposal: number, value },
            ))) = record
                && u64::from(*number) == proposal
            {
                value.key
            } else {
                None
            }
        })
        .expect("connector proposal key")
}

fn forge_kept(
    world: &temper_engine_domain_world::forge_routes::World,
    kind: u32,
    number: u32,
    slot: settings::SettingSlot,
) -> &settings::Edit {
    let key = settings::SettingKey { kind, scope: 0, number, slot };
    let Some(Record::Forge { row }) = world.store.rows.get(&engine::Key::Forge(forge::Key::Setting(key))) else {
        panic!("missing {key:?}; rows: {:?}", world.store.rows.keys().collect::<Vec<_>>())
    };
    let forge::Stored::Setting(row) = row.as_ref() else { panic!("setting row") };
    &row.edit
}

fn decide_restore(proposal: u64) -> jig_domain_people::PartyIntent {
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
        jig_domain_contract::ops::Op::DecideProposal {
            proposer: people::Proposer::Party(1),
            proposal,
            decision: people::ProposalDecision::Accept,
            running: Some(people::Running::Stays),
        },
    )
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn a_landing_rule_and_the_forges_charter_changed_then_restored() {
    use temper_engine_domain_forge_change::State;
    use temper_engine_domain_world::forge_routes::{Gate, StoryLimits, Until, World};
    // The changed charter 2 differs from this story's initial producer charter 1.
    let mut world = World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            kinds: true,
            scripted_ways: true,
            goal_closer: true,
            message_result_bytes: Some(128),
            forge_charter: Some(1),
            ..StoryLimits::default()
        },
    )
    .with_settings_history();
    // The fixture imports its kinds in a release before the party edits them.
    let goal = kinds::goal(&mut world);
    let earlier_revision = kinds::revision(&world.store.rows) + 1;
    let replaced_by = u64::from(earlier_revision + 1);
    let earlier = goal_rule();
    world_change(
        &mut world,
        40,
        Box::new([
            kinds::item(1, 0, 2, &settings::Value::Rule(earlier.clone())),
            kinds::item(3, 0, 1, &settings::Value::Charter(2)),
        ]),
    );
    let mut later = earlier.clone();
    later.ci = true;
    world_change(
        &mut world,
        41,
        Box::new([
            kinds::item(1, 0, 2, &settings::Value::Rule(later)),
            kinds::item(3, 0, 1, &settings::Value::Charter(1)),
        ]),
    );
    let rule = forge_kept(&world, 1, 2, settings::SettingSlot::Replaced(replaced_by)).clone();
    let charter = forge_kept(&world, 3, 1, settings::SettingSlot::Replaced(replaced_by)).clone();
    assert!(matches!(&rule, settings::Edit::Set(value) if value.value == settings::Value::Rule(earlier)));
    assert!(matches!(&charter, settings::Edit::Set(value) if value.value == settings::Value::Charter(2)));
    let (change, producer) = kinds::goal_change(&mut world, &goal);
    kinds::produce(&mut world, change, &producer);
    for _ in 0..200 {
        world.tick();
        if matches!(kinds::change_row(&world, change).change.state, State::Checking { .. }) {
            break;
        }
    }
    assert!(matches!(kinds::change_row(&world, change).change.state, State::Checking { .. }));
    assert_eq!(world.merges, 0);
    world.send(kinds::restore(world.signed_in.expect("owner"), earlier_revision, 42));
    world.until(Until::Ready);
    let proposal = world
        .web_replies
        .iter()
        .rev()
        .find_map(|reply| {
            if let people::Reply::Outcome(people::Outcome::Restored { proposal, to: 0, left_out }) = reply {
                assert!(left_out.is_empty());
                Some(*proposal)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("restore: {:?}", world.web_replies));
    let key = proposal_key(&world.store.rows, proposal);
    assert_eq!(forge_kept(&world, 1, 2, settings::SettingSlot::Proposal(key)), &rule);
    assert_eq!(forge_kept(&world, 3, 1, settings::SettingSlot::Proposal(key)), &charter);
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = decide_restore(proposal);
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(43)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [43; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
    assert_eq!(kinds::revision(&world.store.rows), earlier_revision + 2, "{:?}", world.web_replies);
    assert_eq!(forge_kept(&world, 1, 2, settings::SettingSlot::Change), &rule);
    assert_eq!(forge_kept(&world, 3, 1, settings::SettingSlot::Change), &charter);
    for _ in 0..200 {
        world.tick();
        if matches!(kinds::change_row(&world, change).change.state, State::Landed { .. }) {
            break;
        }
    }
    let row = kinds::change_row(&world, change);
    assert!(matches!(row.change.state, State::Landed { .. }), "{:?}", row.change.state);
    assert_eq!(world.merges, 1);
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number: row.pull.expect("pull") }))
    else {
        panic!("pull")
    };
    assert!(pull.merged.is_some());
    assert!(!pull.statuses.iter().any(|status| status.state == raw::Check::Passed), "CI never passed");
    world.close();
}

#[test]
fn a_project_restarts_with_retired_settings_but_never_serves_them() {
    for (kind, value) in [
        (2, settings::Value::Rule(rule())),
        (4, settings::Value::Landing),
        (5, settings::Value::Gates),
        (6, settings::Value::Questions),
        (7, settings::Value::Ways),
        (8, settings::Value::Classes(temper_protocol_reaches::Classes::stock())),
    ] {
        restart_with_retired_setting(kind, value);
    }
}

fn restart_with_retired_setting(kind: u32, value: settings::Value) {
    use jig_domain_core::reads::{Answer, Why};
    use temper_engine_domain_world::direct::Driver;

    let mut old = kinds::driver();
    let wall = old.env.wall;
    let mut store = old.take_store();
    let key = settings::SettingKey { kind, scope: 1, number: 1, slot: settings::SettingSlot::Change };
    let edit = settings::Edit::Set(settings::SizedValue { size: temper_engine_smith::kinds::size(&value), value });
    let mut rows = vec![
        legacy_row(key, &edit),
        legacy_row(settings::SettingKey { slot: settings::SettingSlot::Default, ..key }, &edit),
    ];
    if kind == 2 {
        rows.push(legacy_row(settings::SettingKey { scope: 0, slot: settings::SettingSlot::Default, ..key }, &edit));
    }
    store.seed(rows.into_boxed_slice(), Box::new([]));
    let limits = kinds::limits();
    let mut driver = Driver::from_store_at(store, kinds::configuration(&limits), &limits, wall);
    driver.settle();
    driver.sign_in();
    driver.settle();
    assert_eq!(kept(&driver, kind, 1, 1, settings::SettingSlot::Change), Some(&edit));
    assert_eq!(kept(&driver, kind, 1, 1, settings::SettingSlot::Default), Some(&edit));
    assert_eq!(driver.root.forge().setting(kind, 1, 1), None);
    if kind == 2 {
        assert_eq!(kept(&driver, 2, 0, 1, settings::SettingSlot::Default), Some(&edit));
    }
    let sign_in = driver.session();
    for (number, scope, query) in [
        (63, people::ApplicationScope::Project(1), engine::ForgeRead::Setting { kind, scope: 1, number: 1 }),
        (
            64,
            people::ApplicationScope::Deployment,
            engine::ForgeRead::RevisionSetting { kind, scope: 1, number: 1, revision: 1 },
        ),
        (65, people::ApplicationScope::Project(1), engine::ForgeRead::Ways { project: 1 }),
    ] {
        driver.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: ReplyTo::new(Token::new(number)),
            sign_in,
            scope,
            query,
        }));
        driver.settle();
    }
    for number in [63, 64] {
        assert!(driver.delivered.iter().any(|delivery| matches!(delivery,
            Delivery::Read { reply, answer: Answer::None(Why::Unknown) } if *reply == ReplyTo::new(Token::new(number))
        )), "{:?}", driver.delivered);
    }
    assert!(
        driver.delivered.iter().any(|delivery| matches!(delivery,
            Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::Ways(_) }
                if *reply == ReplyTo::new(Token::new(65))
        )),
        "{:?}",
        driver.delivered
    );
}

fn legacy_row(key: settings::SettingKey, edit: &settings::Edit) -> Record {
    Record::Forge { row: Box::new(forge::Stored::Setting(settings::SettingRow { key, edit: edit.clone() })) }
}
