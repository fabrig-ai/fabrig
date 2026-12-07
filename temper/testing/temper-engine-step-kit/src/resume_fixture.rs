//! Unit configuration uses the engine world's tiny limits and charter, with no templates.
//! The engine starts over a typed store; the empty retention pass settles before runtime measurements.
#[macro_export]
macro_rules! resume_fixture {
    ($root:path) => {
        pub(crate) mod resume_fixture {
            use jig_domain_core::engine::store as engine_store;
            use skein_lib::{Env, List, Queue, Time, Wall};
            use temper_engine_domain_forge as forge;
            use $root as engine;

            pub use super::step_start_fixture::{StartStore, Until, config, config_with_project_room, limits};
            pub use $crate::start::charter;

            // A bounded empty retention pass.
            const RETENTION_PASSES: u32 = 20;

            pub fn root() -> (engine::Domain, Env<engine::Limits>) {
                let (mut root, env) = root_with_config(config(7));
                settle_runtime(&mut root, &env);
                (root, env)
            }

            pub(super) fn settle_runtime(root: &mut engine::Domain, env: &Env<engine::Limits>) {
                // Settle the startup placement probe before tests measure empty runtime resumes.
                let mut out = Queue::uncapped();
                jig_domain_core::engine::fire(
                    &mut root.engine,
                    &engine::limits::environment_core(env),
                    jig_domain_core::Timer::Advance,
                    &mut out,
                );
                assert!(out.is_empty(), "the fixture restores no claims or workers");
                settle_retention(root, env);
            }

            fn settle_retention(root: &mut engine::Domain, env: &Env<engine::Limits>) {
                use core::engine::{self as api, Peer};
                use jig_domain_core as core;
                let env = engine::limits::environment_core(env);
                let mut requests = Queue::uncapped();
                api::fire(&mut root.engine, &env, core::Timer::Retention, &mut requests);
                for _ in 0..RETENTION_PASSES {
                    let Some(output) = requests.pop() else { break };
                    let jig_domain_core::Request::Held(Peer::Store(engine_store::Out::Load {
                        load,
                        range: engine_store::Range::Read(range),
                    })) = output
                    else {
                        panic!("retention loads its due range")
                    };
                    let core::reads::Scope::Retention { .. } = range.scope else {
                        panic!("the fixture has no retention owner")
                    };
                    assert!(requests.is_empty(), "one internal read at a time");
                    api::step(
                        &mut root.engine,
                        &env,
                        jig_domain_core::Event::Store(engine_store::In::Loaded {
                            load,
                            result: engine_store::Answer::Rows(engine_store::Rows::Read {
                                rows: Box::new([]),
                                next: None,
                            }),
                        }),
                        &mut requests,
                    );
                    api::reclaim(&mut root.engine);
                }
                assert!(requests.is_empty(), "empty-store retention completed without a write");
            }
            pub fn root_with_config(config: engine::Config) -> (engine::Domain, Env<engine::Limits>) {
                root_with_config_and_limits(config, &limits())
            }

            pub fn root_with_config_and_limits(
                config: engine::Config,
                limits: &engine::Limits,
            ) -> (engine::Domain, Env<engine::Limits>) {
                root_with_records(config, limits, &[])
            }

            /// Open the engine over stored rows. The forge remains a fixture peer: tests
            /// can restore it and control its fresh reads independently of engine startup.
            pub fn root_with_records(
                config: engine::Config,
                limits: &engine::Limits,
                records: &[engine::Record],
            ) -> (engine::Domain, Env<engine::Limits>) {
                let (mut root, env, commits, notices) = start_core_with_records(config, limits, records);
                root.start_wall = Some(env.wall);
                restore_forge(&mut root, &env, records, notices);
                // Startup uses a separate fixture store. Only restored numbering
                // carries over to the runtime journal these tests measure.
                root.journal = engine::Journal::uncapped(1, commits);
                root.sent_commit = commits;
                root.durable_commit = commits;
                root.core_header_loaded = true;
                root.settings_head = jig_domain_core::test_access::core(&root.engine).settings.current().newest();
                root.opened = true;
                assert!(root.ready(), "fixture store restored");
                (root, env)
            }

            /// Start the core, leaving its notices in the order handed to the connector driver.
            pub(super) fn start_core_with_records(
                config: engine::Config,
                limits: &engine::Limits,
                records: &[engine::Record],
            ) -> (engine::Domain, Env<engine::Limits>, u64, Queue<jig_domain_core::Request>) {
                // Model a later start: the store supplies the complete project rows and
                // their deployment high-water mark, rather than configuration reseeding.
                let mut rows = List::uncapped();
                let mut deployment =
                    jig_domain_core::Counters::bootstrap(config.core.deployment, config.core.budgets).deployment();
                for row in jig_test_profile::fixtures::seeded_project_rows(&config.core) {
                    if let jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header)) = row {
                        deployment = header;
                    } else {
                        rows.push(row).expect("store fixture rows");
                    }
                }
                for record in records {
                    match record {
                        engine::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(row))) => {
                            deployment.tasks = deployment.tasks.max(row.number);
                        }
                        engine::Record::Core(jig_domain_core::Record::Core(
                            jig_domain_core::CoreRecord::Projection(jig_domain_core::ProjectionRecord::GoalHot {
                                goal,
                                ..
                            }),
                        )) => deployment.tasks = deployment.tasks.max(goal.number),
                        engine::Record::Core(_) | engine::Record::Forge { .. } => {}
                    }
                }
                rows.push(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(deployment)))
                    .expect("stored deployment header");
                let mut root = engine::Domain::new(config, limits).unwrap();
                let connector = jig_domain_contract::Connector(root.config.forge_connector);
                let mut reports = Queue::uncapped();
                for row in records {
                    match row {
                        engine::Record::Core(row) => rows.push(row.clone()).expect("store fixture rows"),
                        engine::Record::Forge { row } => {
                            if let forge::Stored::Repository(repository) = row.as_ref() {
                                reports.push((connector, forge::adoption_up(connector.0, repository)));
                            }
                        }
                    }
                }
                let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
                for row in &rows {
                    engine::store_route::observe_row(&mut root, &env, row);
                }
                let mut notices = Queue::uncapped();
                let commits = temper_engine_step_kit::start::start_engine_with_reports(
                    &mut root.engine,
                    &engine::limits::environment_core(&env),
                    rows.into_boxed(),
                    false,
                    reports,
                    &mut notices,
                )
                .expect("the restored deployment reports its numbering");
                (root, env, commits, notices)
            }

            fn restore_forge(
                root: &mut engine::Domain,
                env: &Env<engine::Limits>,
                records: &[engine::Record],
                notices: Queue<jig_domain_core::Request>,
            ) {
                let mut decision = engine::Decision::decide(&mut root.journal, &env.limits.journal);
                let mut method = false;
                for row in records {
                    if let engine::Record::Forge { row } = row {
                        root.forge.restore_begin(env.wall);
                        let record = *row.clone();
                        // The retained-method fixtures name their synthetic home in the revision.
                        if let forge::Stored::DotTemperRevision(revision) = &record {
                            method = true;
                            let mut home =
                                temper_engine_step_kit::project_charters::owned_repository(revision.home.forge);
                            home.project = revision.project;
                            home.provider = revision.home;
                            root.work.push(engine::Work::Forge(forge::Event::Restore {
                                record: forge::Stored::Repository(home),
                            }));
                        }
                        if let forge::Stored::LimitHold(row) = record {
                            engine::route::forge_route::limit_holds::restore(root, row);
                        } else {
                            root.work.push(engine::Work::Forge(forge::Event::Restore { record }));
                        }
                        engine::route::route_into(root, env, &mut decision);
                    }
                }
                // As at a real start, the connector takes notices after loading its rows.
                if !notices.is_empty() {
                    engine::route::route_engine_requests(root, env, &mut decision, notices);
                }
                if method {
                    forge::step(
                        &mut root.forge,
                        &env.with(env.limits.forge),
                        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
                        &mut Queue::uncapped(),
                    );
                }
            }
        }
    };
}
