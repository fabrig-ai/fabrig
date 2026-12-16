//! Random settings decisions agree with their durable rows through cold restarts.

use crate::settings_support as support;
use jig_core_world::fixtures;
use jig_domain_core::engine::application;
use jig_domain_core::{self as core, settings};
use jig_domain_link::Hello;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Rng, length::len_u64};
use skein_world::{
    sweep::{cases, gate},
    this_test,
};
use support::*;

mod efforts;

#[test]
fn a_standard_profile_s_whole_room_of_answers_stays_under_the_heap_ceiling_and_restarts() {
    // Standard's whole room holds four times Small's retained answers under the heap ceiling.
    support::whole_room_of_answers(&jig_protocol_config::stock());
}

fn agree(world: &jig_core_world::world::World) {
    let current = world.domain.settings();
    let mut expected = std::collections::BTreeMap::new();
    let mut changes = std::collections::BTreeMap::new();
    let mut holders = std::collections::BTreeMap::<u32, u32>::new();
    let mut held = Vec::new();
    for row in agreement_rows(world) {
        match row {
            root::Record::Core(core::Record::Core(core::CoreRecord::Settings(row))) => match row {
                settings::Record::Application { .. } => unreachable!("an application's record: apps-store"),
                settings::Record::Default { setting, default } => {
                    expected.insert(*setting, default.value.clone());
                }
                settings::Record::Changed { setting, changed } => {
                    changes.insert(*setting, changed.value.clone());
                }
                settings::Record::Revision { history: false, revision } => held.push(revision.head.number),
                settings::Record::Revision { history: true, .. }
                | settings::Record::ProjectCharters(_)
                | settings::Record::Extent { .. }
                | settings::Record::Charter { .. }
                | settings::Record::Proposal { .. } => {}
            },
            root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task))) => {
                assert!(
                    world.store.rows.contains_key(&key(settings::Key::Held(task.settings.task))),
                    "live task {} lost revision {}",
                    task.number,
                    task.settings.task
                );
                *holders.entry(task.settings.task).or_default() += 1;
                if let Some(run) = task.settings.run {
                    assert!(
                        world.store.rows.contains_key(&key(settings::Key::Held(run))),
                        "live run lost revision {run}"
                    );
                    if run != task.settings.task {
                        *holders.entry(run).or_default() += 1;
                    }
                }
            }
            _ => unreachable!("settings and live task ranges"),
        }
    }
    let defaults = expected.clone();
    for (setting, value) in changes {
        match value {
            Some(value) => {
                expected.insert(setting, value);
            }
            None => {
                expected.remove(&setting);
            }
        }
    }
    let offered = current.offered();
    assert_eq!(offered.as_slice(), expected.keys().copied().collect::<Vec<_>>());
    let catalogue: Vec<_> = offered
        .iter()
        .filter_map(|setting| match current.value(*setting) {
            Some(settings::Value::Model(model)) => Some(*model.clone()),
            _ => None,
        })
        .collect();
    for (setting, value) in expected {
        assert_eq!(current.value(setting), Some(&value));
        if let settings::Value::Overlay(overlay) = &value {
            let settings::Setting::Charter(number) = setting else { panic!("overlay setting") };
            let settings::Value::Charter(default) = &defaults[&setting] else { panic!("overlay default") };
            let made = settings::overlaid(default, overlay);
            let resolved = settings::charters::resolved(&made, &catalogue, &world.env().limits.engine)
                .expect("offered overlay resolves");
            assert_eq!(current.charter(number), Some(&resolved), "default with stored overlay");
        }
    }
    if let Some(assigned) = &world.assigned
        && let Some(row) = world.domain.core().tasks.task(assigned.task)
        && row.settings.run == Some(assigned.run.revision)
    {
        let tasks::Executor::Agent { charter } = row.executor() else { panic!("agent assignment") };
        let version =
            world.domain.core().charter_at(charter, assigned.run.revision).expect("assigned revision is held");
        assert_eq!(assigned.run.policy.instructions, version.policy.instructions, "run reads its revision's version");
    }
    assert_eq!(revision(world, current.newest(), false).head, *current.newest_head());
    for number in held {
        assert!(number == current.newest() || holders.contains_key(&number), "held revision has no holder: {number}");
    }
}
fn overlay_item(words: &[u8]) -> settings::Item {
    settings::Item {
        setting: settings::Setting::Charter(1),
        edit: settings::Edit::Set(settings::Value::Overlay(Box::new(settings::Overlay {
            instructions: words.into(),
            shell: Some(false),
            ..settings::Overlay::empty()
        }))),
    }
}
fn restart_default(world: &mut jig_core_world::world::World, prepared: &root::Config, rng: &mut Rng) {
    let mut config = jig_core_world::clone_configuration(prepared);
    config.core.defaults.charters[0].policy.instructions =
        format!("Release {}", rng.below(1_000_000)).into_bytes().into_boxed_slice();
    restart(world, config);
}

fn live_work(world: &mut jig_core_world::world::World, signed: u64) {
    // Two non-conversation goals retain their settings: one parked, one running.
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: 1,
        period: 1,
        budget: 100,
        next: None,
    })));
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(skein_lib::Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(1),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
    for request in [2, 3] {
        let mut goal = fixtures::chat(world, 1, b"Keep working".as_slice().into());
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
            goal.ops.get_mut(0)
        else {
            panic!("goal fixture")
        };
        batch[0].flags.conversation = false;
        batch[0].flags.listed = true;
        batch[0].budget = people::Budget::Named;
        batch[0].authority.spend = 40;
        let answer = ask(world, signed, request, goal);
        assert!(matches!(answer, people::Reply::Outcome(people::Outcome::Created { .. })), "{answer:?}");
        assert!(world.assigned.is_some());
        if request == 2 {
            world.end(tasks::End::Parked, 0);
        }
    }
}

fn draw_change(
    world: &mut jig_core_world::world::World,
    signed: u64,
    step: u8,
    seed: u64,
    operation: u64,
    rng: &mut Rng,
    reached: &mut [bool; 8],
) {
    reached[7] |= operation == 5;
    let previous = world.domain.settings().newest();
    let stale = rng.below(4) == 0;
    reached[0] |= stale;
    let against = previous - u32::from(stale);
    if operation < 3 {
        reached[usize::try_from(operation + 1).expect("three edits")] = true;
    }
    let item = match operation {
        0 => settings::Item { setting: settings::Setting::Template(1), edit: settings::Edit::Reset },
        1 | 3 => template_edit(world, 6 + rng.below(8)),
        4 => worker_item(step),
        5 => overlay_item(format!("overlay {seed} {step}").as_bytes()),
        _ => {
            let mut charter = world.domain.settings().charter(1).expect("settings fixture").clone();
            charter.policy.instructions = format!("random settings {seed} {step}").into_bytes().into_boxed_slice();
            settings::Item {
                setting: settings::Setting::Charter(1),
                edit: settings::Edit::Set(settings::Value::Charter(Box::new(charter))),
            }
        }
    };
    let before_rows = settings_rows(world);
    let before = world.domain.settings().value(item.setting).cloned();
    let answer = if operation == 3 {
        let old_holders = world.store.rows.values().any(|row| matches!(row, root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task))) if task.settings.task < previous || task.settings.run.is_some_and(|run| run < previous)));
        world.send(root::Event::Engine({
            let change = Box::new(settings::Change {
                against,
                items: Box::new([item.clone()]),
                running: settings::Running::Moves,
            });
            jig_domain_core::Event::Party(jig_domain_core::engine::party::In::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party {
                        reply: skein_lib::ReplyTo::new(skein_lib::Token::new(SEED)),
                        sign_in: signed,
                        key: [step + 10; 16],
                    },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    jig_domain_contract::ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [step + 10; 32],
                        projects: core::settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(core::Carrying::Settings(change)),
                models: Box::new([]),
            })
        }));
        let (_, root::Delivery::Party(core::engine::party::Out::Reply { reply, .. })) =
            world.client_peer.as_mut().expect("client").delivered.pop().expect("settings reply")
        else {
            panic!("settings reply")
        };
        reached[5] |= old_holders && matches!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { .. }));
        reply
    } else {
        change(world, signed, step + 10, against, Box::new([item.clone()]))
    };
    if stale {
        assert_eq!(settings_rows(world), before_rows);
        assert_eq!(
            answer,
            people::Reply::Outcome(people::Outcome::refused(people::Refusal::Stale { newest: previous }))
        );
    } else if world.domain.settings().value(item.setting) == before.as_ref() {
        assert_eq!(
            answer,
            people::Reply::Outcome(people::Outcome::refused(people::Refusal::NotWellFormed {
                at: 0,
                why: people::Malformed::SettingsUnchanged
            }))
        );
    } else {
        changed(&answer, previous + 1);
    }
    agree(world);
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test run selects the gate seeds from the environment")]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn random_small_settings_changes_and_stale_requests_survive_restarts() {
    let count =
        std::env::var("JIG_CORE_SETTINGS_SEEDS").ok().map_or(24, |value| value.parse::<u64>().expect("seed count"));
    let prepared = configuration();
    let mut coverage = [false; 8];
    cases(this_test!("random_small_settings_changes_and_stale_requests_survive_restarts"), 713..713 + count, |seed| {
        let reached = {
            let mut reached = [false; 8];
            let mut rng = Rng::new(seed);
            let mut world = start_with(2, jig_core_world::clone_configuration(&prepared.0), prepared.1);
            let signed = sign_in(&mut world);
            assert_eq!(revision(&world, 1, false).head.by, settings::Decider::FirstStart);
            assert!(world.store.rows.contains_key(&key(settings::Key::Default(settings::Setting::Rules))));
            assert!(matches!(
                ask(
                    &mut world,
                    signed,
                    1,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Deployment,
                        jig_domain_contract::ops::Op::MakeProject {
                            name: "Random-project".into(),
                            policy: 1,
                            maker: None
                        }
                    )
                ),
                people::Reply::Outcome(people::Outcome::ProjectMade { .. })
            ));
            assert!(
                world
                    .store
                    .rows
                    .values()
                    .any(|value| *value == record(settings::Record::Extent { oldest: 0, keys: 1 }))
            );
            live_work(&mut world, signed);
            agree(&world);
            for step in 0..16_u8 {
                let previous = world.domain.settings().newest();
                let operation = rng.below(6);
                if operation == 4 {
                    let held: Vec<_> = world
                        .store
                        .rows
                        .values()
                        .filter_map(|row| match row {
                            root::Record::Core(core::Record::Core(core::CoreRecord::Settings(
                                settings::Record::Revision { history: false, revision },
                            ))) => Some(revision.head.number),
                            root::Record::Core(_) | root::Record::Connector { .. } => None,
                        })
                        .collect();
                    let from = held[usize::try_from(rng.below(len_u64(held.len()))).expect("held index")];
                    reached[6] |= from != previous;
                    let reply = ask(
                        &mut world,
                        signed,
                        step + 10,
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Deployment,
                            jig_domain_contract::ops::Op::MoveToNewest { revision: from },
                        ),
                    );
                    assert!(
                        matches!(reply, people::Reply::Outcome(people::Outcome::MovedToNewest { .. })),
                        "{reply:?}"
                    );
                    agree(&world);
                } else {
                    draw_change(&mut world, signed, step, seed, operation, &mut rng, &mut reached);
                }
                if rng.below(4) == 0 {
                    reached[4] = true;
                    restart_default(&mut world, &prepared.0, &mut rng);
                    agree(&world);
                }
            }
            let me = frame(&mut world, signed);
            assert_eq!(
                me.projects.get(0).expect("settings fixture").templates.get(0).expect("settings fixture").grace,
                world.domain.settings().template(1).expect("settings fixture").grace
            );
            assert!(
                world.domain.settings().template(1).expect("settings fixture").grace.expect("settings fixture")
                    >= Duration::from_secs(5)
            );
            restart(&mut world, jig_core_world::clone_configuration(&prepared.0));
            agree(&world);
            reached
        };
        for at in 0..coverage.len() {
            coverage[at] |= reached[at];
        }
        Ok::<(), String>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
    if gate() {
        assert_eq!(
            coverage, [true; 8],
            "stale, reset, template, charter, restart, Moves with old holders MoveToNewest with old holders, and overlays all reached"
        );
    }
}

fn pending_settings(world: &jig_core_world::world::World) -> Vec<(u64, u32, settings::Proposal)> {
    world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            root::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Proposal {
                proposer: people::Proposer::Party(person),
                proposal,
                value,
            }))) => Some((*person, *proposal, value.clone())),
            root::Record::Core(_) | root::Record::Connector { .. } => None,
        })
        .collect()
}
fn proposal_sets_agree(world: &mut jig_core_world::world::World, signed: u64) {
    let sets = pending_settings(world);
    let pending = inventory(world, signed).pending;
    assert_eq!(pending.len(), u32::try_from(sets.len()).expect("bounded sets"));
    let task_rows: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            root::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::PersonProposal(row)))
                if row.action.is_settings() =>
            {
                Some((row.proposer, row.number, row.action.clone()))
            }
            root::Record::Core(_) | root::Record::Connector { .. } => None,
        })
        .collect();
    assert_eq!(sets.len(), task_rows.len());
    for (person, proposal, set) in sets {
        assert_eq!(set.against, world.domain.settings().newest());
        assert!(pending.iter().any(|row| row.proposer == people::Proposer::Party(person) && row.number == proposal));
        assert!(task_rows.iter().any(|(proposer, number, action)| *proposer == person
            && *number == u64::from(proposal)
            && *action
                == jig_domain_tasks::PersonAction::Settings {
                    against: set.against,
                    items: settings::proposal_heads(&set.items)
                }));
        let jig_domain_core::documents::ProposalAction::Settings { against, review: Some(review), .. } =
            proposal_document(world, signed, person, u64::from(proposal)).action
        else {
            panic!("pending settings review")
        };
        assert_eq!(against, set.against);
        assert_eq!(review.items.len(), u32::try_from(set.items.len()).expect("bounded items"));
        for (shown, item) in review.items.iter().zip(&set.items) {
            assert_eq!(shown.setting, item.setting);
            let made;
            let expected = match &item.edit {
                settings::Edit::Set(settings::Value::Overlay(overlay)) => {
                    let Some(settings::Value::Charter(default)) = world.domain.settings().default_value(item.setting)
                    else {
                        panic!("default")
                    };
                    made = settings::Value::Charter(Box::new(settings::overlaid(default, overlay)));
                    Some(&made)
                }
                settings::Edit::Set(value) => Some(value),
                settings::Edit::Removed => None,
                settings::Edit::Reset => world.domain.settings().default_value(item.setting),
            };
            assert_eq!(shown.would_be.as_ref(), expected);
        }
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "the test run selects the gate seeds from the environment")]
fn random_settings_proposals_decisions_and_restarts_keep_all_three_owners_in_agreement() {
    const SEEDS: u64 = 8;
    const STEPS: u8 = 32;
    let prepared = configuration();
    let mut coverage = [false; 6];
    let count =
        std::env::var("JIG_CORE_SETTINGS_SEEDS").ok().map_or(SEEDS, |value| value.parse::<u64>().expect("seed count"));
    let first = std::env::var("JIG_SETTINGS_PROPOSALS_SEED")
        .map_or(713, |value| value.parse::<u64>().expect("settings proposal seed"));
    let seeds = first..first.checked_add(count).expect("settings seed range");
    cases(
        this_test!("random_settings_proposals_decisions_and_restarts_keep_all_three_owners_in_agreement"),
        seeds,
        |seed| {
            let reached = {
                let mut reached = [false; 6];
                let mut rng = Rng::new(seed);
                let mut world = start_with(4, jig_core_world::clone_configuration(&prepared.0), prepared.1);
                let signed = sign_in(&mut world);
                for step in 0..STEPS {
                    let operation = usize::try_from(rng.below(6)).expect("six operations");
                    reached[operation] = true;
                    let pending = pending_settings(&world).first().cloned();
                    let key = 20 + step;
                    match operation {
                        0 => {
                            let choice = rng.below(3);
                            let item = if choice == 2 {
                                worker_item(step)
                            } else if choice == 0 {
                                overlay_item(format!("proposed overlay {seed} {step}").as_bytes())
                            } else {
                                template_edit(&world, 6 + rng.below(10))
                            };
                            let against = world.domain.settings().newest();
                            propose(&mut world, signed, key, against, Box::new([item]));
                        }
                        1 => {
                            if let Some((person, proposal, _)) = pending {
                                decide(
                                    &mut world,
                                    signed,
                                    key,
                                    person,
                                    u64::from(proposal),
                                    people::ProposalDecision::Accept,
                                    Some(people::Running::Stays),
                                );
                            }
                        }
                        2 => {
                            if let Some((person, proposal, _)) = pending {
                                decide(
                                    &mut world,
                                    signed,
                                    key,
                                    person,
                                    u64::from(proposal),
                                    people::ProposalDecision::Reject { reason: b"random rejection".as_slice().into() },
                                    None,
                                );
                            }
                        }
                        3 => {
                            if let Some((_, proposal, _)) = pending {
                                ask(
                                    &mut world,
                                    signed,
                                    key,
                                    jig_domain_people::PartyIntent::one(
                                        jig_domain_contract::requests::ApplicationScope::Project(0),
                                        jig_domain_contract::ops::Op::Withdraw { proposal: u64::from(proposal) },
                                    ),
                                );
                            }
                        }
                        4 => {
                            let item = template_edit(&world, 6 + rng.below(10));
                            let against = world.domain.settings().newest();
                            change(&mut world, signed, key, against, Box::new([item]));
                        }
                        5 => {
                            restart_default(&mut world, &prepared.0, &mut rng);
                        }
                        _ => unreachable!(),
                    }
                    agree(&world);
                    proposal_sets_agree(&mut world, signed);
                }
                reached
            };
            for (covered, reached) in coverage.iter_mut().zip(reached) {
                *covered |= reached;
            }
            Ok::<(), String>(())
        },
    )
    .unwrap_or_else(|case| panic!("{case}"));
    if gate() {
        assert_eq!(coverage, [true; 6]);
    }
}

#[test]
fn sorted_bounded_limit_overrides_pass_and_a_mutation_fails_at_its_position() {
    cases(this_test!("sorted_bounded_limit_overrides_pass_and_a_mutation_fails_at_its_position"), [71_393], |seed| {
        check_limit_overrides(seed);
        Ok::<(), String>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn check_limit_overrides(seed: u64) {
    use settings::{OVERRIDE_NAME_BYTES, OVERRIDE_REASON_BYTES, OVERRIDES, Override, OverrideFault, check_overrides};
    let mut rng = Rng::new(seed);
    for _ in 0..512 {
        let count = usize::try_from(rng.below(u64::from(OVERRIDES) + 1)).expect("bounded list");
        let mut values = Vec::new();
        for at in 0..count {
            let mut name = format!("{at:03}").into_bytes();
            let length = 3 + usize::try_from(rng.below(u64::from(OVERRIDE_NAME_BYTES) - 2)).expect("bounded name");
            name.resize(length, b'_');
            let reason =
                vec![b'r'; 1 + usize::try_from(rng.below(u64::from(OVERRIDE_REASON_BYTES))).expect("bounded reason")];
            values.push(Override {
                name: name.into_boxed_slice(),
                value: rng.next_u64(),
                reason: reason.into_boxed_slice(),
            });
        }
        assert_eq!(check_overrides(&values), Ok(()));
        if count != 0 {
            let at =
                usize::try_from(rng.below(u64::try_from(count).expect("bounded count"))).expect("bounded position");
            let expected = match rng.below(3) {
                0 => {
                    values[at].name = b"Bad".as_slice().into();
                    OverrideFault::Name { at: u32::try_from(at).expect("position") }
                }
                1 if at != 0 => {
                    let (previous, current) = values.split_at_mut(at);
                    current[0].name.clone_from(&previous[at - 1].name);
                    OverrideFault::Order { at: u32::try_from(at).expect("position") }
                }
                _ => {
                    values[at].reason = Box::new([0xff]);
                    OverrideFault::Reason { at: u32::try_from(at).expect("position") }
                }
            };
            assert_eq!(check_overrides(&values), Err(expected));
        }
    }
}

fn worker_item(digest: u8) -> settings::Item {
    settings::Item {
        setting: settings::Setting::Worker(1),
        edit: settings::Edit::Set(settings::Value::Worker(Box::new(settings::WorkerSetting {
            number: 1,
            name: b"w1".as_slice().into(),
            places: 1,
            digest: Some([digest; 32]),
            withdrawn: false,
        }))),
    }
}

#[test]
fn provider_sets_withdrawals_and_returns_survive_random_restarts() {
    let mut coverage = [false; 2];
    cases(this_test!("provider_sets_withdrawals_and_returns_survive_random_restarts"), 907..915, |seed| {
        let mut rng = Rng::new(seed);
        let mut world = start(2);
        let mut signed = sign_in(&mut world);
        for step in 0..8_u8 {
            let setting = settings::Setting::Provider(4);
            let before = world.domain.settings().value(setting).and_then(settings::Value::as_provider);
            let removed = before.is_some_and(|value| !value.withdrawn) && rng.below(2) == 0;
            let edit = if removed {
                coverage[0] = true;
                settings::Edit::Removed
            } else {
                coverage[1] = true;
                let mut value = jig_test_profile::fixtures::provider_setting(4, b"local", 5);
                value.endpoints[0].connect = Duration::from_millis(10_000 + u64::from(step));
                settings::Edit::Set(settings::Value::Provider(Box::new(value)))
            };
            let against = world.domain.settings().newest();
            changed(
                &change(&mut world, signed, step + 40, against, Box::new([settings::Item { setting, edit }])),
                against + 1,
            );
            assert_eq!(world.domain.settings().value(setting).unwrap().as_provider().unwrap().withdrawn, removed);
            agree(&world);
            if rng.below(3) == 0 {
                restart(&mut world, configuration().0);
                signed = sign_in(&mut world);
                assert_eq!(world.domain.settings().value(setting).unwrap().as_provider().unwrap().withdrawn, removed);
                agree(&world);
            }
        }
        Ok::<(), String>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
    if gate() {
        assert_eq!(coverage, [true; 2]);
    }
}
