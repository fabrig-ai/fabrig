use crate::engine::Request;
use crate::settings::{self as s, Current, Edit, Failure, Fault, Item, Overlay, Setting, Value};
use crate::tests::*;
use jig_domain_contract as contract;

pub(super) fn with_model_speeds() -> (Config, Limits) {
    let mut config = config(1);
    let mut limits = limits();
    limits.run_bytes = 4096;
    speed_example(&mut config.settings.models[0]);
    config.defaults.models = s::catalogue::defaults(&config.settings);
    config.defaults.charters[0].spend = 1000;
    (config, limits)
}

fn charter_item(value: Charter) -> Item {
    Item { setting: Setting::Charter(value.number), edit: Edit::Set(Value::Charter(Box::new(value))) }
}

#[test]
fn charter_resolution_takes_each_named_speed_or_the_models_default() {
    let (mut config, limits) = with_model_speeds();
    let first = &mut config.defaults.models[0];
    first.model.speed = Some(b"fast".as_slice().into());
    let mut rest = first.clone();
    rest.number = 2;
    rest.model.name = b"other".as_slice().into();
    rest.model.speed = Some(b"ultrafast".as_slice().into());
    let catalogue = [first.clone(), rest];
    let mut charter = config.defaults.charters[0].clone();
    charter.rest = true;
    for (choice, resolved) in [
        (Some(b"ultrafast".as_slice()), Some(b"ultrafast".as_slice())),
        (Some(b"fast".as_slice()), Some(b"fast".as_slice())),
        (Some(tasks::STANDARD_SPEED), None),
        (None, Some(b"fast".as_slice())),
    ] {
        charter.policy.model.speed = match choice {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        let value = charters::resolved(&charter, &catalogue, &limits).expect("resolves");
        assert_eq!(value.policy.model.speed.as_deref(), resolved, "{choice:?}");
        assert_eq!(value.policy.alternatives[0].speed.as_deref(), Some(b"ultrafast".as_slice()));
    }
    charter.policy.model.speed = Some(tasks::STANDARD_SPEED.into());
    charter.policy.alternatives = Box::new([catalogue[1].model.clone()]);
    charter.policy.alternatives[0].speed = Some(b"fast".as_slice().into());
    let value = charters::resolved(&charter, &catalogue, &limits).expect("resolves named alternative");
    assert_eq!(value.policy.alternatives[0].speed.as_deref(), Some(b"fast".as_slice()));
}

#[test]
fn the_named_part_does_not_append_the_rest() {
    let (config, limits) = with_model_speeds();
    let mut charter = config.defaults.charters[0].clone();
    let mut catalogue = List::with_capacity(5);
    for (number, name) in
        [(1, b"scripted".as_slice()), (2, b"stock-2"), (3, b"stock-3"), (4, b"stock-4"), (5, b"stock-5")]
    {
        let mut row = config.defaults.models[0].clone();
        row.number = number;
        row.model.name = Box::from(name);
        catalogue.push(row).expect("five fixture models");
    }
    charter.policy.alternatives = Box::new([catalogue.get(1).unwrap().model.clone()]);
    charter.rest = true;
    for (withdrawn, named, resolved) in [
        (
            false,
            [b"stock-2".as_slice()].as_slice(),
            [b"stock-2".as_slice(), b"stock-3", b"stock-4", b"stock-5"].as_slice(),
        ),
        (true, [].as_slice(), [b"stock-3".as_slice(), b"stock-4", b"stock-5"].as_slice()),
    ] {
        catalogue.get_mut(1).unwrap().withdrawn = withdrawn;
        let part = charters::named(&charter, catalogue.as_slice(), &limits).expect("named part");
        let whole = charters::resolved(&charter, catalogue.as_slice(), &limits).expect("full resolution");
        assert!(part.rest);
        assert_eq!(part.policy.model.name.as_ref(), b"scripted");
        assert_eq!(whole.policy.model.name.as_ref(), b"scripted");
        for (policy, expected) in [(part.policy, named), (whole.policy, resolved)] {
            assert_eq!(policy.alternatives.len(), expected.len());
            for (model, name) in policy.alternatives.iter().zip(expected) {
                assert_eq!(model.name.as_ref(), *name);
            }
        }
    }
}

#[test]
fn a_charter_cannot_keep_a_speed_its_catalogue_model_does_not_declare() {
    let (config, limits) = with_model_speeds();
    let mut charter = config.defaults.charters[0].clone();
    let mut model = config.defaults.models[0].clone();
    let current = Current::new(config.defaults, &limits, &[]);
    let check = |items: &[Item]| s::check_change(&current, items, &config.settings, &config.connectors, &limits);
    let failure = Err(Failure { setting: Setting::Charter(1), fault: Fault::Reference, detail: None });
    // The fixture declares its speeds only in the catalogue.
    for (speed, expected) in [
        (Some(b"fast".as_slice()), Ok(())),
        (Some(tasks::STANDARD_SPEED), Ok(())),
        (None, Ok(())),
        (Some(b"priority".as_slice()), failure),
        (Some(b"turbo".as_slice()), failure),
    ] {
        charter.policy.model.speed = match speed {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        assert_eq!(check(&[charter_item(charter.clone())]), expected, "charter {speed:?}");
        let overlay = Overlay { model: Some(charter.policy.model.clone()), ..Overlay::empty() };
        let item = Item { setting: Setting::Charter(1), edit: Edit::Set(Value::Overlay(Box::new(overlay))) };
        assert_eq!(check(&[item]), expected, "overlay {speed:?}");
    }
    // Leave a charter naming Fast, then edit only the model's declarations.
    charter.policy.model.speed = Some(b"fast".as_slice().into());
    let mut current = current;
    drop(s::apply(&mut current, &[charter_item(charter.clone())], 2));
    model.model.speed = None;
    model.model.speeds = Box::new([]);
    let item = Item { setting: Setting::Model(1), edit: Edit::Set(Value::Model(Box::new(model))) };
    let check = |items: &[Item]| s::check_change(&current, items, &config.settings, &config.connectors, &limits);
    assert_eq!(check(core::slice::from_ref(&item)), failure);
    for speed in [Some(tasks::STANDARD_SPEED), None] {
        charter.policy.model.speed = match speed {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        assert_eq!(check(&[item.clone(), charter_item(charter.clone())]), Ok(()));
    }
}

#[test]
fn a_charters_budget_must_hold_a_completion_at_its_named_speed() {
    // The fixture's standard prices round (8192 × 2500 + 1024 × 10000) / 1_000_000 up to 31.
    const STANDARD_COMPLETION: u64 = 31;
    let (mut config, limits) = with_model_speeds();
    config.defaults.models[0].model.speed = None;
    let mut charter = config.defaults.charters[0].clone();
    charter.policy.reserve_turns = 0;
    charter.spend = STANDARD_COMPLETION;
    let current = Current::new(config.defaults, &limits, &[]);
    let check =
        |charter| s::check_change(&current, &[charter_item(charter)], &config.settings, &config.connectors, &limits);
    charter.policy.model.speed = Some(tasks::STANDARD_SPEED.into());
    assert_eq!(check(charter.clone()), Ok(()));
    charter.policy.model.speed = Some(b"ultrafast".as_slice().into());
    assert_eq!(check(charter), Err(Failure { setting: Setting::Charter(1), fault: Fault::Budget, detail: None }));
}

#[test]
fn a_charter_whose_default_spend_misses_its_floor_is_refused() {
    let mut config = config(1);
    config.defaults.charters[0].spend = 1;
    let current = Current::new(config.defaults, &limits(), &[]);
    assert_eq!(
        s::check(&current, &config.settings, &config.connectors, &limits()),
        Err(Failure { setting: Setting::Charter(1), fault: Fault::Budget, detail: None })
    );
}

pub(super) fn phases() -> (Config, Limits) {
    let mut config = config(1);
    let mut limits = limits();
    limits.run_bytes = 4096;
    let first = scripted_model();
    let mut later = first.clone();
    later.name = b"later".as_slice().into();
    let mut agent = first.clone();
    agent.name = b"agent".as_slice().into();
    let mut withdrawn = first.clone();
    withdrawn.name = b"withdrawn".as_slice().into();
    config.settings.models = Box::new([first, later.clone(), agent.clone(), withdrawn]);
    config.defaults.models = s::catalogue::defaults(&config.settings);
    let charter = &mut config.defaults.charters[0];
    charter.rest = false;
    charter.policy.resume = false;
    charter.policy.later =
        Some(Box::new(charters::CharterLater { model: later, alternatives: Box::default(), subagents: None }));
    charter.policy.subagents = Some(Box::new([agent]));
    (config, limits)
}

#[test]
fn newest_and_held_charters_count_only_their_named_order_prefixes() {
    let (mut config, limits) = phases();
    let catalogue = &mut config.defaults.models;
    catalogue[3].withdrawn = true;
    let charter = &mut config.defaults.charters[0];
    charter.rest = true;
    charter.policy.alternatives = Box::new([catalogue[2].model.clone(), catalogue[3].model.clone()]);
    let (resolved, _, named) = charters::with_named_orders(charter, catalogue, &limits);
    let resolved = resolved.unwrap();
    assert_eq!(resolved.policy.order(false).1.len(), 2, "the first order takes the rest");
    assert_eq!(resolved.policy.order(true).1.len(), 2, "the later order takes the rest");
    assert_eq!(named, s::NamedOrders { first: 2, later: Some(1) });

    let mut core = core_with_config(config, &limits);
    assert_eq!(core.named_orders_at(1, 1), Some(named));

    let items = [Item {
        setting: Setting::Charter(1),
        edit: Edit::Set(Value::Overlay(Box::new(Overlay {
            alternatives: Some(Box::default()),
            later: Some(None),
            ..Overlay::empty()
        }))),
    }];
    let plan = core.settings.held_revisions().plan(core.settings.current(), &items, 2, Some(1), &limits);
    let mut out = Queue::uncapped();
    assert!(core.settings.retain_versions(&plan, &mut out));
    core.settings.hold_current_head();
    let current = core.settings.current_mut();
    drop(s::apply(current, &items, 2));
    charters::rebuild(current, &limits);
    current.head.number = 2;

    let charter = current.made_charter(1, false, &[]).unwrap();
    let catalogue = s::catalogue::entries(current);
    let (_, _, overlaid) = charters::with_named_orders(&charter, &catalogue, &limits);
    assert_eq!(overlaid, s::NamedOrders { first: 1, later: None });
    assert_eq!(core.named_orders_at(1, 2), Some(overlaid));
    assert_eq!(core.named_orders_at(1, 1), Some(named));
}

#[test]
fn charter_phase_readers_distinguish_inherited_empty_and_unused_lists() {
    let (mut config, _) = phases();
    let policy = &mut config.defaults.charters[0].policy;
    assert!(!policy.takes_later(true));
    assert!(policy.takes_later(false));
    assert_eq!(policy.order(false).0.name.as_ref(), b"scripted");
    assert_eq!(policy.order(true).0.name.as_ref(), b"later");
    assert_eq!(policy.phase_subagents(true), policy.phase_subagents(false));
    assert_eq!(policy.phase_subagents(true).unwrap()[0].name.as_ref(), b"agent");
    policy.later.as_mut().unwrap().subagents = Some(Box::default());
    assert_eq!(policy.phase_subagents(true), Some([].as_slice()));
    assert_eq!(policy.phase_subagents(false).unwrap().len(), 1);
    policy.resume = true;
    assert!(!policy.takes_later(false));
    policy.resume = false;
    policy.later = None;
    assert!(!policy.takes_later(false));
    assert_eq!(policy.order(true), policy.order(false));
}

#[test]
fn an_overlay_follows_clears_and_replaces_each_phase_field() {
    let (config, limits) = phases();
    let default = &config.defaults.charters[0];
    let mut replacement = default.policy.later.clone().unwrap();
    replacement.subagents = Some(Box::new([default.policy.model.clone()]));
    for (subagents, later) in
        [(None, Some(None)), (Some(None), None), (Some(Some(Box::default())), None), (None, Some(Some(replacement)))]
    {
        let overlay = Overlay { subagents: subagents.clone(), later: later.clone(), ..Overlay::empty() };
        let actual = s::overlaid(default, &overlay);
        assert_eq!(actual.policy.subagents, subagents.unwrap_or(default.policy.subagents.clone()));
        assert_eq!(actual.policy.later, later.unwrap_or(default.policy.later.clone()));
    }
    let mut config = config;
    config.defaults.charters[0].policy.resume = true;
    let default = config.defaults.charters[0].clone();
    let current = Current::new(config.defaults, &limits, &[]);
    assert_eq!(s::check(&current, &config.settings, &config.connectors, &limits), Ok(()));
    for item in [
        charter_item(default),
        Item {
            setting: Setting::Charter(1),
            edit: Edit::Set(Value::Overlay(Box::new(Overlay { resume: Some(true), ..Overlay::empty() }))),
        },
    ] {
        assert_eq!(s::check_change(&current, &[item], &config.settings, &config.connectors, &limits), Ok(()));
    }
}

#[test]
fn phase_lists_resolve_independently_and_only_the_orders_take_the_rest() {
    let (mut config, limits) = phases();
    let rows = &mut config.defaults.models;
    speed_example(&mut rows[0].model);
    rows[3].withdrawn = true;
    let charter = &mut config.defaults.charters[0];
    charter.rest = true;
    charter.policy.model.effort = Some(b"high".as_slice().into());
    charter.policy.alternatives = Box::new([rows[3].model.clone()]);
    let mut agent = charter.policy.model.clone();
    agent.effort = Some(b"low".as_slice().into());
    agent.speed = Some(tasks::STANDARD_SPEED.into());
    charter.policy.subagents = Some(Box::new([agent, rows[3].model.clone()]));
    let later = charter.policy.later.as_mut().unwrap();
    later.alternatives = Box::new([rows[3].model.clone()]);
    later.subagents = Some(Box::new([rows[3].model.clone()]));

    let named = charters::named(charter, rows, &limits).unwrap();
    assert_eq!(charters::for_room(charter, rows, &limits), named);
    assert!(named.policy.alternatives.is_empty());
    assert_eq!(named.policy.order(true).1, &[]);
    let resolved = charters::resolved(charter, rows, &limits).unwrap();
    assert_eq!(resolved.policy.alternatives, Box::from([rows[1].model.clone(), rows[2].model.clone()]));
    assert_eq!(resolved.policy.order(true).1, [rows[0].model.clone(), rows[2].model.clone()]);
    for value in [named, resolved] {
        let policy = &value.policy;
        assert_eq!(policy.model.effort.as_deref(), Some(b"high".as_slice()));
        assert_eq!(policy.model.speed, rows[0].model.speed);
        let agents = policy.phase_subagents(false).unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].name, policy.model.name);
        assert_eq!(agents[0].effort.as_deref(), Some(b"low".as_slice()));
        assert_eq!(agents[0].speed, None);
        assert_eq!(policy.phase_subagents(true), Some([].as_slice()));
    }
}

#[test]
fn the_first_order_gets_the_rest_before_the_later_order_at_the_byte_bound() {
    let (mut config, mut limits) = phases();
    let rows = &config.defaults.models;
    let charter = &mut config.defaults.charters[0];
    charter.rest = true;
    let mut fit = charters::named(charter, rows, &limits).unwrap();
    fit.policy.alternatives = Box::new([rows[1].model.clone()]);
    limits.run_bytes = u32::try_from(policy_owned_bytes(&fit.policy).unwrap()).unwrap();
    let (resolved, omitted) = charters::resolution(charter, rows, &limits);
    assert_eq!(resolved, Some(fit));
    assert_eq!(omitted, 2, "only the first order's omissions are reported");
}

#[test]
fn a_later_order_without_a_named_model_needs_the_rest() {
    let (mut config, limits) = phases();
    config.defaults.models[1].withdrawn = true;
    let rows = &config.defaults.models;
    assert!(charters::resolved(&config.defaults.charters[0], rows, &limits).is_none());
    let current = Current::new(config.defaults.clone(), &limits, &[]);
    assert_eq!(
        s::check(&current, &config.settings, &config.connectors, &limits),
        Err(Failure { setting: Setting::Charter(1), fault: Fault::Reference, detail: None })
    );
    let charter = &mut config.defaults.charters[0];
    charter.rest = true;
    assert!(charters::named(charter, rows, &limits).is_none());
    let room = charters::for_room(charter, rows, &limits);
    assert_eq!(room.policy.model.name.as_ref(), b"scripted");
    assert!(room.policy.order(true).0.is_hole());
    assert_eq!(room.policy.phase_subagents(true), charter.policy.phase_subagents(false));
    let resolved = charters::resolved(charter, rows, &limits).unwrap();
    assert_eq!(resolved.policy.order(true).0.name.as_ref(), b"scripted");
}

#[test]
fn every_phase_list_uses_its_own_name_and_count_check() {
    let (config, mut limits) = phases();
    limits.settings.alternatives = 1;
    let default = &config.defaults.charters[0];
    let current = Current::new(config.defaults.clone(), &limits, &[]);
    let named = &config.settings.models;
    let mut unknown = named[0].clone();
    unknown.name = b"unknown".as_slice().into();
    let mut speed = named[0].clone();
    speed.speed = Some(b"fast".as_slice().into());
    let cases: [(Box<[Model]>, Option<Fault>); 4] = [
        (Box::new([named[0].clone()]), None),
        (Box::new([named[0].clone(), named[1].clone()]), Some(Fault::Count)),
        (Box::new([unknown]), Some(Fault::Reference)),
        (Box::new([speed]), Some(Fault::Reference)),
    ];
    for (list, fault) in cases {
        let expected = match fault {
            Some(fault) => Err(Failure { setting: Setting::Charter(1), fault, detail: None }),
            None => Ok(()),
        };
        let mut charter = default.clone();
        charter.policy.subagents = Some(list.clone());
        for phase in [false, true] {
            if phase {
                charter = default.clone();
                charter.policy.later.as_mut().unwrap().subagents = Some(list.clone());
            }
            assert_eq!(
                s::check_change(
                    &current,
                    &[charter_item(charter.clone())],
                    &config.settings,
                    &config.connectors,
                    &limits
                ),
                expected
            );
        }
    }
    let mut charter = default.clone();
    let later = charter.policy.later.as_mut().unwrap();
    later.alternatives = Box::new([later.model.clone()]);
    assert_eq!(
        s::check_change(&current, &[charter_item(charter)], &config.settings, &config.connectors, &limits),
        Err(Failure { setting: Setting::Charter(1), fault: Fault::Shape, detail: None })
    );
}

#[test]
fn a_speed_change_to_a_model_only_the_later_order_names_versions_the_charter() {
    let (mut config, limits) = phases();
    speed_example(&mut config.defaults.models[1].model);
    let mut model = config.defaults.models[1].clone();
    let mut current = Current::new(config.defaults, &limits, &[]);
    charters::rebuild(&mut current, &limits);
    let charter = current.resolved_charter(1).unwrap().clone();
    model.model.speed = Some(b"fast".as_slice().into());
    let item = Item { setting: Setting::Model(model.number), edit: Edit::Set(Value::Model(Box::new(model))) };
    let items = charters::version_items(&current, &[item], None, &limits);
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].setting, Setting::Charter(1));
    drop(s::apply(&mut current, &items[..1], 2));
    drop(charters::stamp(&mut current, &items[1..], 2));
    charters::rebuild(&mut current, &limits);
    let (current, origin) = current.lookup(Setting::Charter(1));
    assert_eq!(origin.unwrap().1, 2);
    assert_eq!(current.unwrap().as_charter().unwrap().policy.later.as_ref().unwrap().model.speed, None);
    assert_eq!(charter.policy.order(true).0.speed.as_deref(), Some(b"ultrafast".as_slice()));
}

#[test]
fn fleet_needs_include_a_model_named_only_in_the_later_order() {
    let (mut config, mut limits) = phases();
    limits.fleet.engine_slots = 1;
    let mut bounds = fixtures::bounds();
    let window = bounds.endpoints[0].window + 1;
    // Neither the first order nor its sub-agents need the extra window.
    config.defaults.models[1].model.window = window;
    config.defaults.models[1].model.endpoint = 2;
    config.defaults.charters[0].hosts = fleet::Kinds::Both;
    let needs = fleet_needs::configured(&config, &limits);
    assert_eq!(needs.charters[0].models.len(), 3);
    let version = needs.charters[0].version;
    let mut domain = fixtures::connected_own_worker(&limits);
    let kinds = fleet::Kinds::Both;
    assert!(domain.free_kind(kinds, 1, version).is_some());
    fixtures::restore_needs(&mut domain, &limits, needs.clone());
    assert_eq!(domain.free_kind(kinds, 1, version), None, "no host serves the later order's endpoint");

    bounds.endpoints = Box::new([
        bounds.endpoints[0].clone(),
        jig_domain_link::EndpointBound { endpoint: 2, window: window - 1, output: 1024 },
    ]);
    let Some(fleet::AgentShortfall::Window { charter, model }) =
        fleet::shortfall(&needs, &bounds, fleet::HostKind::Worker)
    else {
        panic!("the later model's endpoint is one short");
    };
    assert_eq!(charter, 1);
    assert_eq!(needs.charters[0].models[skein_lib::usize_of(model)].name.as_ref(), b"later");
    bounds.endpoints[1].window = window;
    assert_eq!(fleet::shortfall(&needs, &bounds, fleet::HostKind::Worker), None);
}

pub(in crate::tests) fn context(task: u64, charter: u32) -> Box<tasks::RunContext> {
    Box::new(tasks::RunContext {
        in_grace: false,
        milestone: 0,
        session_wake: false,
        session_kinds: tasks::Reasons::EMPTY,
        reasons: jig_domain_tasks::Reasons::FIRST,
        ended_by: tasks::EndedBy::Result,
        flags: tasks::Flags::PLAIN,
        added: Box::new([]),
        pending: Box::new([]),
        llm: None,
        effort_names: None,
        payer: tasks::Payer::Party(1),
        task,
        root: task,
        depth: 0,
        goal: None,
        lineage: Box::new([]),
        served_chat: None,
        tracked: None,
        asked_requester: false,
        label: 0,
        closer: None,
        phase: tasks::Phase::Active(tasks::Active::Due),
        revisions: tasks::Revisions { hold: 0, spec: 0, person: 0 },
        placed: None,
        placed_person: None,
        waiting_for_room: None,
        due_reason: tasks::Why::Made,
        phase_since: Wall::EPOCH,
        held_since: None,
        last_activity: Wall::EPOCH,
        created_at: Wall::EPOCH,
        activity: 0,
        procedure_offered: None,
        procedure_pending: false,
        questions: Box::new([]),
        last_message: 0,
        inbox: Box::new([]),
        delegates: Box::new([]),
        ended_delegates: tasks::Endings::ZERO,
        references: Box::new([]),
        started_from: Box::new([]),
        dependencies: Box::new([]),
        saved: Box::new([]),
        previous_attempt: 0,
        ever_turned: false,
        tries: tasks::Tries::NONE,
        invalid_result: None,
        project: 1,
        executor: tasks::Executor::Agent { charter },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"task".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        recipe: None,
        recipes: None,
        work_root: None,
        work_charters: None,
        work_lineage: Box::new([]),
        contract: tasks::Contract::Report { words: 64 },
        requester: tasks::Party::Person(1),
        authority: task_authority(&config(1).seed_projects[0].policy.policy.roles[0].authority),
        handed_down: None,
        numbers: tasks::Numbers { budget: 20, spent: 0, spent_below: 0, reserved: 0 },
        tasks_left: 0,
        subscriptions: Box::new([]),
    })
}

#[test]
fn a_full_store_work_lane_does_not_delay_a_procedure() {
    let (mut core, limits) = core();
    core.lifecycle.set_opened_for_test(true);
    make_task(&mut core, &limits, 1);
    let mut procedure = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
    procedure.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    procedure.llm = None;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([procedure]));
    for n in 0..limits.load_slots {
        fixture_window(&mut core, 100 + u64::from(n), (1, 1));
    }
    assert!(!core.loads.room(&limits));
    core.preparation.remember_due(2, false);
    let out = fire_activation(&mut core, &limits, 2);
    for request in out {
        if let Output::Port(Request::Ask(
            contract::Connector(1),
            contract::Ask::Procedures(contract::procedures::Ask::Start { context, step: 1, .. }),
        )) = request
        {
            assert_eq!(context.task, 2);
            return;
        }
    }
    panic!("ready procedure asks its connector");
}

#[test]
fn take_due_skips_an_unusable_account_and_starts_a_procedure() {
    let (mut core, limits) = core();
    core.lifecycle.set_opened_for_test(true);
    make_task(&mut core, &limits, 1);
    let mut procedure = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
    procedure.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    procedure.llm = None;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([procedure]));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts };
    let mut out = Queue::uncapped();
    accounts::step(&mut core.accounts, &env, accounts::Event::Want, &mut out);
    while out.pop().is_some() {}
    accounts::step(&mut core.accounts, &env, accounts::Event::Limited { account: 1, reset: None }, &mut out);
    core.preparation.remember_due(1, false);
    core.preparation.remember_due(2, false);
    assert!(core.due_ready(core.decision.now(), core.decision.wall()));
    assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).expect("procedure ready").task, 2);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    assert!(core.preparation.due_tasks().contains_key(&1), "the account wait stays due");
}

#[test]
fn startup_needs_own_models_and_preserve_charter_requirements() {
    let mut config = config(1);
    let mut limits = limits();
    limits.tasks.charters = 2;
    limits.run_bytes = 1024;
    let mut alternative = scripted_model();
    alternative.name = b"alternative".as_slice().into();
    alternative.window = 4096;
    alternative.output = 512;
    config.settings.models = Box::new([scripted_model(), alternative.clone()]);
    config.defaults.charters[0].policy.alternatives = Box::new([alternative]);
    let mut engine = config.defaults.charters[0].clone();
    engine.number = 2;
    engine.hosts = fleet::Kinds::Engine;
    engine.policy.modify = false;
    config.defaults.charters = Box::new([config.defaults.charters[0].clone(), engine]);
    charters::assert_catalogue(&config.settings);

    let needs = fleet_needs::configured(&config, &limits);
    assert_eq!(needs.spend, config.defaults.rules.maximum_run_spend);
    assert_eq!(needs.message_bytes, limits.tasks.message_bytes);
    assert_eq!(needs.start_messages, limits.tasks.run_inbox);
    assert_eq!(needs.unacknowledged, config.hub_turns);
    drop(config);

    assert_eq!(needs.charters.len(), 2);
    let worker = &needs.charters[0];
    assert_eq!(worker.version, fleet::Version { charter: 1, revision: 1 });
    assert_eq!(worker.kinds, fleet::Kinds::Workers);
    assert_eq!(worker.turns, 8);
    assert_eq!(worker.time, Duration::from_secs(60));
    assert_eq!(worker.waiting, Duration::from_secs(1));
    assert_eq!(worker.change_reserve, Some(Duration::from_secs(10)));
    assert_eq!(
        worker.models.as_ref(),
        &[
            fleet::ModelNeed { endpoint: 1, name: b"scripted".as_slice().into(), window: 8192, output: 1024 },
            fleet::ModelNeed { endpoint: 1, name: b"alternative".as_slice().into(), window: 4096, output: 512 },
        ]
    );
    let engine = &needs.charters[1];
    assert_eq!(engine.version, fleet::Version { charter: 2, revision: 1 });
    assert_eq!(engine.kinds, fleet::Kinds::Engine);
    assert_eq!(engine.change_reserve, None);
}
