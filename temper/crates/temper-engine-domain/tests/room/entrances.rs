//! Settings and restart admission through the engine's public ports
//! (temper/docs/design/domain/agent/room.md, 4).
use crate::step_room_fixture::{rest_configuration, settled};
use crate::step_start_fixture::{self as resume_fixture, StartStore, Until};
use engine::room::{Cost, HostPart, Measure, Refusal, Short, Unfit, Wake};
use engine::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Record, Request};
use jig_domain_contract::ops;
use jig_domain_core::{
    self as core,
    settings::{self, Edit, Item, Setting, Value},
};
use jig_domain_people as people;
use jig_domain_tasks::Reasons;
use skein_lib::{Env, Queue, ReplyTo, Time, Wall};
use temper_engine_domain as engine;
use temper_engine_step_kit::room::*;
use temper_engine_step_kit::{journal::bytes, start::charter};

fn changed_row(charter: core::Charter) -> Record {
    changed_value(Setting::Charter(charter.number), Value::Charter(Box::new(charter)))
}

fn changed_value(setting: Setting, value: Value) -> Record {
    Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Changed {
        setting,
        changed: settings::Changed { value: Some(value), revision: 1 },
    })))
}

fn environment(limits: &Limits) -> Env<Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits }
}

fn open(config: engine::Config, limits: &Limits, mut store: StartStore) -> (Domain, Env<Limits>) {
    let env = environment(limits);
    let mut root = Domain::new(config, limits).unwrap();
    engine::step(&mut root, &env, Event::Restart { pending: false });
    store.run(&mut root, &env, false);
    (root, env)
}

fn restored_start_store() -> (StartStore, Env<Limits>) {
    let limits = resume_fixture::limits();
    let env = environment(&limits);
    let mut root = Domain::new(resume_fixture::config(7), &limits).unwrap();
    let mut store = StartStore::new();
    engine::step(&mut root, &env, Event::Restart { pending: false });
    store.run(&mut root, &env, false);
    (store, env)
}

fn at_load_core(host: &HostPart) -> (Domain, Env<Limits>) {
    let env = environment(&resume_fixture::limits());
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    let mut root = Domain::new(config, &env.limits).unwrap();
    engine::step(&mut root, &env, Event::Restart { pending: false });
    let phase = core::start::Phase::LoadCore;
    StartStore::new().advance(&mut root, &env, Until::Phase(phase));
    assert_eq!(root.start_stop(), None);
    assert_eq!(root.start_phase(), Some(phase));
    (root, env)
}

fn owner_with_host(host: &HostPart, limits: &Limits) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    owner_root_with_config(config, limits)
}

fn owner_root_with_limits(limits: &Limits) -> (Domain, Env<Limits>) {
    owner_root_with_config(resume_fixture::config(7), limits)
}

fn owner_root_with_config(mut config: engine::Config, limits: &Limits) -> (Domain, Env<Limits>) {
    let mut store = StartStore::new();
    // Restore the owner and projects through the store rather than reseeding them.
    let mut deployment = core::Counters::bootstrap(config.core.deployment, config.core.budgets).deployment();
    deployment.people = 1;
    deployment.sign_ins = 1;
    for project in &config.core.seed_projects {
        deployment.projects = deployment.projects.max(u64::from(project.number));
        let value =
            core::policy_snapshot(&project.policy.policy, &project.policy.permissions, &project.policy.templates)
                .unwrap();
        store.keep(Record::Core(core::Record::People(people::Stored::Policy {
            project: project.number,
            name: project.name.clone(),
            value,
        })));
    }
    store.keep(Record::Core(core::Record::Core(core::CoreRecord::Deployment(deployment))));
    for row in owner_records(&mut config.core, &[]) {
        store.keep(row);
    }
    open(config, limits, store)
}

fn root(host: &HostPart) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    open(config, &resume_fixture::limits(), StartStore::new())
}

fn refused(input: PartyInput) -> people::Refusal {
    let (mut root, env) = root(&HOST);
    engine::try_step(&mut root, &env, Event::Party(input)).unwrap();
    let mut out = Queue::uncapped();
    engine::release(&mut root, &env, &mut out);
    engine::release(&mut root, &env, &mut out);
    let Some(Request::Party(PartyRequest::Deliver(Delivery::WebReply { to, reply: people::Reply::Refused(why) }))) =
        out.pop()
    else {
        panic!("charter refused at the settings entrance");
    };
    assert_eq!(to.into_token(), REPLY);
    assert!(out.is_empty());
    why
}
fn judged() -> people::Refusal {
    people::Refusal::Judged { at: 1, setting: Setting::Charter(CHARTER), why: WORDS.into() }
}

#[test]
fn a_partys_change_counts_every_part() {
    fn item(charter: engine::Charter) -> Box<[Item]> {
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(charter))) }])
    }
    // Instructions alone leave 4,000 bytes; the part and its blank line leave 998.
    let host = HostPart { bound: Some(5_001), ..HOST };
    let mut charter = short_charter();
    charter.policy.resume = false;
    let mut limits = resume_fixture::limits();
    limits.journal.run_bytes = 8_192;
    let (mut root, env) = owner_with_host(&host, &limits);
    charter.parts = parts(3_000);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), item(charter.clone()))),
        people::Reply::Refused(people::Refusal::Judged {
            at: 0,
            setting: Setting::Charter(CHARTER),
            why: b"charter 1 on a first wake leaves its brief 998 bytes of its host part's 5,001; it needs at least 2,048"
                .as_slice()
                .into(),
        })
    );
    charter.parts = Box::new([]);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), item(charter))),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
}

#[test]
fn a_partys_change_judges_overlays_over_the_default() {
    party_overlays(false);
}

#[test]
fn a_partys_proposal_judges_overlays_over_the_default() {
    party_overlays(true);
}

fn party_overlays(propose: bool) {
    let default_bytes = u32::try_from(charter().policy.instructions.len()).unwrap();
    let added = SHORT_INSTRUCTIONS.checked_sub(default_bytes).unwrap().checked_sub(2).unwrap();
    let fitting = added.checked_sub(1).unwrap();
    for (overlay, short) in [
        (overlay(added, None), true),
        (overlay(0, Some(added)), true),
        (overlay(fitting, None), false),
        (overlay(0, Some(fitting)), false),
        (overlay(0, None), false),
    ] {
        let (mut root, env) = owner_with_host(&HOST, &resume_fixture::limits());
        let input = with_items(if propose { proposal() } else { change() }, overlay_items(overlay));
        let reply = settled(&mut root, &env, input);
        if short {
            assert_eq!(
                reply,
                people::Reply::Refused(people::Refusal::Judged {
                    at: 0,
                    setting: Setting::Charter(CHARTER),
                    why: WORDS.into(),
                })
            );
        } else if propose {
            let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
        } else {
            assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
        }
    }
}

fn restored_overlay(host: &HostPart, overlay: settings::Overlay) -> (Domain, Env<Limits>, StartStore) {
    let (root, env) = at_load_core(host);
    let mut old_default = charter();
    old_default.policy.instructions = Box::new([]);
    let old = settings::overlaid(&old_default, &overlay);
    assert_eq!(host.check(&old), Ok(()), "the overlay fit before the default grew");
    let mut store = StartStore::new();
    let mut deployment = jig_domain_core::test_access::core(root.test_engine()).counters.deployment();
    deployment.commits = 1;
    store.keep(Record::Core(core::Record::Core(core::CoreRecord::Deployment(deployment))));
    for setting in jig_domain_core::test_access::core(root.test_engine()).settings.current().offered().into_boxed() {
        let value = if setting == Setting::Charter(CHARTER) {
            Value::Charter(Box::new(old_default.clone()))
        } else {
            jig_domain_core::test_access::core(root.test_engine())
                .settings
                .current()
                .default_value(setting)
                .unwrap()
                .clone()
        };
        store.keep(Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Default {
            setting,
            default: settings::Default { value, revision: 1 },
        }))));
    }
    store.keep(Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Changed {
        setting: Setting::Charter(CHARTER),
        changed: settings::Changed { value: Some(Value::Overlay(Box::new(overlay))), revision: 1 },
    }))));
    // A persisted head makes this a restored settings set, not the first start.
    store.keep(Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Revision {
        history: false,
        revision: settings::Revision {
            head: settings::Head {
                number: 1,
                against: 0,
                at: Wall::EPOCH,
                by: settings::Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
            applications: Box::new([]),
        },
    }))));
    (root, env, store)
}

fn finish_load_core(root: &mut Domain, env: &Env<Limits>, mut store: StartStore) {
    store.advance(root, env, Until::Phase(core::start::Phase::LoadInbox));
}

#[test]
fn a_stored_overlay_is_judged_over_the_new_default_after_restore() {
    for fits in [false, true] {
        let default = charter();
        let added = SHORT_INSTRUCTIONS - u32::try_from(default.policy.instructions.len()).unwrap() - 2;
        let (mut root, env, store) = restored_overlay(&HOST, overlay(0, Some(added - u32::from(fits))));
        finish_load_core(&mut root, &env, store);
        if fits {
            assert_eq!(root.start_stop(), None);
            assert_ne!(root.start_phase(), Some(core::start::Phase::LoadCore));
        } else {
            assert_eq!(
                root.start_stop(),
                Some(engine::StartStop::Room(Refusal::Rendered(Short {
                    charter: CHARTER,
                    wake: Wake::First,
                    room: 2_047,
                    bound: HOST.bound.unwrap()
                })))
            );
            assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
            assert!(!root.ready());
        }
    }
}

#[test]
fn a_stored_rest_charter_does_not_count_an_unnamed_restored_model() {
    let (mut store, env) = restored_start_store();
    store.keep(changed_row(rest_charter()));
    store.keep(changed_value(Setting::Model(NEW_MODEL), Value::Model(Box::new(added_model()))));
    let mut config = resume_fixture::config(7);
    config.host_part = REST_HOST;
    let mut root = Domain::new(config, &env.limits).unwrap();
    engine::step(&mut root, &env, Event::Restart { pending: false });
    finish_load_core(&mut root, &env, store);
    assert_eq!(root.start_stop(), None);
    assert_ne!(root.start_phase(), Some(core::start::Phase::LoadCore));
}

#[test]
fn a_partys_change_refuses_the_short_charter_item() {
    assert_eq!(refused(change()), judged());
}

#[test]
fn party_changes_and_proposals_can_enable_rest_where_the_named_part_fits() {
    for (input, proposes) in [(change(), false), (proposal(), true)] {
        let (mut root, env) = owner_root_with_config(rest_configuration(false, true), &resume_fixture::limits());
        let reply = settled(&mut root, &env, with_items(input, rest_items()));
        if proposes {
            let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
        } else {
            assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
        }
    }
}

#[test]
fn an_unnamed_model_item_passes_when_rest_fills_the_floor() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, false), &resume_fixture::limits());
    let reply = settled(&mut root, &env, with_items(change(), model_items()));
    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
}

#[test]
fn a_catalogue_add_act_can_add_an_unnamed_model_to_rest() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, false), &resume_fixture::limits());
    let input = PartyInput::Act {
        act: Box::new(ops::Act::one(
            ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [1; 16] },
            jig_domain_contract::requests::ApplicationScope::Deployment,
            ops::Op::ChangeSettings { against: 0, digest: [2; 32], projects: Box::new([]) },
        )),
        carrying: Some(core::Carrying::Model(settings::catalogue::ModelAct::Add {
            provider: added_model().model.provider,
            name: EXTRA_NAME.into(),
        })),
        models: Box::new([]),
        kinds: Box::new([]),
    };
    assert_eq!(
        settled(&mut root, &env, input),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
}

#[test]
fn a_limits_item_can_admit_another_unnamed_alternative() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, true), &no_alternatives());
    let reply = settled(&mut root, &env, with_items(change(), limits_items()));
    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
}

#[test]
fn a_named_model_speed_change_still_meets_rest_room() {
    use jig_domain_contract::settings::Speed;
    let (mut root, env) = owner_root_with_config(rest_configuration(true, true), &resume_fixture::limits());
    let core = jig_domain_core::test_access::core(root.test_engine());
    let mut model = settings::catalogue::entries(core.settings.current())[0].clone();
    let setting = Setting::Model(model.number);
    let speed = Speed {
        name: b"fast".as_slice().into(),
        also: Box::new([]),
        input_price: model.model.input_price,
        cached_price: model.model.cached_price,
        cache_write_price: model.model.cache_write_price,
        output_price: model.model.output_price,
    };
    model.model.speed = Some(speed.name.clone());
    model.model.speeds = Box::new([speed]);
    let items = Box::new([Item { setting, edit: Edit::Set(Value::Model(Box::new(model))) }]);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), items)),
        people::Reply::Refused(people::Refusal::Judged {
            at: 0,
            setting,
            why: b"charter 1 on a first wake is 56 bytes owned before its brief, leaving its brief 49 of the 53 its floor needs; trim its text, parts or tool families".as_slice().into(),
        })
    );
}

#[test]
fn an_unselected_model_can_be_added() {
    let (mut root, env) = owner_root_with_config(rest_configuration(false, false), &resume_fixture::limits());
    assert_eq!(
        settled(&mut root, &env, with_items(change(), model_items())),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
}

#[test]
fn a_partys_proposal_refuses_the_short_charter_item() {
    assert_eq!(refused(proposal()), judged());
}

#[test]
fn a_root_without_an_agent_checks_fixed_but_not_rendered_room() {
    let host = HostPart { bound: None, allowance: 65_536, ..HOST };
    let (mut root, env) = owner_with_host(&host, &resume_fixture::limits());
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
    let (mut root, env) = owner_with_host(&fixed_host(&short_charter()), &resume_fixture::limits());
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Refused(people::Refusal::Judged {
            at: 1,
            setting: Setting::Charter(CHARTER),
            why: FIXED_WORDS.into(),
        })
    );
}

#[test]
fn a_settings_decision_replaces_the_forges_deployment_charters() {
    let mut limits = resume_fixture::limits();
    limits.tasks.charters = 2;
    let (mut root, env) = owner_root_with_limits(&limits);
    assert!(root.forge().deployment_charters().offered.is_empty(), "the stock charter is unnamed");
    assert_eq!(root.forge().deployment_charters().limit, limits.tasks.charters);
    for (against, name) in [(1_u8, b"implementer".as_slice()), (2, b"renamed".as_slice())] {
        let charter = engine::Charter { number: 33, ..deployment_charter(name) };
        let input = {
            let change = Box::new(settings::Change {
                against: u32::from(against),
                items: Box::new([Item {
                    setting: Setting::Charter(charter.number),
                    edit: Edit::Set(Value::Charter(Box::new(charter))),
                }]),
                running: settings::Running::Stays,
            });
            PartyInput::Act {
                act: Box::new(ops::Act::one(
                    ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [against; 16] },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [against; 32],
                        projects: settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(jig_domain_core::Carrying::Settings(change)),
                models: Box::new([]),
                kinds: Box::new([]),
            }
        };
        assert_eq!(
            settled(&mut root, &env, input),
            people::Reply::Outcome(people::Outcome::SettingsChanged { revision: u32::from(against) + 1 })
        );
        let held = &root.forge().deployment_charters().offered;
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].name.as_ref(), name);
    }
}

#[test]
fn a_settings_decision_updates_the_forges_floor_review_words() {
    use temper_engine_domain_forge::{FloorReviewer, settings as forge};
    const NAME: &[u8] = b"reviewer";
    const INSTRUCTIONS: &[u8] = b"Check that the change meets its brief.";
    let mut config = resume_fixture::config(7);
    config.core.defaults.charters = Box::new([deployment_charter(NAME)]);
    config.kinds_stock = Box::new([forge::Stock {
        kind: 3,
        scope: 0,
        number: 2, // kind 3's floor review slot
        value: forge::SizedValue { value: forge::Value::Charter(CHARTER), size: 8 },
    }]);
    let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
    let mut charter = deployment_charter(NAME);
    charter.policy.instructions = INSTRUCTIONS.into();
    let part = core::CharterPart { on: Reasons::FIRST, instructions: b"Review the design too.".as_slice().into() };
    charter.parts = Box::new([part.clone()]);
    let items =
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(charter))) }]);
    let reply = settled(&mut root, &env, with_items(change(), items));
    assert_eq!(
        root.forge().deployment_charters().reviewer,
        Some(FloorReviewer { name: Some(NAME.into()), instructions: INSTRUCTIONS.into(), parts: Box::new([part]) }),
        "settings decision: {reply:?}"
    );
}

#[test]
fn the_forge_has_restored_deployment_charters_before_its_first_read() {
    use Until;
    use temper_engine_domain_forge as forge;
    use temper_limits_fixtures::start_forge::repository;
    let (mut store, mut env) = restored_start_store();
    env.limits.tasks.charters = 2;
    store.keep(changed_row(engine::Charter { number: 33, ..deployment_charter(b"restored") }));
    let repo = forge::Repository { home: true, role: forge::Role::Adopted, ..repository() };
    store.keep(Record::Forge { row: Box::new(forge::Stored::Repository(repo)) });
    let mut root = Domain::new(resume_fixture::config(7), &env.limits).unwrap();
    assert!(root.forge().deployment_charters().offered.is_empty());
    engine::step(&mut root, &env, Event::Restart { pending: true });
    assert!(store.advance(&mut root, &env, Until::ForgeRead).is_some(), "the home starts reading");
    let held = root.forge().deployment_charters();
    assert_eq!(held.offered.len(), 1);
    assert_eq!(held.offered[0].name.as_ref(), b"restored");
}

#[test]
fn a_rest_charter_leaves_project_words_the_same_room_with_five_models_or_fifty() {
    let mut named = deployment_charter(b"implementer");
    named.rest = true;
    named.policy.agents = true;
    named.policy.instructions = Box::new([]);
    let host = HostPart { allowance: 1_024, bound: None, ..REST_HOST };
    let mut limits = resume_fixture::limits();
    limits.settings.alternatives = 49;
    let mut rooms = skein_lib::List::with_capacity(2);
    for count in [5, 50] {
        let mut config = resume_fixture::config(7);
        let mut models = skein_lib::List::with_capacity(count);
        models.push(named.policy.model.clone()).unwrap();
        for number in 1..count {
            let number = skein_lib::Decimal::of(u64::from(number));
            let name = skein_lib::bytes::concat(&[b"catalogue-alternative-", number.as_bytes()]);
            models.push(core::Model { name, ..named.policy.model.clone() }).unwrap();
        }
        config.core.settings.models = models.into_boxed();
        config.core.defaults.charters = Box::new([named.clone()]);
        config.host_part = host;
        let (root, _) = owner_root_with_config(config, &limits);
        let core = jig_domain_core::test_access::core(root.test_engine());
        assert_eq!(settings::catalogue::entries(core.settings.current()).len(), usize::try_from(count).unwrap());
        let resolved = core.charter(CHARTER).unwrap().policy.alternatives.len();
        let offered = &root.forge().deployment_charters().offered[0];
        assert_eq!(offered.wakes, host.word_rooms(&named));
        for room in offered.wakes {
            assert_eq!(room.bytes, Some(1_024 - 8 - 5 - 53));
        }
        rooms.push((resolved, (offered.bytes, offered.parts, offered.wakes))).unwrap();
    }
    let [(small_count, small), (large_count, large)] = rooms.as_slice() else { panic!("two catalogues") };
    assert_eq!(*small_count, 4);
    assert!(large_count > small_count, "the full resolution grew");
    assert_eq!(small, large);
}

#[test]
fn a_stored_short_charter_refuses_before_the_next_start_phase() {
    let (mut root, env) = at_load_core(&HOST);
    let mut store = StartStore::new();
    store.keep(changed_row(short_charter()));
    finish_load_core(&mut root, &env, store);
    let mut out = Queue::uncapped();
    engine::release(&mut root, &env, &mut out);
    assert_eq!(
        root.start_stop(),
        Some(engine::StartStop::Room(Refusal::Rendered(Short {
            charter: CHARTER,
            wake: Wake::First,
            room: 2_047,
            bound: 3_048
        })))
    );
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    assert!(!root.ready());
    assert_eq!(out.pop(), Some(Request::Stop));
    engine::release(&mut root, &env, &mut out);
    assert!(out.is_empty(), "the retained refusal stops once");
}

#[test]
fn a_stored_unfit_charter_refuses_before_rendered_room() {
    // The rendered check either also fails or is skipped without a local agent.
    for bound in [HOST.bound, None] {
        let charter = short_charter();
        let (mut root, env) = at_load_core(&HostPart { bound, ..fixed_host(&charter) });
        let mut store = StartStore::new();
        store.keep(changed_row(charter));
        finish_load_core(&mut root, &env, store);
        assert_start_unfit(
            &root,
            Unfit {
                charter: CHARTER,
                wake: Wake::First,
                measure: Measure::Owned,
                bytes: 66_012,
                allowance: 65_536,
                floor: 0,
            },
        );
    }
}

#[test]
fn a_stored_overlay_short_of_the_brief_floor_refuses_start() {
    const PART: u32 = 80;
    // Default instructions (39), join (2), part (80), model name (8).
    const FIXED: u64 = 129;
    const ALLOWANCE: u64 = 1_024;
    const FLOOR: u64 = ALLOWANCE - FIXED + 1;
    let host = HostPart { allowance: ALLOWANCE, floor: Cost { encoded: FLOOR, ..ZERO }, ..HOST };
    let (mut root, env, store) = restored_overlay(&host, overlay(0, Some(PART)));
    finish_load_core(&mut root, &env, store);
    assert_start_unfit(
        &root,
        Unfit {
            charter: CHARTER,
            wake: Wake::First,
            measure: Measure::Encoded,
            bytes: FIXED,
            allowance: ALLOWANCE,
            floor: FLOOR,
        },
    );
}

fn assert_start_unfit(root: &Domain, unfit: Unfit) {
    assert_eq!(root.start_stop(), Some(engine::StartStop::Room(Refusal::Fixed(unfit))));
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    assert!(!root.ready());
}

#[test]
fn a_stored_charter_that_fits_both_checks_opens() {
    // The exact rendered room boundary and the exact fixed-part allowance.
    const INSTRUCTIONS: u32 = SHORT_INSTRUCTIONS - 1;
    const MODEL_NAME: u64 = 8; // The fixture uses `scripted`.
    let (mut store, env) = restored_start_store();
    let mut charter = charter();
    charter.policy.instructions = bytes(INSTRUCTIONS);
    let row = changed_row(charter);
    store.rows.insert(row.key(), row);
    let mut config = resume_fixture::config(7);
    config.host_part = HostPart { allowance: u64::from(INSTRUCTIONS) + MODEL_NAME, ..HOST };
    let mut root = Domain::new(config, &env.limits).unwrap();
    engine::step(&mut root, &env, Event::Restart { pending: false });
    store.run(&mut root, &env, false);
    assert!(root.ready());
    assert_eq!(root.start_stop(), None);
    assert_eq!(
        jig_domain_core::test_access::core(root.test_engine())
            .settings
            .current()
            .charter(CHARTER)
            .unwrap()
            .policy
            .instructions,
        bytes(INSTRUCTIONS)
    );
}

#[test]
fn fixed_parts_refuse_party_changes_proposals_and_default_overlays() {
    for propose in [false, true] {
        for overlaid in [false, true] {
            let mut input = if propose { proposal() } else { change() };
            let (host, at) = if overlaid {
                // Enough overlay bytes that the configured default still fits at start.
                let overlay = overlay(0, Some(1_000));
                let charter = settings::overlaid(&charter(), &overlay);
                input = with_items(input, overlay_items(overlay));
                (fixed_host(&charter), 0)
            } else {
                (fixed_host(&short_charter()), 1)
            };
            let (mut root, env) = owner_with_host(&host, &resume_fixture::limits());
            assert_eq!(
                settled(&mut root, &env, input),
                people::Reply::Refused(people::Refusal::Judged {
                    at,
                    setting: Setting::Charter(CHARTER),
                    why: FIXED_WORDS.into(),
                })
            );
        }
    }
}

fn composed(
    fields: &engine::Charter,
    words: &settings::Overlay,
    instructions: u32,
    project_parts: u32,
) -> engine::Charter {
    let mut project = fields.clone();
    project.policy.instructions = bytes(instructions);
    let part = core::CharterPart { on: Reasons::FIRST, instructions: b"part".as_slice().into() };
    let mut parts = skein_lib::List::with_capacity(project_parts);
    for _ in 0..project_parts {
        parts.push(part.clone()).unwrap();
    }
    project.parts = parts.into_boxed();
    settings::overlaid(&project, words)
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks all room measures with and without an overlay")]
fn deployment_charter_room_is_exact_for_whole_and_overlaid_settings() {
    use engine::room::BRIEF_ROOM;
    use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
    const BYTES: u32 = 256;
    const PARTS: u32 = 3;
    const FLOOR: Cost = Cost { owned: 13, encoded: 19, rendered: 0 };
    const UNBOUNDED: HostPart = HostPart { bound: None, floor: FLOOR, ..HOST };
    for overlaid in [false, true] {
        let mut config = resume_fixture::config(7);
        let mut stock = deployment_charter(b"implementer");
        stock.parts = parts(100); // The project's parts replace these, even under an overlay.
        config.core.defaults.charters = Box::new([stock.clone()]);
        config.host_part = UNBOUNDED;
        let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
        let words = if overlaid {
            let mut overlay = overlay(37, Some(41));
            overlay.parts =
                Box::new([overlay.parts[0].clone(), core::CharterPart { on: Reasons::TIMER, instructions: bytes(17) }]);
            assert_eq!(
                settled(&mut root, &env, with_items(change(), overlay_items(overlay.clone()))),
                people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
            );
            overlay
        } else {
            let mut whole = stock;
            whole.policy.instructions = b"These words are set whole.".as_slice().into();
            assert_eq!(
                settled(
                    &mut root,
                    &env,
                    with_items(
                        change(),
                        Box::new([Item {
                            setting: Setting::Charter(CHARTER),
                            edit: Edit::Set(Value::Charter(Box::new(whole))),
                        }])
                    )
                ),
                people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
            );
            settings::Overlay::empty()
        };
        let core = core::test_access::core(root.test_engine());
        let fields = core.charter(CHARTER).unwrap();
        let at = composed(fields, &words, BYTES, 0);
        let past = composed(fields, &words, BYTES + 1, 0);
        let jig_at =
            u32::try_from(policy_owned_bytes(&at.policy).unwrap() + parts_owned_bytes(&at.parts).unwrap()).unwrap();
        let rendered_at =
            UNBOUNDED.non_brief(&at, Wake::First.reasons()).max(UNBOUNDED.non_brief(&at, Wake::Later.reasons()))
                + BRIEF_ROOM;
        let first = UNBOUNDED.on_wake(&at, Wake::First.reasons());
        let extra = 123;
        let owned = HostPart {
            allowance: first.owned + FLOOR.owned + extra,
            fixed: Cost { owned: extra, ..ZERO },
            ..UNBOUNDED
        };
        let encoded = HostPart {
            allowance: first.encoded + FLOOR.encoded + extra,
            fixed: Cost { encoded: extra, ..ZERO },
            ..UNBOUNDED
        };
        let rendered = HostPart { bound: Some(rendered_at), ..UNBOUNDED };
        let project_parts = PARTS - u32::try_from(words.parts.len()).unwrap();
        for (constraint, host, run_bytes) in [
            ("jig", UNBOUNDED, jig_at),
            ("rendered", rendered, env.limits.journal.run_bytes),
            ("owned", owned, env.limits.journal.run_bytes),
            ("encoded", encoded, env.limits.journal.run_bytes),
        ] {
            let mut limits = env.limits;
            limits.journal.run_bytes = run_bytes;
            limits.tasks.charter_parts = PARTS;
            let facts = jig_domain_contract::settings::CharterFacts {
                made: fields.clone(),
                offered: Some(Box::new(fields.clone())),
                overlay: if overlaid { Some(Box::new(words.clone())) } else { None },
            };
            let mut model = added_model();
            model.number = 1;
            model.model = fields.policy.model.clone();
            let deployment =
                temper_engine_domain_settings::charter_room::snapshot(&[facts], &[model], CHARTER, &limits, &host);
            let offered = &deployment.offered[0];
            assert_eq!(
                (offered.bytes.min(offered.wakes[0].bytes).min(offered.wakes[1].bytes), offered.parts),
                (Some(u64::from(BYTES)), project_parts),
                "{constraint}, overlay {overlaid}"
            );
            let jig = engine::core_limits(&limits);
            let check = |charter: &engine::Charter| {
                settings::check::shape(Setting::Charter(CHARTER), &Value::Charter(Box::new(charter.clone())), &jig)
            };
            assert_eq!(check(&at), Ok(()));
            assert_eq!(host.check(&at), Ok(()));
            assert!(check(&past).is_err() || host.check(&past).is_err(), "{constraint}, overlay {overlaid}");
            let at_parts = composed(fields, &words, 0, project_parts);
            assert_eq!(check(&at_parts), Ok(()));
            assert_eq!(host.check(&at_parts), Ok(()));
            let past_parts = composed(fields, &words, 0, project_parts + 1);
            assert!(check(&past_parts).is_err() && host.check(&past_parts).is_ok());
        }
    }
}

#[test]
fn applying_a_charter_reserves_its_brief_floor_with_or_without_an_agent() {
    let mut charter = short_charter();
    charter.parts = parts(3_000);
    let mut limits = resume_fixture::limits();
    limits.journal.run_bytes = 8_192;
    let base = HostPart { allowance: 65_536, bound: None, ..HOST };
    let bytes = base.on_wake(&charter, Reasons::FIRST).owned;
    for bound in [Some(100_000), None] {
        for propose in [false, true] {
            for (fixed, fits) in [(54_320, false), (51_656, true)] {
                let host = HostPart {
                    bound,
                    fixed: Cost { owned: fixed - bytes, ..ZERO },
                    floor: Cost { owned: 13_880, encoded: 13_500, ..ZERO },
                    ..base
                };
                let (mut root, env) = owner_with_host(&host, &limits);
                let input = if propose { proposal() } else { change() };
                let input = with_items(
                    input,
                    Box::new([
                        Item { setting: Setting::Rules, edit: Edit::Reset },
                        Item {
                            setting: Setting::Charter(CHARTER),
                            edit: Edit::Set(Value::Charter(Box::new(charter.clone()))),
                        },
                    ]),
                );
                let reply = settled(&mut root, &env, input);
                if fits && propose {
                    let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
                } else if fits {
                    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
                } else {
                    assert_eq!(reply, people::Reply::Refused(people::Refusal::Judged {
                        at: 1,
                        setting: Setting::Charter(CHARTER),
                        why: b"charter 1 on a first wake is 54,320 bytes owned before its brief, leaving its brief 11,216 of the 13,880 its floor needs; trim its text, parts or tool families".as_slice().into(),
                    }));
                }
            }
        }
    }
}
