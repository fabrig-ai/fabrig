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
    let mut deployment = core::Counters::bootstrap(config.core.deployment).deployment();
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
fn a_stored_rest_charter_counts_a_model_only_in_the_restored_catalogue() {
    let (mut store, env) = restored_start_store();
    store.keep(changed_row(rest_charter()));
    store.keep(changed_value(Setting::Model(NEW_MODEL), Value::Model(Box::new(added_model()))));
    let mut config = resume_fixture::config(7);
    config.host_part = REST_HOST;
    let mut root = Domain::new(config, &env.limits).unwrap();
    engine::step(&mut root, &env, Event::Restart { pending: false });
    finish_load_core(&mut root, &env, store);
    assert_start_unfit(&root, REST_UNFIT);
}

#[test]
fn a_partys_change_refuses_the_short_charter_item() {
    assert_eq!(refused(change()), judged());
}

#[test]
fn a_partys_charter_item_is_judged_with_rest_resolved() {
    for input in [change(), proposal()] {
        let (mut root, env) = owner_root_with_config(rest_configuration(false, true), &resume_fixture::limits());
        assert_eq!(
            settled(&mut root, &env, with_items(input, rest_items())),
            rest_refusal(1, Setting::Charter(CHARTER))
        );
    }
}

#[test]
fn a_model_added_to_rest_is_refused_at_its_item() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, false), &resume_fixture::limits());
    let reply = settled(&mut root, &env, with_items(change(), model_items()));
    assert_eq!(reply, rest_refusal(0, Setting::Model(NEW_MODEL)));
}

#[test]
fn a_catalogue_add_act_cannot_bypass_rest_room() {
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
    assert_eq!(settled(&mut root, &env, input), rest_refusal(0, Setting::Model(NEW_MODEL)));
}

#[test]
fn a_limits_item_that_adds_an_alternative_is_refused() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, true), &no_alternatives());
    let reply = settled(&mut root, &env, with_items(change(), limits_items()));
    assert_eq!(reply, rest_refusal(0, Setting::Limits));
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
fn a_rest_charter_leaves_project_words_only_its_resolved_room() {
    let mut config = resume_fixture::config(7);
    let mut named = deployment_charter(b"implementer");
    named.rest = true;
    let extra = core::Model { name: b"catalogue-alternative".as_slice().into(), ..named.policy.model.clone() };
    config.core.settings.models = Box::new([named.policy.model.clone(), extra.clone()]);
    config.core.defaults.charters = Box::new([named.clone()]);
    let host = HostPart { allowance: 1_024, bound: None, ..HOST };
    config.host_part = host;
    let (root, _) = owner_root_with_config(config, &resume_fixture::limits());
    let core = jig_domain_core::test_access::core(root.test_engine());
    let mut resolved = core.charter(CHARTER).unwrap().clone();
    assert_eq!(resolved.policy.alternatives.as_ref(), [extra]);
    resolved.policy.instructions = Box::new([]);
    named.policy.instructions = Box::new([]);
    let offered = &root.forge().deployment_charters().offered;
    assert_eq!(offered[0].wakes, host.word_rooms(&resolved));
    for (room, named_only) in offered[0].wakes.iter().zip(host.word_rooms(&named)) {
        assert_eq!(room.bytes, Some(1_024 - 8 - 21));
        assert_eq!(named_only.bytes, Some(1_024 - 8));
    }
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
