//! Stored settings and policy fits precede linking.
use crate::tests::new_core;
use crate::{
    CoreRecord, HeldLimit, Limits, Restored,
    settings::{Changed, CharterVersion, Fault, Head, Record, Revision, Setting, Value},
    tests::start::{Action, Core, Env, Failure, Key, Phase, Queue, Time, Wall, config, limits, people},
};
use crate::{Output, engine::Request};
use skein_lib::List;

mod agent_run_names;

fn loaded() -> (Core, Env<Limits>) {
    loaded_with_charters(1)
}

fn loaded_with_charters(charters: u32) -> (Core, Env<Limits>) {
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    env.limits.authority.projects = 2;
    env.limits.tasks.charters = charters;
    let mut core = new_core(config(401), &env.limits).expect("configured core");
    {
        let _begin = core.start_begin(false, env.wall);
    }
    let mut header = core.counters.deployment();
    header.commits = 1;
    header.people = 1;
    header.projects = 10;
    assert_eq!(core.restore_core(CoreRecord::Deployment(header), &env.limits), Restored::Deployment { commits: 1 });
    (core, env)
}

fn restore(core: &mut Core, env: &Env<Limits>, row: Record) -> Restored {
    core.restore_core(CoreRecord::Settings(row), &env.limits)
}

fn head(number: u32) -> Record {
    Record::Revision {
        history: false,
        revision: Revision {
            head: Head {
                number,
                against: number.saturating_sub(1),
                at: Wall::EPOCH,
                by: crate::settings::Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
            applications: Box::default(),
        },
    }
}

fn settings_rows(core: &Core) -> List<Record> {
    let mut rows = List::with_capacity(core.settings.current().defaults.len().checked_add(3).expect("settings rows"));
    for (&setting, default) in &core.settings.current().defaults {
        rows.push(Record::Default { setting, default: default.clone() }).expect("stored defaults");
    }
    rows.push(head(1)).expect("stored head");
    rows.push(Record::Extent { oldest: 0, keys: 1 }).expect("stored extent");
    rows
}

fn policy() -> people::PolicyValue {
    crate::admission::policy::snapshot(&config(401).seed_projects[0].policy.policy, &[], &[]).expect("stored policy")
}

#[test]
fn stored_policy_names_and_project_counters_are_writers_rules() {
    for (project, name) in [(0, "Zero"), (1, ""), (11, "Project")] {
        let (mut started, env) = loaded();
        assert!(started.restore_policy(&env.limits, project, name.into(), policy()));
        assert_eq!(started.project_name(project).expect("stored name"), name);
        assert!(started.authority.policy(project).is_some());
        assert_eq!(started.start_failure(), None);
    }
    {
        let (mut core, env) = loaded();
        assert!(core.restore_policy(&env.limits, 1, "Same".into(), policy()));
        assert!(core.restore_policy(&env.limits, 2, "Same".into(), policy()));
        {
            assert_eq!(core.project_name(1), core.project_name(2));
        }
    }
}

#[test]
fn stored_policy_byte_and_template_bounds_refuse_without_failing_the_restart_script() {
    // A project's stored policy past the byte bound or the template bound refuses its project; at the byte
    // bound it is admitted.
    for (templates, over) in [(false, true), (true, true), (false, false)] {
        let (mut core, mut env) = loaded();
        let mut value = policy();
        if templates {
            env.limits.templates = 0;
            value.templates = Box::new([people::TemplateOverride {
                template: 1,
                executor: None,
                priority: None,
                budget: None,
                deadline: None,
            }]);
        } else {
            let bytes = people::policy_bytes(&value).expect("policy bytes");
            env.limits.policy_bytes = if over { bytes - 1 } else { bytes };
        }
        assert_eq!(core.restore_policy(&env.limits, 1, "Project".into(), value), !over);
        if !over {
            assert_eq!(core.start_failure(), None);
            continue;
        }
        assert_eq!(core.start_failure(), Some(Failure::ProjectPolicy { project: 1 }));
        assert_eq!(core.start_failure(), Some(Failure::ProjectPolicy { project: 1 }));
        let Action::Refused(failure) = core.start_done(&env, Phase::LoadCore, &mut Queue::uncapped()) else {
            panic!("policy fit refused")
        };
        assert_eq!(failure, Failure::ProjectPolicy { project: 1 });
    }
}

#[test]
fn every_policy_table_reports_the_stored_key_at_capacity() {
    enum Table {
        Projects,
        Names,
        Permissions,
        Templates,
    }
    for table in [Table::Projects, Table::Names, Table::Permissions, Table::Templates] {
        let (mut core, env) = loaded();
        let bounds = match table {
            Table::Projects => [Some(0), None, None, None],
            Table::Names => [None, Some(0), None, None],
            Table::Permissions => [None, None, Some(0), None],
            Table::Templates => [None, None, None, Some(0)],
        };
        core.projects.reset_fixture_tables(bounds);
        assert!(!core.restore_policy(&env.limits, 7, "Project".into(), policy()));
        assert_eq!(
            core.start_failure(),
            Some(Failure::LiveSet {
                set: crate::start::LiveSet::Projects,
                key: Key::People(people::Key::Policy(7)),
                held: 1,
                limit: 0,
            })
        );
    }
}

#[test]
fn settings_finish_drops_cross_record_revision_rules() {
    enum Rule {
        DefaultAhead,
        ChangeAhead,
        Version(u32),
        ExtentAtHead,
    }
    for rule in [Rule::DefaultAhead, Rule::ChangeAhead, Rule::Version(2), Rule::Version(1), Rule::ExtentAtHead] {
        {
            let (mut core, env) = loaded();
            let mut rows = settings_rows(&core);
            match rule {
                Rule::DefaultAhead => {
                    let Record::Default { default, .. } = rows.get_mut(0).expect("default row") else {
                        panic!("default")
                    };
                    default.revision = 2;
                }
                Rule::ChangeAhead => rows
                    .push(Record::Changed {
                        setting: Setting::Charter(1),
                        changed: Changed {
                            revision: 2,
                            value: Some(Value::Charter(Box::new(core.charter(1).expect("charter").clone()))),
                        },
                    })
                    .expect("one stored change"),
                Rule::Version(revision) => rows
                    .push(Record::Charter {
                        charter: 1,
                        revision,
                        value: CharterVersion {
                            named: None,
                            overlay: None,
                            charter: Some(Box::new(core.charter(1).expect("charter").clone())),
                        },
                    })
                    .expect("one stored version"),
                Rule::ExtentAtHead => {
                    let row = rows.get_mut(rows.len() - 1).expect("extent");
                    *row = Record::Extent { oldest: 1, keys: 1 };
                }
            }
            for row in rows.into_boxed() {
                assert_eq!(restore(&mut core, &env, row), Restored::Live);
            }
            {
                super::step_phase(core.start_done(&env, Phase::LoadCore, &mut Queue::uncapped()), Phase::LoadInbox);
                assert_eq!(core.start_failure(), None);
            }
        }
    }
}

fn kept_rows(core: &Core) -> [(Setting, Value); 4] {
    let charter = |number| {
        let mut value = core.charter(1).expect("stock charter").clone();
        value.number = number;
        Value::Charter(Box::new(value))
    };
    let template = |number, executor| {
        Value::Template(Box::new(crate::Template {
            cadence: None,
            name: None,
            resources: Box::new([]),
            number,
            shown: b"kept".as_slice().into(),
            executor: people::TemplateExecutor::Charter(executor),
            contract: jig_domain_tasks::Contract::Report { words: 1 },
            shallower: 0,
            budget: people::TemplateBudget::Given,
            deadline: people::TemplateDeadline::None,
            tracked: None,
            flags: jig_domain_tasks::Flags::PLAIN,
            label: 0,
            grace: None,
            llm: None,
        }))
    };
    [
        (Setting::Charter(17), charter(17)),
        (Setting::Charter(19), charter(19)),
        (Setting::Template(9), template(9, 19)),
        (Setting::Template(16), template(16, 17)),
    ]
}

#[test]
fn stored_stock_number_settings_start_with_their_references() {
    let (mut core, env) = loaded_with_charters(3);
    for row in settings_rows(&core).into_boxed() {
        assert_eq!(restore(&mut core, &env, row), Restored::Live);
    }
    for (setting, value) in kept_rows(&core) {
        assert!(core.settings.current().default_value(setting).is_none());
        assert_eq!(
            restore(&mut core, &env, Record::Changed { setting, changed: Changed { value: Some(value), revision: 1 } }),
            Restored::Live
        );
    }
    let mut out = Queue::uncapped();
    let action = core.start_done(&env, Phase::LoadCore, &mut out);
    if let Action::Refused(failure) = action {
        panic!("kept settings refused: {failure:?}");
    }
    assert_eq!(core.start_failure(), None);
    assert_eq!(
        core.settings_kept().as_ref(),
        &[Setting::Charter(17), Setting::Charter(19), Setting::Template(9), Setting::Template(16)]
    );
    for (setting, value) in kept_rows(&core) {
        assert_eq!(core.settings.current().value(setting), Some(&value));
    }
    assert!(core.charter(17).is_some());
    assert!(core.charter(19).is_some());
    for request in &out {
        if let Output::Port(Request::Write(write)) = request {
            panic!("settings start writes nothing: {write:?}");
        }
    }
}

#[test]
fn stored_numbers_are_collected_before_the_whole_check() {
    let (mut core, env) = loaded();
    let rows = settings_rows(&core);
    for row in rows.into_boxed() {
        assert_eq!(restore(&mut core, &env, row), Restored::Live);
    }
    let mut charter = core.charter(1).unwrap().clone();
    charter.number = 70;
    let template = crate::Template {
        cadence: None,
        name: None,
        resources: Box::new([]),
        number: 65,
        shown: b"old".as_slice().into(),
        executor: people::TemplateExecutor::Charter(31),
        contract: jig_domain_tasks::Contract::Report { words: 1 },
        shallower: 0,
        budget: people::TemplateBudget::Given,
        deadline: people::TemplateDeadline::None,
        tracked: None,
        flags: jig_domain_tasks::Flags::PLAIN,
        label: 0,
        grace: None,
        llm: None,
    };
    for (setting, value) in [
        (Setting::Charter(70), Value::Charter(Box::new(charter))),
        (Setting::Template(65), Value::Template(Box::new(template))),
    ] {
        assert_eq!(
            restore(&mut core, &env, Record::Changed { setting, changed: Changed { value: Some(value), revision: 1 } }),
            Restored::Live
        );
    }
    let expected = Failure::Numbers {
        settings: Box::new([
            crate::start::Numbered { setting: Setting::Charter(70), changed: true },
            crate::start::Numbered { setting: Setting::Template(65), changed: true },
        ]),
    };
    let mut out = Queue::uncapped();
    let Action::Refused(found) = core.start_done(&env, Phase::LoadCore, &mut out) else { panic!("numbers refused") };
    assert_eq!(found, expected);
    assert_eq!(core.start_failure(), Some(expected));
    assert!(out.is_empty());
}

#[test]
fn a_new_default_cannot_take_a_stored_own_charters_number() {
    for stored_default in [false, true] {
        let (mut core, env) = loaded_with_charters(2);
        let (setting, value) = kept_rows(&core).into_iter().next().expect("kept charter");
        let rows = settings_rows(&core);
        if stored_default {
            core.settings
                .current_mut()
                .defaults
                .insert(setting, crate::settings::Default { value: value.clone(), revision: 1 })
                .unwrap();
        }
        let rows = if stored_default { settings_rows(&core) } else { rows };
        for row in rows.into_boxed() {
            assert_eq!(restore(&mut core, &env, row), Restored::Live);
        }
        assert_eq!(
            restore(
                &mut core,
                &env,
                Record::Changed { setting, changed: Changed { value: Some(value.clone()), revision: 1 } }
            ),
            Restored::Live
        );
        // The given stock brings 17; only an already stored default makes it ordinary.
        core.settings.current_mut().defaults.insert(setting, crate::settings::Default { value, revision: 1 }).unwrap();
        let mut out = Queue::uncapped();
        let action = core.start_done(&env, Phase::LoadCore, &mut out);
        if stored_default {
            if let Action::Refused(failure) = action {
                panic!("ordinary change refused: {failure:?}");
            }
            assert_eq!(core.start_failure(), None);
            assert!(core.settings_kept().is_empty());
        } else {
            let expected = Failure::Taken { settings: Box::new([Setting::Charter(17)]) };
            let Action::Refused(found) = action else { panic!("new default takes the kept number: {action:?}") };
            assert_eq!(found, expected);
            assert_eq!(core.start_failure(), Some(expected));
            assert!(out.is_empty());
        }
    }
}

#[test]
fn default_numbers_are_collected_at_first_and_restored_starts() {
    for restored in [false, true] {
        let (mut core, env) = loaded();
        let mut charter = core.charter(1).unwrap().clone();
        charter.number = 40;
        core.settings.current_mut().defaults.remove(&Setting::Charter(1));
        core.settings
            .current_mut()
            .defaults
            .insert(
                Setting::Charter(40),
                crate::settings::Default { value: Value::Charter(Box::new(charter)), revision: 1 },
            )
            .unwrap();
        if restored {
            for row in settings_rows(&core).into_boxed() {
                assert_eq!(restore(&mut core, &env, row), Restored::Live);
            }
        }
        let mut out = Queue::uncapped();
        if restored {
            let Action::Refused(found) = core.start_done(&env, Phase::LoadCore, &mut out) else {
                panic!("default number refused")
            };
            assert_eq!(
                found,
                Failure::Numbers {
                    settings: Box::new([crate::start::Numbered { setting: Setting::Charter(40), changed: false }])
                }
            );
        } else {
            assert!(!crate::settings::restart::first_start(&mut core, &env, &mut out));
        }
        assert_eq!(
            core.start_failure(),
            Some(Failure::Numbers {
                settings: Box::new([crate::start::Numbered { setting: Setting::Charter(40), changed: false }])
            })
        );
        assert!(out.is_empty());
    }
}

#[test]
fn whole_settings_fit_is_checked_by_load_core() {
    // A stored change that no longer fits the configuration refuses the start at `LoadCore`, naming its
    // setting and fault, and saying it was a change.
    for grace in [false, true] {
        let fault = if grace { Fault::Grace } else { Fault::Reference };
        let (mut core, mut env) = loaded();
        let mut rows = settings_rows(&core);
        let changed = if grace {
            // The release lowers the grace a template may hold below the stored template's.
            let template = crate::Template {
                cadence: None,
                name: None,
                resources: Box::new([]),
                number: 1,
                shown: Box::from(b"chat".as_slice()),
                executor: people::TemplateExecutor::Charter(1),
                contract: jig_domain_tasks::Contract::Report { words: 1 },
                shallower: 0,
                budget: people::TemplateBudget::Given,
                deadline: people::TemplateDeadline::None,
                tracked: None,
                flags: jig_domain_tasks::Flags::PLAIN,
                label: 0,
                grace: Some(skein_lib::Duration::from_secs(4)),
                llm: None,
            };
            env.limits.tasks.grace = skein_lib::Duration::from_secs(3);
            (Setting::Template(template.number), Value::Template(Box::new(template)))
        } else {
            let mut charter = core.charter(1).expect("charter").clone();
            charter.policy.model.name = Box::from(b"unconfigured".as_slice());
            (Setting::Charter(1), Value::Charter(Box::new(charter)))
        };
        let (setting, value) = changed;
        rows.push(Record::Changed { setting, changed: Changed { revision: 1, value: Some(value) } })
            .expect("one stored change");
        for row in rows.into_boxed() {
            assert_eq!(restore(&mut core, &env, row), Restored::Live, "{fault:?}");
        }
        let expected =
            Failure::Settings { failure: crate::settings::Failure { setting, fault, detail: None }, changed: true };
        let mut out = Queue::uncapped();
        let Action::Refused(found) = core.start_done(&env, Phase::LoadCore, &mut out) else {
            panic!("settings fit refused: {fault:?}")
        };
        assert_eq!(found, expected);
        assert_eq!(core.start_phase(), Some(Phase::LoadCore));
        assert!(out.is_empty());
    }
}

#[test]
fn stored_agent_needs_refuse_before_the_fleet_and_fit_at_the_bound() {
    use crate::settings::fleet_needs;
    use jig_domain_fleet as fleet;
    fn configured() -> crate::Config {
        let mut value = config(401);
        let mut models = List::with_capacity(64);
        for number in 1_u64..=64 {
            let mut model = value.settings.models[0].clone();
            let digits = skein_lib::Decimal::of(number);
            let mut name = skein_lib::Writer::new(128);
            name.put([b'm'; 128].get(digits.as_bytes().len()..).unwrap()).unwrap();
            name.put(digits.as_bytes()).unwrap();
            model.name = name.finish();
            models.push(model).unwrap();
        }
        value.settings.models = models.into_boxed();
        let catalogue = crate::settings::catalogue::defaults(&value.settings);
        let mut stock = List::with_capacity(32);
        for row in &catalogue {
            if row.number <= 32 {
                stock.push(row.clone()).unwrap();
            }
        }
        value.defaults.models = stock.into_boxed();
        value.defaults.charters[0].policy.model = value.settings.models[0].clone();
        let first = value.defaults.charters[0].clone();
        let mut charters = List::with_capacity(32);
        for number in 1..=32 {
            charters.push(crate::Charter { number, ..first.clone() }).unwrap();
        }
        value.defaults.charters = charters.into_boxed();
        value
    }
    let mut limits = limits();
    limits.tasks.charters = 32;
    limits.settings.versions = 1;
    limits.settings.alternatives = 63;
    limits.run_bytes = 65_536;
    let writer = new_core(configured(), &limits).unwrap();
    let mut rows = List::with_capacity(160);
    for row in settings_rows(&writer).into_boxed() {
        rows.push(row).unwrap();
    }
    let all = configured();
    for model in crate::settings::catalogue::defaults(&all.settings) {
        if model.number > 32 {
            rows.push(Record::Changed {
                setting: Setting::Model(model.number),
                changed: Changed { revision: 1, value: Some(Value::Model(Box::new(model))) },
            })
            .unwrap();
        }
    }
    for number in 1..=32 {
        let mut charter = all.defaults.charters[0].clone();
        charter.number = number;
        charter.rest = true;
        rows.push(Record::Changed {
            setting: Setting::Charter(number),
            changed: Changed { revision: 1, value: Some(Value::Charter(Box::new(charter.clone()))) },
        })
        .unwrap();
    }
    let mut measured = new_core(configured(), &limits).unwrap();
    for row in &rows {
        if let Record::Changed { setting, changed } = row {
            measured.settings.current_mut().changes.insert(*setting, changed.clone()).unwrap();
        }
    }
    crate::settings::charters::rebuild(measured.settings.current_mut(), &limits);
    let needs = fleet_needs::current(&measured, &limits);
    limits.fleet.needs_bytes = 0;
    let past = fleet::needs_fit(&limits.fleet, limits.settings.versions, &needs).unwrap_err();
    for budget in [past.held - past.limit - 1, past.held - past.limit] {
        limits.fleet.needs_bytes = budget;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut core = new_core(configured(), &limits).unwrap();
        let _begin = core.start_begin(false, env.wall);
        let mut header = core.counters.deployment();
        header.commits = 1;
        assert_eq!(core.restore_core(CoreRecord::Deployment(header), &limits), Restored::Deployment { commits: 1 });
        let mut bounds = crate::tests::fixtures::bounds();
        bounds.endpoints[0].window = 0;
        let mut fleet_out = Queue::uncapped();
        fleet::step(
            &mut core.fleet,
            &Env { now: env.now, wall: env.wall, limits: limits.fleet },
            fleet::Event::Hello {
                worker: 0,
                channel: skein_lib::Token::new(77),
                hello: jig_domain_link::Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds,
                    slots: 1,
                    stop_bound: skein_lib::Duration::ZERO,
                    workstreams: Box::default(),
                    hosting: Box::default(),
                },
            },
            &mut fleet_out,
        );
        assert!(fleet_out.is_empty());
        for row in &rows {
            assert_eq!(restore(&mut core, &env, row.clone()), Restored::Live, "failure {:?}", core.start_failure());
        }
        let action = core.start_done(&env, Phase::LoadCore, &mut Queue::uncapped());
        if budget == past.held - past.limit {
            super::step_phase(action, Phase::LoadInbox);
            assert_eq!(core.start_failure(), None);
            assert_eq!(core.fleet.hello_refusals().len(), 1, "fitting needs release the held hello");
        } else {
            let expected = Failure::NeedsPastLimit { held: past.held, limit: past.held - 1 };
            let Action::Refused(found) = action else { panic!("needs fit refused") };
            assert_eq!(found, expected);
            assert_eq!(core.start_failure(), Some(expected));
            assert!(core.fleet.hello_refusals().is_empty(), "refused needs never reach the fleet");
        }
    }
}

#[test]
fn held_rows_past_each_limit_keep_their_refusal_detail() {
    for versions in [false, true] {
        let (mut core, mut env) = loaded();
        let (row, which) = if versions {
            env.limits.settings.versions = 0;
            (
                Record::Charter {
                    charter: 7,
                    revision: 2,
                    value: CharterVersion { named: None, overlay: None, charter: None },
                },
                HeldLimit::Versions,
            )
        } else {
            env.limits.settings.revisions = 0;
            assert_eq!(restore(&mut core, &env, head(1)), Restored::Live);
            (head(2), HeldLimit::Revisions)
        };
        assert_eq!(restore(&mut core, &env, row), Restored::Rejected);
        assert_eq!(core.start_failure(), Some(Failure::HeldPastLimit { which, held: 1, limit: 0 }));
    }
}

#[test]
fn small_allows_a_release_changing_every_charter_with_a_held_revision() {
    use crate::settings::Decider;
    // The baseline deployment keeps revision 1 and nine charter defaults.
    // Its release needs 1 * 9 older versions besides the new defaults.
    let mut limits = limits();
    // Retention figures from jig-protocol-config/src/profile/small.rs. Keeping
    // them here avoids a dev-dependency cycle through configuration's core tests.
    limits.settings = crate::settings::Limits {
        revisions: 4,
        versions: 16,
        history: 64,
        proposals: 4,
        alternatives: 63,
        permissions: 32,
    };
    limits.tasks.charters = 9;
    let mut configured = config(401);
    let mut charters = List::with_capacity(limits.tasks.charters);
    for number in 1..=limits.tasks.charters {
        let mut charter = configured.defaults.charters[0].clone();
        charter.number = number;
        charters.push(charter).unwrap();
    }
    configured.defaults.charters = charters.into_boxed();
    let mut stored_configuration = config(401);
    stored_configuration.defaults.charters = configured.defaults.charters.clone();
    let stored = new_core(stored_configuration, &limits).expect("stored defaults");
    let rows = settings_rows(&stored);
    for charter in &mut configured.defaults.charters {
        charter.policy.instructions = b"Released instructions".as_slice().into();
    }
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = new_core(configured, &limits).expect("release defaults");
    let _begin = core.start_begin(false, env.wall);
    for row in rows.into_boxed() {
        assert_eq!(restore(&mut core, &env, row), Restored::Live);
    }
    assert!(core.settings_restored(&env));
    let (mut source, source_limits) = crate::tests::tree_core();
    crate::tests::make_task(&mut source, &source_limits, 1);
    let task = source.tasks.task(1).unwrap().clone();
    assert_eq!(task.settings.task, 1);
    assert_eq!(
        core.restore(&env, crate::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(task)))),
        crate::Restore::Kept
    );
    assert_eq!(core.tasks.holders(1), 1);
    let out = core.commit_restored_settings(&env, crate::settings::writes_bound(&limits).unwrap());
    assert_eq!(core.start_failure(), None);
    assert_eq!(core.settings.current().head.by, Decider::Release);
    assert_eq!(core.settings.current().newest(), 2);
    assert!(core.held(1));
    let mut kept = 0_u32;
    for request in &out {
        if let Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(CoreRecord::Settings(
            Record::Charter { revision: 1, .. },
        ))))) = request
        {
            kept += 1;
        }
    }
    assert_eq!(kept, 9);
    for number in 1..=limits.tasks.charters {
        assert_eq!(core.charter_at(number, 1), stored.charter(number));
        assert_eq!(core.charter(number).unwrap().policy.instructions.as_ref(), b"Released instructions");
    }
}

#[test]
fn stored_policies_fill_the_project_table_and_name_the_first_overflow() {
    let (mut core, env) = loaded();
    let limit = env.limits.authority.projects;
    for project in 1..=limit {
        assert!(core.restore_policy(&env.limits, project, "Same".into(), policy()));
    }
    let project = limit + 1;
    assert!(!core.restore_policy(&env.limits, project, "Same".into(), policy()));
    assert_eq!(
        core.start_failure(),
        Some(Failure::LiveSet {
            set: crate::start::LiveSet::Projects,
            key: Key::People(people::Key::Policy(project)),
            held: u64::from(project),
            limit: u64::from(limit),
        })
    );
}

#[test]
fn authority_child_policy_bounds_refuse_at_the_row_entrance() {
    let (mut core, env) = loaded();
    let mut value = policy();
    let role = value.roles.first().expect("stored role").clone();
    value.roles = Box::new([role.clone(), role]);
    assert!(!core.restore_policy(&env.limits, 7, "Project".into(), value));
    assert_eq!(core.start_failure(), Some(Failure::ProjectPolicy { project: 7 }));
}

#[test]
fn setting_values_keep_their_byte_bound_at_the_row_entrance() {
    let (mut core, mut env) = loaded();
    let charter = core.charter(1).expect("charter").clone();
    let bytes = crate::limits::policy_owned_bytes(&charter.policy).expect("charter bytes");
    env.limits.run_bytes = u32::try_from(bytes).expect("small charter");
    let record = Record::Changed {
        setting: Setting::Charter(1),
        changed: Changed { revision: 1, value: Some(Value::Charter(Box::new(charter))) },
    };
    assert_eq!(restore(&mut core, &env, record.clone()), Restored::Live);
    let (mut core, _) = loaded();
    env.limits.run_bytes -= 1;
    assert_eq!(restore(&mut core, &env, record), Restored::Rejected);
    assert_eq!(
        core.start_failure(),
        Some(Failure::Settings {
            failure: crate::settings::Failure {
                setting: Setting::Charter(1),
                fault: Fault::Shape,
                detail: Some(people::SettingDetail {
                    member: people::SettingMember::StoredPolicy,
                    document: 0,
                    segment: 0,
                    rule: people::SettingRule::Maximum,
                    supplied: u32::try_from(bytes).expect("small charter"),
                    bound: env.limits.run_bytes,
                }),
            },
            changed: true,
        })
    );
}

#[test]
fn a_stored_head_does_not_rejudge_revision_order() {
    let Record::Revision { mut revision, history } = head(1) else { panic!("stored head") };
    revision.head.against = revision.head.number;
    {
        let (mut core, env) = loaded();
        assert_eq!(restore(&mut core, &env, Record::Revision { history, revision: revision.clone() }), {
            Restored::Live
        });
    }
}

#[test]
fn restored_refusals_keep_the_first_cause_across_families() {
    let (mut core, mut env) = loaded();
    env.limits.settings.versions = 0;
    let row = Record::Charter {
        charter: 7,
        revision: 2,
        value: CharterVersion { named: None, overlay: None, charter: None },
    };
    assert_eq!(restore(&mut core, &env, row), Restored::Rejected);
    env.limits.policy_bytes = 0;
    assert!(!core.restore_policy(&env.limits, 1, "Project".into(), policy()));
    assert_eq!(core.start_failure(), Some(Failure::HeldPastLimit { which: HeldLimit::Versions, held: 1, limit: 0 }));
    assert_eq!(core.start_failure(), Some(Failure::HeldPastLimit { which: HeldLimit::Versions, held: 1, limit: 0 }));
}

#[test]
fn an_empty_settings_range_keeps_the_supplied_defaults() {
    let (mut core, env) = loaded();
    let before = core.settings.current().rules().clone();
    super::through_link(&mut core, &env, &mut Queue::uncapped());
    assert_eq!(core.settings.current().rules(), &before);
    assert_eq!(core.start_failure(), None);
}

#[test]
fn an_overlay_is_checked_whole_over_the_new_default_before_start() {
    use crate::settings::{Default, Overlay};
    let (mut core, env) = loaded();
    let rows = settings_rows(&core);
    let mut default = core.settings.current().charter(1).unwrap().clone();
    default.policy.instructions = Box::new([]);
    let room = u64::from(env.limits.run_bytes) - crate::policy_owned_bytes(&default.policy).unwrap();
    default.policy.instructions = skein_lib::bytes::zeroed(usize::try_from(room).unwrap());
    core.settings
        .current_mut()
        .defaults
        .insert(Setting::Charter(1), Default { value: Value::Charter(Box::new(default)), revision: 1 })
        .unwrap();
    for row in rows.into_boxed() {
        assert_ne!(restore(&mut core, &env, row), Restored::Rejected);
    }
    assert!(core.restore_setting(
        Record::Changed {
            setting: Setting::Charter(1),
            changed: Changed {
                revision: 1,
                value: Some(Value::Overlay(Box::new(Overlay {
                    instructions: b"B".as_slice().into(),
                    ..Overlay::empty()
                })))
            },
        },
        &env.limits
    ));
    assert!(!core.settings_restored(&env));
    let Some(Failure::Settings { failure, changed }) = core.start_failure() else { panic!("named settings failure") };
    assert_eq!(failure.setting, Setting::Charter(1));
    assert_eq!(failure.fault, Fault::Shape);
    assert!(changed);
}

#[test]
fn duplicate_default_setting_names_refuse_start_as_shape() {
    for restoring in [false, true] {
        let (mut core, env) = loaded_with_charters(2);
        let rows = settings_rows(&core);
        let mut charter = core.charter(1).unwrap().clone();
        charter.name = Some(Box::from(b"same".as_slice()));
        core.settings.current_mut().defaults.get_mut(&Setting::Charter(1)).unwrap().value =
            Value::Charter(Box::new(charter.clone()));
        charter.number = 2;
        core.settings
            .current_mut()
            .defaults
            .insert(
                Setting::Charter(2),
                crate::settings::Default { value: Value::Charter(Box::new(charter)), revision: 1 },
            )
            .unwrap();
        let mut out = Queue::uncapped();
        if restoring {
            for row in rows.into_boxed() {
                assert_eq!(restore(&mut core, &env, row), Restored::Live);
            }
            let Action::Refused(_) = core.start_done(&env, Phase::LoadCore, &mut out) else {
                panic!("duplicate defaults refused");
            };
        } else {
            assert!(!crate::settings::restart::first_start(&mut core, &env, &mut out));
        }
        assert_eq!(
            core.start_failure(),
            Some(Failure::Settings {
                failure: crate::settings::Failure { setting: Setting::Charter(2), fault: Fault::Shape, detail: None },
                changed: false,
            })
        );
    }
}

#[test]
fn a_release_offers_a_colliding_stored_charter_without_its_name() {
    let (mut core, env) = loaded_with_charters(2);
    let mut rows = settings_rows(&core);
    let mut own = core.charter(1).unwrap().clone();
    own.number = 33;
    own.name = Some(Box::from(b"x".as_slice()));
    rows.push(Record::Changed {
        setting: Setting::Charter(33),
        changed: Changed { revision: 1, value: Some(Value::Charter(Box::new(own))) },
    })
    .unwrap();
    core.settings.current_mut().defaults.get_mut(&Setting::Charter(1)).unwrap().value.set_name(Some(b"x"));
    for row in rows.into_boxed() {
        assert_eq!(restore(&mut core, &env, row), Restored::Live);
    }
    let mut out = Queue::uncapped();
    let action = core.start_done(&env, Phase::LoadCore, &mut out);
    if let Action::Refused(failure) = action {
        panic!("settings start refused: {failure:?}");
    }
    drop(core.commit_restored_settings(&env, crate::settings::writes_bound(&env.limits).unwrap()));
    assert_eq!(core.start_failure(), None);
    assert_eq!(core.charter(33).unwrap().name, None);
    assert_eq!(core.charter_named(b"x"), Some(1));
    assert_eq!(core.settings_unnamed(), &[Setting::Charter(33)]);
}

#[test]
fn charter_named_reads_the_stock_name_over_a_stored_change_and_follows_own_renames() {
    use crate::settings::{Edit, Item};
    let (mut core, env) = loaded_with_charters(2);
    let rows = settings_rows(&core);
    let mut stock_change = core.charter(1).unwrap().clone();
    stock_change.policy.instructions = Box::from(b"changed stock".as_slice());
    let mut own = core.charter(1).unwrap().clone();
    own.number = 33;
    own.name = Some(Box::from(b"old".as_slice()));
    core.settings.current_mut().defaults.get_mut(&Setting::Charter(1)).unwrap().value.set_name(Some(b"chat"));
    for row in rows.into_boxed() {
        assert_eq!(restore(&mut core, &env, row), Restored::Live);
    }
    for charter in [stock_change, own.clone()] {
        let row = Record::Changed {
            setting: Setting::Charter(charter.number),
            changed: Changed { revision: 1, value: Some(Value::Charter(Box::new(charter))) },
        };
        assert_eq!(restore(&mut core, &env, row), Restored::Live);
    }
    let mut out = Queue::uncapped();
    let action = core.start_done(&env, Phase::LoadCore, &mut out);
    if let Action::Refused(failure) = action {
        panic!("settings start refused: {failure:?}");
    }
    drop(core.commit_restored_settings(&env, crate::settings::writes_bound(&env.limits).unwrap()));
    assert_eq!(core.start_failure(), None);
    assert_eq!(core.charter(1).unwrap().policy.instructions.as_ref(), b"changed stock");
    assert_eq!(core.charter_named(b"chat"), Some(1));
    assert_eq!(core.charter_named(b"old"), Some(33));
    assert_eq!(core.charter_named(b"missing"), None);
    own.name = Some(Box::from(b"new".as_slice()));
    let rename = [Item { setting: Setting::Charter(33), edit: Edit::Set(Value::Charter(Box::new(own))) }];
    crate::settings::check_change(
        core.settings.current(),
        &rename,
        core.settings.configured(),
        core.config.connectors(),
        &env.limits,
    )
    .unwrap();
    drop(crate::settings::apply(core.settings.current_mut(), &rename, 2));
    crate::settings::charters::rebuild(core.settings.current_mut(), &env.limits);
    assert_eq!(core.charter_named(b"new"), Some(33));
    assert_eq!(core.charter_named(b"old"), None);
}
