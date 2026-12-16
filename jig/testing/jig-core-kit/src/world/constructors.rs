//! Seeded configuration and world construction.
use super::{
    Boot, Duration, ReplyTo, Setup, Store, System, Token, VecDeque, Wall, World, accounts, connector, core, people,
    root,
};
use jig_domain_core::engine::application;
use jig_domain_link::{Form, Hello, Scheme};
pub use jig_test_profile::effect_fixture as fixture;
use std::rc::Rc;

pub(super) fn limits() -> root::Limits {
    let mut limits = jig_test_profile::limits();
    limits.engine.authority.segments = 2;
    limits.engine.people.requests = 16;
    limits.connector.write_lifetime = Duration::from_secs(1);
    limits
}

fn initial_request(
    configuration: &root::Config,
    creating: &jig_test_profile::fixtures::Creating,
) -> jig_domain_people::PartyIntent {
    if configuration.core.seed_projects.is_empty() {
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through: 0 } },
        )
    } else {
        jig_test_profile::fixtures::create_chat(creating, 1, 0, b"make an effect".as_slice().into())
    }
}

pub(super) fn supply_worker_defaults(configuration: &mut root::Config, workers: usize) {
    let defaults = &mut configuration.core.defaults.workers;
    if (1..=workers).all(|number| defaults.iter().any(|worker| usize::try_from(worker.number) == Ok(number))) {
        return;
    }
    let mut extended = defaults.to_vec();
    for number in 1..=u32::try_from(workers).expect("fixture worker count") {
        if extended.iter().all(|worker| worker.number != number) {
            extended.push(jig_domain_core::settings::WorkerSetting {
                number,
                name: format!("worker-{}", number - 1).into_bytes().into_boxed_slice(),
                places: 1,
                digest: Some([7; 32]),
                withdrawn: false,
            });
        }
    }
    *defaults = extended.into_boxed_slice();
}

impl World {
    /// Start the root, store and selected scripted neighbours from one setup.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "startup applies one setup to the root, store and peers")]
    pub fn new(setup: Setup) -> World {
        let Setup {
            seed,
            requirement,
            configuration,
            limits,
            initial,
            rows,
            startup,
            owner_sets,
            disk_store,
            keep_reads,
            store_page_rows,
            mut peers,
            cut,
            sweep,
            clock,
            boot,
            require_assignment,
            walking,
            observe_public,
        } = setup;
        eprintln!("core world seed {seed}");
        let mut configuration = configuration.unwrap_or_else(|| fixture(seed, requirement).0);
        if let Some(peers) = &peers {
            supply_worker_defaults(&mut configuration, peers.workers.len());
        }
        let rows = rows
            .unwrap_or_else(|| jig_test_profile::fixtures::account_rows(&configuration.core.settings.llm_providers));
        let mut world = Self::empty(seed, configuration, &limits, owner_sets, disk_store, keep_reads, store_page_rows);
        if observe_public {
            world.public_referee.observe();
        }
        if let Some((now, wall)) = clock {
            world.set_clock(now, wall);
        }
        if let Some(initial) = initial {
            world.initial_ask = initial;
        }
        world.fixture_rows = rows;
        world.startup = startup;
        if let Some(startup) = startup {
            startup(&mut world.domain);
        }
        world.walking = walking.map(super::Walking::new);
        if let Some(peers) = &mut peers {
            peers.creating = Some(world.creating.clone());
        }
        world.peers = peers;
        world.cut = cut;
        world.sweep(sweep);
        world.send(root::Event::StartBegin { pending: world.store.generation_pending });
        if world.reached_cut.is_some() {
            return world;
        }
        if world.peers.is_some() {
            world.send(root::Event::Engine(core::Event::Account(accounts::Event::Component(
                accounts::FromComponent::Granted {
                    form: Form::Credential(Scheme::Bearer),
                    account: 1,
                    generation: 1,
                    valid: Duration::from_secs(60),
                },
            ))));
        } else if boot == Boot::Caller {
            let projects: Vec<_> = world
                .restart_config
                .0
                .core
                .seed_projects
                .iter()
                .map(|project| (project.number, project.policy.policy.period_spend))
                .collect();
            world.hello_engine();
            for (project, budget) in projects {
                world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
                    project,
                    period: 1,
                    budget,
                    next: None,
                })));
            }
            world.events.extend([
                root::Event::Engine(core::Event::Account(accounts::Event::Component(
                    accounts::FromComponent::Granted {
                        form: Form::Credential(Scheme::Bearer),
                        account: 1,
                        generation: 1,
                        valid: Duration::from_secs(60),
                    },
                ))),
                root::Event::Link {
                    channel: Token::new(7),
                    link: root::link::Event::Hello {
                        worker: 0,

                        hello: Hello {
                            fresh: false,
                            application: Box::new([]),
                            reads_usage: true,
                            models: false,
                            jobs: Box::default(),
                            bounds: jig_test_profile::fixtures::bounds(),
                            stop_bound: Duration::from_millis(100),
                            slots: limits.engine.fleet.slots,
                            workstreams: Box::new([]),
                            hosting: Box::new([]),
                        },
                    },
                },
                root::Event::Engine(core::Event::Party(core::engine::party::In::SignIn {
                    until: None,
                    held: None,
                    reply_to: ReplyTo::new(Token::new(101)),
                    identity: people::Identity {
                        key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
                        login: b"person".as_slice().into(),
                        name: b"Person".as_slice().into(),
                    },
                })),
            ]);
            world.drain();
            if requirement {
                world.waiting_judge();
            }
            if require_assignment && world.walking.is_none() {
                assert!(
                    world.assigned.is_some(),
                    "the task hub and fleet assigned the caller: {:?}; replies {:?}",
                    world.trace,
                    world.people_answers
                );
            }
        }
        world
    }
    /// The local scripted host declares the same models as the worker fixtures.
    pub(super) fn hello_engine(&mut self) {
        if self.peers.is_none()
            && self.limits.engine.fleet.engine_slots > 0
            && let Some(number) = self.restart_config.0.core.own_worker
        {
            self.events.push_back(root::Event::Link {
                channel: Token::new(crate::peers::ENGINE_CHANNEL),
                link: root::link::Event::Hello {
                    worker: number.checked_sub(1).expect("fixture own worker number"),

                    hello: Hello {
                        fresh: false,
                        application: Box::new([]),
                        reads_usage: true,
                        models: false,
                        jobs: Box::default(),
                        bounds: jig_test_profile::fixtures::bounds(),
                        stop_bound: Duration::ZERO,
                        slots: self.limits.engine.fleet.engine_slots,
                        workstreams: Box::new([]),
                        hosting: Box::new([]),
                    },
                },
            });
        }
    }

    #[expect(clippy::too_many_lines, reason = "the world initializes each peer and observation in one place")]
    #[expect(clippy::disallowed_methods, reason = "jig's round: reads JIG_WORLD_TRACE to enable world tracing")]
    fn empty(
        seed: u64,
        mut configuration: root::Config,
        limits: &root::Limits,
        sets: jig_protocol_store::OwnerSets,
        disk: bool,
        keep_reads: bool,
        store_page_rows: Option<u32>,
    ) -> World {
        // These nominal fixture workers offer the scenario's full fleet capacity.
        // Stories that change places do so through settings after the start.
        for worker in &mut configuration.core.defaults.workers {
            worker.places = limits.engine.fleet.slots;
        }
        let observer = crate::conformance::Observer::new(&configuration);
        let heap = crate::conformance::Heap::new();
        let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
        let initial_ask = initial_request(&configuration, &creating);
        let protocol = crate::protocol::Stand::with_models(limits.engine, &configuration.core.settings.models);
        let store = if disk {
            assert!(sets.sets.is_empty(), "disk crash scenarios use the current format");
            Store::on_disk(limits, &configuration.core.settings.models)
        } else {
            Store::starting_with_read_reuse(
                limits,
                &configuration.core.settings.models,
                sets,
                keep_reads,
                store_page_rows,
            )
        };
        let move_provider = configuration.core.settings.llm_providers.providers.first().map(|provider| provider.number);
        World {
            seed,
            store_checks: super::StoreChecks::one(seed),
            store_checks_reported: false,
            kept_check: None,
            restart_check: None,
            iteration: 0,
            inspections: 0,
            fault_ledger: None,
            holding_wakes: None,
            manual: false,
            public_referee: crate::referee::public::Referee::default(),
            returned: 0,
            released: Vec::new(),
            serial: 1000,
            walking: None,
            broken: false,
            oracle_closed: false,
            closed_documents: None,
            restart_config: (Rc::new(crate::oracle::configuration(&configuration)), *limits),
            startup: None,
            fixture_rows: Box::new([]),
            domain: root::Domain::new(configuration, limits),
            store,
            pending_ended_loads: None,
            internal_reads: std::collections::BTreeSet::new(),
            systems: [System::new(), System::new()],
            protocol,
            host_calls: Vec::new(),
            host_answers: Vec::new(),
            model_answers: Vec::new(),
            given_models: Vec::new(),
            inbound: Vec::new(),
            inbound_runs: Vec::new(),
            answers: Vec::new(),
            settings_answers: Vec::new(),
            person_answers: Vec::new(),
            proposal_reads: Vec::new(),
            assigned: None,
            last_read: None,
            received_grant: None,
            grant_follows_assignment: false,
            renew_on_running: None,
            fail_account_before_workspace: false,
            hold_accounts: false,
            wait_for_finish: false,
            finish_script: VecDeque::new(),
            finishes: Vec::new(),
            fail_llm_key_keep: None,
            fail_move_open: false,
            moved: std::collections::BTreeMap::new(),
            account_generations: std::collections::BTreeMap::new(),
            kept_llm_keys: std::collections::BTreeSet::new(),
            move_provider,
            assignments: Vec::new(),
            jobs: Vec::new(),
            assignment_transcripts: Vec::new(),
            cancellations: Vec::new(),
            busy_turns: Vec::new(),
            output_kept: Vec::new(),
            busy_calls: Vec::new(),
            busy_events: Vec::new(),
            stop_deliveries: Vec::new(),
            commits: Vec::new(),
            list_reads: Vec::new(),
            worker_pauses: Vec::new(),
            usage_reads: Vec::new(),
            projections: Vec::new(),
            hold_projection_settlements: false,
            sign_in: None,
            initial_ask,
            creating,
            people_answers: Vec::new(),
            need_arrivals: Vec::new(),
            people_replies: Vec::new(),
            project_made: Vec::new(),
            act_answers: Vec::new(),
            project_releases: Vec::new(),
            hold_project_releases: Vec::new(),
            application_answers: Vec::new(),
            carried_unused: Vec::new(),
            procedure: None,
            procedure_inputs: Vec::new(),
            hold_procedures: false,
            pending_reads: Vec::new(),
            hold_lost_reads: false,
            pending_lost_reads: Vec::new(),
            lost_answers: 0,
            hold_writes: false,
            recovery: connector::Recovery::Keyed,
            hold_lookups: false,
            pending_lookups: Vec::new(),
            pending_writes: Vec::new(),
            lose_answer: false,
            trace: Vec::new(),
            tracing: std::env::var_os("JIG_WORLD_TRACE").is_some(),
            restart_steps: Vec::new(),
            restore_ranges: Vec::new(),
            census_ended: 0,
            hold_restart_reads: false,
            restart_reads: std::collections::BTreeSet::new(),
            hold_restore_pages: false,
            hold_switch: false,
            hold_logins: false,
            store_delay: 0,
            fill: 0,
            stopped: false,
            period_started: false,
            peers: None,
            client_peer: None,
            store_peer: None,
            watches: None,
            offers: None,
            reads: None,
            observer,
            heap,
            switch_held: false,
            events: VecDeque::new(),
            limits: *limits,
            cut: None,
            reached_cut: None,
            forked: Vec::new(),
            sweep: Vec::new(),
            fork_child: None,
            case_child: false,
            wall: 0,
            wall_lag: 0,
            supplied_wall: None,
            record_wall: Wall::EPOCH,
        }
    }
}
