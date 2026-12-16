//! Kinds judged, kept and used (temper/docs/design/domain/forge/change/gates.md, 2 and 3, and temper/docs/design/domain/forge/README.md, 10).
use jig_domain_core::settings as s;
use jig_domain_people as people;
use skein_fake_forge_domain::api as raw;
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, Record};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_world::kinds;

#[path = "kinds/confinement.rs"]
mod confinement;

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

#[test]
fn a_rule_out_of_bounds_is_refused_naming_what_fails() {
    let mut driver = kinds::driver();
    let gate = settings::RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Clean };
    let mut invalid = rule();
    invalid.gates = Box::new([gate, gate]);
    let items = Box::new([
        kinds::item(3, 0, 1, &settings::Value::Charter(1)),
        kinds::item(1, 0, 2, &settings::Value::Rule(invalid)),
    ]);
    driver.send(kinds::change(driver.session(), 1, 20, items));
    driver.settle();
    assert!(driver.delivered.iter().any(|delivery| matches!(delivery,
        Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::Refused(people::Refused { at: None, why: people::Why::Refusal(people::Refusal::Judged { setting, why, at: 1 }) })), .. }
        if *setting == people::Setting::Application { kind: 1, scope: 0, number: 2 }
            && why.as_ref() == settings::Refusal::Gates.words().as_ref()
    )), "forge refusal: {:?}", driver.delivered);
    assert_eq!(kinds::revision(&driver.store.rows), 1);
    assert!(!driver.store.rows.values().any(|record| matches!(record,
        Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Setting(settings::SettingRow {
            key: settings::SettingKey { slot: settings::SettingSlot::Change, .. }, ..
        }))
    )));
}

fn apply(driver: &mut temper_engine_domain_world::direct::Driver, key: u8, items: Box<[s::Item]>) {
    let against = kinds::revision(&driver.store.rows);
    driver.send(kinds::change(driver.session(), against, key, items));
    driver.settle();
    assert_eq!(kinds::revision(&driver.store.rows), against + 1, "{:?}", driver.delivered);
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
fn a_project_owner_keeps_the_status_agent_switch() {
    const PROJECT: u32 = 1;
    const KEY: u8 = 24;
    let mut driver = kinds::driver();
    let value = settings::Value::StatusAgent(settings::StatusAgent { on: true });
    apply(&mut driver, KEY, Box::new([kinds::item(23, PROJECT, 1, &value)]));
    assert_eq!(
        kept(&driver, 23, PROJECT, 1, settings::SettingSlot::Change),
        Some(&settings::Edit::Set(settings::SizedValue { value, size: 1 }))
    );
}

fn ask(driver: &mut temper_engine_domain_world::direct::Driver, key: u8, ask: jig_domain_people::PartyIntent) {
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: driver.session(),
                    key: [key; 16],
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
    driver.pump();
}

fn propose(driver: &mut temper_engine_domain_world::direct::Driver, key: u8) -> (u64, u64) {
    propose_items(driver, key, Box::new([kinds::item(1, 0, 2, &settings::Value::Rule(rule()))]))
}

fn propose_items(
    driver: &mut temper_engine_domain_world::direct::Driver,
    key: u8,
    items: Box<[s::Item]>,
) -> (u64, u64) {
    let against = kinds::revision(&driver.store.rows);
    driver.send(kinds::proposal(driver.session(), against, key, items));
    driver.settle();
    let proposal = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::WebReply {
                reply: people::Reply::Outcome(people::Outcome::Proposed { proposal, .. }),
                ..
            } = delivery
            {
                Some(*proposal)
            } else {
                None
            }
        })
        .expect("party's proposal kept");
    let stored_key = driver
        .store
        .rows
        .values()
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
        .expect("deployment-unique proposal key");
    (proposal, stored_key)
}

#[test]
fn a_proposal_of_rules_is_kept_then_accepted() {
    let mut driver = kinds::driver();
    let (proposal, key) = propose(&mut driver, 21);
    let proposed =
        kept(&driver, 1, 0, 2, settings::SettingSlot::Proposal(key)).expect("forge keeps the proposal").clone();
    assert!(matches!(&proposed, settings::Edit::Set(value) if value.value == settings::Value::Rule(rule())));
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Change), None);
    assert_eq!(kinds::revision(&driver.store.rows), 1, "a proposal changes no setting");
    ask(
        &mut driver,
        22,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Party(1),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: Some(people::Running::Stays),
            },
        ),
    );
    assert_eq!(kinds::revision(&driver.store.rows), 2, "{:?}", driver.delivered);
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Change), Some(&proposed));
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Proposal(key)), None);

    let (withdrawn, key) = propose(&mut driver, 23);
    assert!(kept(&driver, 1, 0, 2, settings::SettingSlot::Proposal(key)).is_some());
    ask(
        &mut driver,
        24,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::Withdraw { proposal: withdrawn },
        ),
    );
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Proposal(key)), None);
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Change), Some(&proposed));
    assert_eq!(kinds::revision(&driver.store.rows), 2);
}

fn project_triager(owner: settings::AreaOwner) -> settings::Value {
    settings::Value::ProjectTriager(settings::ProjectTriager { owner })
}

#[test]
fn a_deleted_project_loses_its_settings() {
    let mut driver = kinds::driver();
    apply(
        &mut driver,
        25,
        Box::new([
            kinds::item(1, 0, 2, &settings::Value::Rule(rule())),
            kinds::item(15, 1, 1, &project_triager(settings::AreaOwner::Role(0))),
        ]),
    );
    let deployment: Vec<_> = driver
        .store
        .rows
        .values()
        .filter_map(|record| {
            if let Record::Forge { row } = record
                && let forge::Stored::Setting(row) = row.as_ref()
                && row.key.scope == 0
            {
                Some(row.clone())
            } else {
                None
            }
        })
        .collect();
    assert!(kept(&driver, 15, 1, 1, settings::SettingSlot::Change).is_some());
    let chat = driver.chat_ask(1, b"work under the project rules");
    ask(&mut driver, 27, chat);
    ask(
        &mut driver,
        28,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task: 1, reason: Box::new([]), grace: None },
        ),
    );
    driver.pump();
    ask(
        &mut driver,
        26,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::RemoveProject { grace: None },
        ),
    );
    driver.hello(Token::new(7));
    driver.fire_at(Duration::from_secs(5));
    driver.settle();
    assert!(
        driver.delivered.iter().any(|delivery| matches!(
            delivery,
            Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::ProjectRemoved { project: 1 }), .. }
        )),
        "{:?}",
        driver.delivered
    );
    assert!(
        !driver.store.rows.values().any(|record| matches!(record,
            Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Setting(row) if row.key.scope == 1)
        )),
        "all of the project's setting rows are erased: {:?}",
        driver.store.rows
    );
    for row in deployment {
        assert_eq!(kept(&driver, row.key.kind, 0, row.key.number, row.key.slot), Some(&row.edit));
    }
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
fn a_landing_rule_changed_reaches_the_next_merge() {
    use temper_engine_domain_forge_change::State;
    let mut world = kinds::forge_world();
    let goal = kinds::goal(&mut world);
    let mut initial = goal_rule();
    initial.ci = true;
    initial.up_to_date = true;
    world.advance_home_file(temper_protocol_temper_dir::LANDING_TOML, &temper_landing_fixtures::rule_text(&[initial]));
    let (change, producer) = kinds::goal_change(&mut world, &goal);
    assert_eq!(
        kinds::change_row(&world, change).base.as_ref(),
        format!("temper/{}/g{}", goal.task, goal.task).as_bytes()
    );
    kinds::produce(&mut world, change, &producer);
    for _ in 0..200 {
        world.tick();
        if matches!(kinds::change_row(&world, change).change.state, State::Checking { .. }) {
            break;
        }
    }
    assert!(
        matches!(kinds::change_row(&world, change).change.state, State::Checking { .. }),
        "no CI verdict keeps the change checking"
    );
    assert_eq!(world.merges, 0);
    let rules = world
        .store
        .rows
        .values()
        .find_map(|record| {
            if let Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                s::Record::Default {
                    setting: s::Setting::Rules,
                    default: s::Default { value: s::Value::Rules(rules), .. },
                },
            ))) = record
            {
                Some(rules.clone())
            } else {
                None
            }
        })
        .expect("rules default");
    for requirement in [5, 6] {
        assert!(rules.requirements.iter().any(|rule| rule.judge.requirement == requirement));
    }
    world.advance_home_file(
        temper_protocol_temper_dir::LANDING_TOML,
        &temper_landing_fixtures::rule_text(&[goal_rule()]),
    );
    for _ in 0..200 {
        world.tick();
        if matches!(kinds::change_row(&world, change).change.state, State::Landed { .. }) {
            break;
        }
    }
    let row = kinds::change_row(&world, change);
    assert!(matches!(row.change.state, State::Landed { .. }), "{:?}", row.change.state);
    assert_eq!(world.merges, 1, "the two standing requirements met at the next merge");
    assert_eq!(row.change.updates, 0);
    assert_eq!(row.change.repairs, 0);
    assert!(!world.repository_writes.iter().any(|(_, write)| matches!(write, skein_forge::api::Write::Update { .. })));
    let pull = row.pull.expect("change pull");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number: pull })) else {
        panic!("pull")
    };
    assert!(pull.merged.is_some());
    assert!(!pull.statuses.iter().any(|status| status.state == raw::Check::Passed), "CI never passed");
    world.close();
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
fn a_restore_leaves_out_a_deleted_projects_setting() {
    let mut driver = kinds::driver();
    apply(
        &mut driver,
        44,
        Box::new([
            kinds::item(1, 0, 2, &settings::Value::Rule(rule())),
            kinds::item(15, 1, 1, &project_triager(settings::AreaOwner::Role(0))),
        ]),
    );
    ask(
        &mut driver,
        45,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::RemoveProject { grace: None },
        ),
    );
    driver.fire_at(Duration::from_secs(5));
    driver.pump();
    driver.send(kinds::restore(driver.session(), 1, 46));
    driver.settle();
    let (proposal, left_out) = kinds::restored(&driver);
    assert_eq!(left_out.as_ref(), &[s::Setting::Application { kind: 15, scope: 1, number: 1 }]);
    let key = proposal_key(&driver.store.rows, proposal);
    assert_eq!(kept(&driver, 15, 1, 1, settings::SettingSlot::Proposal(key)), None);
    assert!(kept(&driver, 1, 0, 2, settings::SettingSlot::Proposal(key)).is_some());
    ask(&mut driver, 47, decide_restore(proposal));
    assert_eq!(kinds::revision(&driver.store.rows), 3, "{:?}", driver.delivered);
}

#[test]
fn forgetting_erases_the_forges_replaced_rows() {
    use temper_engine_domain_world::{direct::Driver, store::Store};
    let mut limits = kinds::limits();
    // Keep two earlier revisions beside the current one; making 5 forgets 2.
    limits.settings.history = 2;
    // Five edits reach an existing replaced row on both sides of pruning.
    limits.people.requests = 5;
    let mut driver = Driver::cold(Store::with_limits(&limits), kinds::configuration(&limits), &limits);
    driver.settle();
    driver.sign_in();
    driver.settle();
    for (key, enforce) in [(48, true), (49, false), (50, true), (51, false)] {
        let mut value = rule();
        value.enforce = enforce;
        apply(&mut driver, key, Box::new([kinds::item(1, 0, 2, &settings::Value::Rule(value))]));
    }
    assert!(!driver.store.rows.contains_key(&engine::Key::Core(jig_domain_core::Key::Core(
        jig_domain_core::CoreKey::Settings(s::Key::History(2)),
    ))));
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Replaced(2)), None);
    assert!(
        matches!(kept(&driver, 1, 0, 2, settings::SettingSlot::Replaced(3)), Some(settings::Edit::Set(value)) if value.value == settings::Value::Rule(rule()))
    );
    // This row exists before it falls out of history, unlike revision 2's
    // first set, which replaced no changed value.
    apply(&mut driver, 52, Box::new([kinds::item(1, 0, 2, &settings::Value::Rule(rule()))]));
    assert!(!driver.store.rows.contains_key(&engine::Key::Core(jig_domain_core::Key::Core(
        jig_domain_core::CoreKey::Settings(s::Key::History(3)),
    ))));
    assert_eq!(kept(&driver, 1, 0, 2, settings::SettingSlot::Replaced(3)), None);
    let mut previous = rule();
    previous.enforce = false;
    assert!(
        matches!(kept(&driver, 1, 0, 2, settings::SettingSlot::Replaced(4)), Some(settings::Edit::Set(value)) if value.value == settings::Value::Rule(previous))
    );
}

fn project_member(driver: &mut temper_engine_domain_world::direct::Driver) -> u64 {
    driver.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(60)),
        identity: people::Identity {
            key: temper_engine_domain_forge::user_key(1, 8_u64),
            login: b"member".as_slice().into(),
            name: b"Member".as_slice().into(),
        },
    }));
    driver.settle();
    let (member, session) = driver
        .delivered
        .iter()
        .find_map(|delivery| {
            if let Delivery::WebReply { to, reply: people::Reply::SignedIn { person, sign_in, .. } } = delivery
                && *to == ReplyTo::new(Token::new(60))
            {
                Some((*person, *sign_in))
            } else {
                None
            }
        })
        .expect("member signed in");
    ask(
        driver,
        61,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([
                    people::Holding { person: 1, role: people::Role::Owner },
                    people::Holding { person: member, role: people::Role::Member },
                ]),
            },
        ),
    );
    assert!(driver.delivered.iter().any(|delivery| matches!(
        delivery,
        Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::RolesSet { project: 1 }), .. }
    )));
    session
}

#[test]
fn a_project_member_reads_its_triager_at_its_revisions() {
    let mut driver = kinds::driver();
    let earlier = project_triager(settings::AreaOwner::Role(0));
    let later = project_triager(settings::AreaOwner::Charter(2));
    for (key, value) in [(67, &earlier), (68, &later)] {
        apply(&mut driver, key, Box::new([kinds::item(15, 1, 1, value)]));
    }
    let member = project_member(&mut driver);
    for (revision, value) in [(2, earlier), (3, later)] {
        const REPLY: ReplyTo = ReplyTo::new(Token::new(70));
        driver.delivered.clear();
        driver.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: REPLY,
            sign_in: member,
            scope: people::ApplicationScope::Project(1),
            query: engine::ForgeRead::RevisionSetting { kind: 15, scope: 1, number: 1, revision },
        }));
        driver.settle();
        assert!(
                driver.delivered.iter().any(|delivery| matches!(delivery,
                    Delivery::ForgeRead { reply: to, answer: engine::ForgeReadAnswer::Setting { value: Some(kept), revision: Some(read_revision), .. } }
                        if *to == REPLY && kept.value == value && *read_revision == revision
                )),
                "revision {revision}: {:?}",
                driver.delivered
            );
    }
}

#[test]
fn the_retired_forge_charter_number_is_refused_for_changes_and_proposals() {
    for proposal in [false, true] {
        for number in [3, 4] {
            let mut driver = kinds::driver();
            let before = kinds::revision(&driver.store.rows);
            let items = Box::new([kinds::item(3, 0, number, &settings::Value::Charter(2))]);
            let event = if proposal {
                kinds::proposal(driver.session(), before, 90, items)
            } else {
                kinds::change(driver.session(), before, 90, items)
            };
            driver.send(event);
            driver.settle();
            assert!(
                driver.delivered.iter().any(|delivery| matches!(
                    delivery,
                    Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::Refused(_)), .. }
                )),
                "unknown forge-charter {number}: {:?}",
                driver.delivered
            );
            assert_eq!(kinds::revision(&driver.store.rows), before);
            assert_eq!(kept(&driver, 3, 0, number, settings::SettingSlot::Change), None);
        }
    }
}

#[test]
fn a_project_owner_cannot_set_project_questions() {
    let value = settings::Value::Questions;
    refused_setting_edit(
        s::Setting::Application { kind: 6, scope: 1, number: 1 },
        temper_engine_smith::kinds::encode(&value),
        b"questions always go up",
    );
}

#[test]
fn a_project_owner_cannot_set_retired_ways() {
    refused_setting_edit(
        s::Setting::Application { kind: 7, scope: 1, number: 1 },
        Box::new([1, 1, 1, 0, 0, 0, 4]),
        b"kind 7, a project's ways, is retired: a project's ways are its .temper/ways files",
    );
}

#[test]
fn a_project_owner_cannot_set_retired_landing_or_gates_but_can_remove_one() {
    for (kind, value, why) in [
        (
            2,
            settings::Value::Rule(rule()),
            b"a project's landing is in .temper/landing.toml: change it by a landing".as_slice(),
        ),
        (
            4,
            settings::Value::Landing,
            b"a project's landing is in .temper/landing.toml: change it by a landing".as_slice(),
        ),
        (5, settings::Value::Gates, b"gates and tiers are in each repository's .temper/ci.toml".as_slice()),
    ] {
        refused_setting_edit(
            s::Setting::Application { kind, scope: 1, number: 1 },
            temper_engine_smith::kinds::encode(&value),
            why,
        );
    }
    let mut driver = kinds::driver();
    apply(
        &mut driver,
        68,
        Box::new([s::Item {
            setting: s::Setting::Application { kind: 4, scope: 1, number: 1 },
            edit: s::Edit::Removed,
        }]),
    );
    assert_eq!(kept(&driver, 4, 1, 1, settings::SettingSlot::Change), Some(&settings::Edit::Remove));
}

#[test]
fn a_project_owner_cannot_set_retired_classes() {
    let value = settings::Value::Classes(temper_protocol_reaches::Classes::stock());
    refused_setting_edit(
        s::Setting::Application { kind: 8, scope: 1, number: 1 },
        temper_engine_smith::kinds::encode(&value),
        b"kind 8, a project's classes, is retired: what reaches a person is written in .temper/ways.toml",
    );
}

#[test]
fn a_deployment_landing_rule_does_not_accept_a_path_set() {
    let mut rule = rule();
    rule.sets = Box::new([1]);
    refused_setting_edit(
        s::Setting::Application { kind: 1, scope: 0, number: 2 },
        temper_engine_smith::kinds::encode(&settings::Value::Rule(rule)),
        b"a landing rule names no path set: rules by path are written in .temper/ways.toml",
    );
}

fn refused_setting_edit(setting: s::Setting, bytes: Box<[u8]>, why: &[u8]) {
    use temper_engine_domain_world::{direct::Driver, store::Store};
    let mut limits = kinds::limits();
    // This story checks the full judgement, not jig's truncation at a smaller bound.
    limits.people.words = u32::try_from(why.len()).expect("short refusal");
    limits.tasks.message_bytes = limits.tasks.message_bytes.max(limits.people.words);
    let mut driver = Driver::cold(Store::with_limits(&limits), kinds::configuration(&limits), &limits);
    driver.settle();
    driver.sign_in();
    driver.settle();
    let before = kinds::revision(&driver.store.rows);
    // An older client's whole value is refused by the forge, not by a payload parser.
    let items = Box::new([s::Item { setting, edit: s::Edit::Set(s::Value::Application(bytes)) }]);
    driver.send(kinds::change(driver.session(), before, 62, items));
    driver.settle();
    assert!(
        driver.delivered.iter().any(|delivery| matches!(delivery,
            Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                why: people::Why::Refusal(people::Refusal::Judged { setting: got, why: said, .. }), ..
            })), .. } if *got == setting
                && said.as_ref() == why
        )),
        "{:?}",
        driver.delivered
    );
    assert_eq!(kinds::revision(&driver.store.rows), before);
    let s::Setting::Application { kind, scope, number } = setting else { panic!("application item") };
    assert_eq!(kept(&driver, kind, scope, number, settings::SettingSlot::Change), None);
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
