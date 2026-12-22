use crate::{limits, settings};
use jig_domain_host as host;
use jig_domain_link::{Bounds, EndpointBound, Form, Grant};
use skein_lib::{Secret, Token};
use temper_limits_fixtures::engine_figures::{self, over as jig_limits_over};
use temper_protocol_records_forge as forge_records;
use temper_protocol_worker_wire::v1::Record as WorkerRecord;

// OpenAI's public Responses dialect.
pub const DIALECT: u32 = 3;

const FIRST_START_WALL: skein_lib::Wall = skein_lib::Wall::from_nanos(1);

pub const ENGINE: &[u8] = br#"{
"hosts": {
"listener": [{"in_process": "workers"}]
},
"clients": {
},
"owners": [{"provider": 1, "subject": "owner-a"}]
}"#;

// Jig's inline input is retained only to exercise policy decoding and typed guards.

pub fn prepared_schemas() -> &'static [skein_codec::schema::Schema] {
    static SCHEMAS: std::sync::OnceLock<Box<[skein_codec::schema::Schema]>> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(crate::store::prepare_schemas)
}

pub fn engine() -> settings::Engine {
    static ENGINE_SETTINGS: std::sync::OnceLock<jig_protocol_config::Engine> = std::sync::OnceLock::new();
    engine_for(ENGINE_SETTINGS.get_or_init(|| fixture_jig(&jig_limits())).clone())
}

pub(super) fn engine_with_jobs() -> settings::Engine {
    static JOB_ENGINE_SETTINGS: std::sync::OnceLock<jig_protocol_config::Engine> = std::sync::OnceLock::new();
    engine_for(
        JOB_ENGINE_SETTINGS
            .get_or_init(|| {
                fixture_jig(&engine_figures::over_keeping_job_bounds(&jig_protocol_config_fixtures::small(), true))
            })
            .clone(),
    )
}

fn fixture_jig(limits: &jig_protocol_config::Limits) -> jig_protocol_config::Engine {
    let mut jig = parse_engine_for(ENGINE, limits);
    let policy = jig.policies.first().unwrap();
    assert_eq!(policy.number, 1);
    jig.projects = Box::new([jig_protocol_config::Project {
        number: 1,
        name: "project-1".into(),
        policy: policy.policy.clone(),
        roles: policy.roles.clone(),
        templates: policy.templates.clone(),
    }]);
    for owner in &mut jig.owners {
        owner.project = 1;
    }
    jig
}

fn engine_for(jig: jig_protocol_config::Engine) -> settings::Engine {
    // This typed fixture reaches the core's start; policy 1 needs 6074 bytes with the standing charter executors.
    let own = small_limits();
    let root = limits::engine(&jig.limits, &own).unwrap();
    let connector = *jig.connectors.first().unwrap();
    settings::Engine {
        build: "",
        schemas: prepared_schemas(),
        store_limits: None,
        kinds: crate::stock::kinds(&root, connector),
        period_span: crate::stock::PERIOD_SPAN,
        host_reply_bytes: None,
        agent_charter_bytes: None,
        setups: Box::new([]),
        owned_forgejo: None,
        owned_runner: None,
        test_github: None,
        directories: jig_protocol_config::Directories::working(),
        jig,
        webhooks: None,
        sign_in: None,
        push: None,
        clients: crate::startup::application::Clients {
            listener: jig_protocol_config::Address::Addr(http::address()),
            bundle: None,
            public: None,
        },
        files: settings::Files { entries: skein_lib::List::with_capacity(0) },
        demo: None,
        welcome_without_box: false,
        program_environment: Box::new([]),
        host_part: temper_engine_domain::room::HostPart {
            allowance: u64::MAX,
            ..temper_engine_domain::room::HostPart::EMPTY
        },
        kinds_stock: temper_engine_domain::landing_stock(&[], &skein_lib::Map::with_capacity(0), 2, 4),
        landing_held: false,
        limits: own,
    }
}

// The small worlds admit the stock's larger goal charter.
fn small_limits() -> limits::Limits {
    let mut own = temper_limits_fixtures::small();
    own.root.journal.run_bytes = 32_768;
    own.root.transcript_memory = 1_152_921_504_606_846_976;
    own
}

pub fn opening_workers() -> Box<[jig_domain_core::settings::WorkerSetting]> {
    let mut workers = skein_lib::List::with_capacity(2);
    for (number, name) in [(1, b"worker-a".as_slice()), (2, b"worker-b".as_slice())] {
        workers
            .push(jig_domain_core::settings::WorkerSetting {
                number,
                name: name.into(),
                places: 1,
                digest: Some([7; 32]),
                withdrawn: false,
            })
            .expect("two opening fixture workers");
    }
    workers.into_boxed()
}

pub fn small_model() -> jig_domain_core::settings::CatalogueModel {
    jig_domain_core::settings::CatalogueModel {
        first_read: None,
        number: 1,
        model: jig_domain_core::Model {
            provider: 1,
            dialect: DIALECT,
            endpoint: 1,
            program: None,
            name: b"small".as_slice().into(),
            cache_life_ms: 0,
            window: 8192,
            output: 1024,
            input_price: 1,
            cached_price: 1,
            cache_write_price: None,
            output_price: 1,
            price_unit: 1000,
            effort: None,
            efforts: Box::default(),
            speeds: Box::default(),
            speed: None,
        },
        shown: None,
        description: None,
        picker: true,
        withdrawn: false,
        source: jig_domain_core::settings::ModelSource::Stock,
        estimated: false,
    }
}

/// A parsed engine passed the stock, before any component is made.
fn jig_limits() -> jig_protocol_config::Limits {
    jig_limits_over(&jig_protocol_config_fixtures::small())
}

pub fn parse_engine(bytes: &[u8]) -> jig_protocol_config::Engine {
    parse_engine_for(bytes, &jig_limits())
}

fn parse_engine_for(bytes: &[u8], limits: &jig_protocol_config::Limits) -> jig_protocol_config::Engine {
    let document = jig_protocol_config::document(
        bytes,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 16_384, depth: 32 },
    )
    .unwrap();
    let mut jig = jig_protocol_config::engine_over(
        &document,
        0,
        &jig_protocol_config::Directories::working(),
        jig_protocol_config::Defaults::PassedProviders,
        &temper_engine_service_startup::startup::fixed(&jig_protocol_config::Directories::working()).unwrap(),
        limits,
    )
    .unwrap();
    let running = temper_worker_service_fixtures::providers();
    let mut defaults =
        crate::stock::checked_with(Box::new([small_model()]), jig.limits.core.tasks.result_bytes).unwrap();
    defaults.providers = running.clone();
    jig_protocol_config::pass_providers(&mut jig, defaults, &running, Box::new([])).unwrap();
    jig
}

/// The API token held by fixture records.
pub(crate) const FORGE_TOKEN: &[u8] = b"api-token";
const FORGE_GIT_TOKEN: &[u8] = b"forge-token-1234";
const FIRST_FORGE_TOKEN: &[u8] = b"first-forge-token";
const SECOND_FORGE_TOKEN: &[u8] = b"second-forge-token";

pub fn forges() -> Box<[settings::Forge]> {
    Box::new([settings::Forge {
        log_origins: None,
        mode: temper_engine_domain_forge::Mode::Connected,
        number: 1,
        kind: settings::Kind::Forgejo,
        api: jig_protocol_config::Address::Host { name: Box::from(&b"forge.example"[..]), port: 3000 },
        transport: settings::Transport::Plaintext,
        git: Box::from(&b"https://forge.example"[..]),
        git_program: None,
        web: None,
        app_read_only: false,
        user: 42,
        identity: 1,
    }])
}

/// A runtime table carrying the document fixture's values.
pub fn forge_table(forges: &[settings::Forge]) -> crate::forges::Forges {
    let mut table = crate::forges::Forges::with_capacity(u32::try_from(forges.len()).unwrap());
    for forge in forges {
        assert!(table.insert(settings::Forge {
            log_origins: forge.log_origins.clone(),
            mode: forge.mode,
            number: forge.number,
            kind: forge.kind,
            api: forge.api.clone(),
            transport: match &forge.transport {
                settings::Transport::Plaintext => settings::Transport::Plaintext,
                settings::Transport::Tls { server_name, trust } =>
                    settings::Transport::Tls { server_name: server_name.clone(), trust: trust.clone() },
            },
            git: forge.git.clone(),
            git_program: forge.git_program.clone(),
            web: forge.web.clone(),
            app_read_only: forge.app_read_only,
            user: forge.user,
            identity: forge.identity,
        }));
    }
    table
}

pub const OWNER: Token = Token::new(91);

pub fn task_record(number: u64) -> jig_domain_tasks::TaskRecord {
    use jig_domain_tasks as tasks;
    use skein_lib::Wall;
    tasks::TaskRecord {
        wake_mark: false,
        timeline: None,
        name: None,
        work: 0,
        recipe: None,
        kept_recipes: None,
        recipe_counts: Box::new([]),
        application_delegate: false,
        card: None,
        closer: None,
        purpose: tasks::TaskPurpose::Ordinary,
        ordinary_endings: None,
        asked_requester: false,
        settings: tasks::SettingsRevision { task: 1, run: None },
        charters: 0,
        added: Box::new([]),
        hold_bound_since: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        last_activity: Wall::EPOCH,
        ended_below: tasks::Endings::ZERO,
        ended_delegates: tasks::Endings::ZERO,
        question_lines: Box::new([]),
        hold: 0,
        placed: None,
        proposal_rows: Box::new([]),
        grace: None,
        created_at: Wall::EPOCH,
        changed: Wall::EPOCH,
        phase_since: Wall::EPOCH,
        held_since: None,
        ended_at: None,
        revision: 0,
        revisions: tasks::Revisions { hold: 0, spec: 0, person: 0 },
        milestone: 0,
        activity: 0,
        due_reason: tasks::Why::Made,
        result_position: 0,
        escalation: tasks::Escalation::Unheld { revision: 0 },
        proposal: None,
        number,
        project: 1,
        requester: tasks::Party::Deployment { project: 1 },
        root: number,
        depth: 0,
        part: tasks::ExecutorPart::new(tasks::Executor::Agent { charter: 1 }),
        tracked: None,
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 32 },
        authority: tasks::Authority {
            tools: tasks::Tools(0),
            models: tasks::Models::NONE,
            grants: Box::new([]),
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 1, depth: 0 },
            budget: tasks::Budget { spend: 1, deadline: None },
            notes: tasks::Scopes(0),
            note_resources: Box::new([]),
        },
        numbers: tasks::Numbers { budget: 1, spent: 0, spent_below: 0, reserved: 0 },
        funder: tasks::Funder::Period { project: 1, period: 1 },
        waiting_on: Box::new([]),
        holdings: Box::new([]),
        holds_taken: false,
        hold_wait_since: None,
        dependencies: Box::new([]),
        delegates: Box::new([]),
        references: Box::new([]),
        questions: Box::new([]),
        notice_credits: Box::new([]),
        subscriptions: Box::new([]),
        wake: tasks::WakePolicy::DEFAULT,
        last_message: 0,
        inbox: Box::new([]),
        made: 1,
        attempt: 0,
        phase: tasks::Phase::Waiting,
    }
}

pub fn store_limits() -> (temper_engine_domain::Limits, jig_domain_core::Limits, jig_protocol_store::Limits) {
    let settings = engine();
    store_limits_for(&settings)
}
fn store_limits_for(
    settings: &settings::Engine,
) -> (temper_engine_domain::Limits, jig_domain_core::Limits, jig_protocol_store::Limits) {
    let root = limits::engine(&settings.jig.limits, &settings.limits).expect("root limits");
    (root, settings.jig.limits.core, settings.jig.limits.store)
}

pub fn memory_store() -> crate::store::Store {
    let settings = engine();
    let (root, _, profile) = store_limits_for(&settings);
    let models = jig_protocol_config::core(&settings.jig, [7; 16], 7).settings.models;
    memory_store_for(&root, &profile, &models)
}
fn completed_root(
    settings: settings::Engine,
) -> (temper_engine_domain::Domain, skein_lib::Env<temper_engine_domain::Limits>, crate::store::Store) {
    use temper_engine_domain as root;
    let settings = start_settings(settings, &[(1, 100)]);
    let seeds = seeds();
    let mut limits = limits::engine(&settings.jig.limits, &settings.limits).unwrap();
    limits.host_reply_bytes = settings.host_reply_bytes;
    let mut core = crate::system::core_config(&settings.jig, &seeds);
    core.kinds.clone_from(&settings.kinds);
    core.jobs = limits::jobs(&settings.jig.limits);
    let store = memory_store_for(&limits, &settings.jig.limits.store, &core.settings.models);
    let (forge, identities) = crate::forge::config(&settings, seeds.deployment);
    let config = root::Config {
        charter_bindings: settings::charter_bindings(&settings.jig),
        host_part: settings.host_part,
        period_span: settings.period_span,
        core,
        landing_held: false,
        kinds_stock: crate::stock::with_welcome(settings.kinds_stock, false),
        forge,
        identities,
        machine: Some(crate::system::machine_config(settings.test_github.as_ref())),
        forges: Box::new([]),
        under_box: false,
        playground: None,
    };
    let env = skein_lib::Env { now: skein_lib::Time::from_nanos(1), wall: FIRST_START_WALL, limits };
    let mut domain = root::Domain::new(config, &limits).unwrap();
    domain.connection_limits(settings.limits.forge.forges, settings.limits.forge_component.installations);
    root::step(&mut domain, &env, root::Event::Restart { pending: false });
    root::step(
        &mut domain,
        &env,
        root::Event::Forge(Box::new(temper_engine_domain_forge::Event::Restore {
            record: temper_engine_domain_forge::Stored::Forge(forge_record(1)),
        })),
    );
    (domain, env, store)
}
fn completed_maps() -> jig_protocol_store::Stores {
    completed_store().host.component.into_stores()
}
/// The real completed first start, without constructing transport components.
pub fn completed_store() -> crate::store::Store {
    completed_store_for(engine())
}

pub(super) fn completed_store_for(settings: settings::Engine) -> crate::store::Store {
    use temper_engine_domain as root;
    let (mut domain, env, mut store) = completed_root(settings);
    let mut first_inputs = skein_lib::Queue::uncapped();
    first_inputs.push(root::Event::Credential {
        number: 1,
        generation: 1,
        valid: skein_lib::Duration::from_nanos(u64::MAX),
    });
    first_inputs.push(period(1));
    let mut out = skein_lib::Queue::uncapped();
    for _ in 0_u32..256 {
        root::release(&mut domain, &env, &mut out);
        root::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            match request {
                root::Request::ToChild(released) => root::step(&mut domain, &env, root::Event::Released(released)),
                root::Request::Store(request) => store.down(request).expect("fixture store request admitted"),
                root::Request::ForgeKept(_)
                | root::Request::Worker(root::WorkerRequest::Settings(_))
                | root::Request::Party(
                    root::PartyRequest::Catalogue { .. } | root::PartyRequest::Deliver(root::Delivery::Providers(_)),
                )
                | root::Request::Account(jig_domain_accounts::Request::Signing(
                    jig_domain_accounts::Signing::Restored,
                ))
                | root::Request::Start { .. }
                | root::Request::StartRefused { .. } => {}
                request @ (root::Request::MakingCopied { .. }
                | root::Request::PlaygroundActs { .. }
                | root::Request::ResetAct { .. }
                | root::Request::ForgeGone { .. }
                | root::Request::ChoosePlace { .. }
                | root::Request::BoxGroup { .. }
                | root::Request::BoxRemove { .. }
                | root::Request::Unsettled(_)
                | root::Request::Bound { .. }
                | root::Request::SetUp { .. }
                | root::Request::Connect { .. }
                | root::Request::Replace { .. }
                | root::Request::Manifest { .. }
                | root::Request::AdoptAccess { .. }
                | root::Request::WelcomeRepository { .. }
                | root::Request::Reachable { .. }
                | root::Request::Accept { .. }
                | root::Request::LinkStart { .. }
                | root::Request::LinkFinish { .. }
                | root::Request::Install { .. }
                | root::Request::EraseCarried { .. }
                | root::Request::Setup { .. }
                | root::Request::Worker(_)
                | root::Request::Party(_)
                | root::Request::Forge { .. }
                | root::Request::Account(_)
                | root::Request::Busy(_)
                | root::Request::Restarting { .. }
                | root::Request::LayPlayground(_)
                | root::Request::Drained
                | root::Request::LimitSettingsCommitted { .. }
                | root::Request::Stop) => panic!("first-start fixture output: {request:?}"),
            }
        }
        while let Some(event) = store.host.above.pop() {
            crate::store::route::up(&mut store.routes, event, &mut store.routed);
        }
        while let Some(up) = store.routed.pop() {
            match up {
                crate::store::route::Up::Root(event) => root::step(&mut domain, &env, *event),
                crate::store::route::Up::Ask(request) => store.host.ask(request),
                crate::store::route::Up::FrameTooLarge { .. } => panic!("fixture store frame"),
                crate::store::route::Up::Failed { number, why } => panic!("fixture store commit {number}: {why:?}"),
            }
        }
        if domain.ready() && domain.quiescent() && store.host.above.is_empty() {
            if let Some(event) = first_inputs.pop() {
                root::step(&mut domain, &env, event);
            } else {
                return store;
            }
        } else {
            root::step(&mut domain, &env, root::Event::Resume);
        }
        domain.drain_facts();
        domain.reclaim();
    }
    panic!("first-start fixture did not settle: {:?}", domain.start_phase());
}
pub fn records_store() -> crate::store::Store {
    records_store_from(completed_maps())
}
pub(crate) fn records_store_from(mut maps: jig_protocol_store::Stores) -> crate::store::Store {
    let settings = engine();
    let (root, _, mut profile) = store_limits_for(&settings);
    profile.store.page.rows = 32;
    let models = jig_protocol_config::core(&settings.jig, [7; 16], 7).settings.models;
    // Secret-record fixtures start from a real completed deployment, as the
    // store now refuses secrets until that start's mark is durable.
    let checked = crate::store::limits(&root, &root.forge, &profile).expect("record fixture limits");
    maps.secrets = skein_kv::Store::memory(&checked.limits().secrets);
    let mut store = memory_opened(opening_memory_store_checked(&root, &profile, &checked, &models));
    store.host.component = jig_protocol_store::Store::over(
        &checked,
        temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).expect("fixture families"),
        &models,
        maps,
    );
    assert!(store.host.component.wires(&crate::store::WIRES));
    store.prepared_schemas(prepared_schemas());
    store.host.ask(jig_protocol_store::Request::Open {
        purpose: jig_protocol_store::Purpose::Serve,
        owner: OWNER,
        root: jig_protocol_store::Root { token: OWNER, fd: skein_io::kernel::Fd::new(1) },
        installation: seeds().installation,
    });
    let Some(jig_protocol_store::Event::Opened { .. }) = store.host.above.pop() else {
        panic!("record store reopened")
    };
    // These fixture handoffs do not consume census reports.
    let Some(jig_protocol_store::Event::Census { .. }) = store.host.above.pop() else { panic!("opened census") };
    mark_store(&mut store);
    commit(
        &mut store,
        1,
        Box::new([temper_engine_domain::Write::Save(temper_engine_domain::Record::Forge {
            row: Box::new(temper_engine_domain_forge::Stored::Forge(forge_record(1))),
        })]),
    );
    assert!(store.host.above.pop().is_some());
    store
}
pub(super) fn memory_store_for(
    root: &temper_engine_domain::Limits,
    profile: &jig_protocol_store::Limits,
    models: &[jig_domain_core::Model],
) -> crate::store::Store {
    memory_opened(opening_memory_store_for(root, profile, models))
}

fn memory_opened(mut store: crate::store::Store) -> crate::store::Store {
    let Some(jig_protocol_store::Event::Opened { .. }) = store.host.above.pop() else { panic!("store opened") };
    // These fixture handoffs do not consume census reports.
    let Some(jig_protocol_store::Event::Census { .. }) = store.host.above.pop() else { panic!("opened census") };
    store.opened = true;
    store
}

pub(super) fn opening_memory_store_for(
    root: &temper_engine_domain::Limits,
    profile: &jig_protocol_store::Limits,
    models: &[jig_domain_core::Model],
) -> crate::store::Store {
    let checked = crate::store::limits(root, &root.forge, profile).expect("checked store limits");
    opening_memory_store_checked(root, profile, &checked, models)
}

#[derive(Debug)]
pub(crate) struct StoreAdmission {
    pub(super) root: temper_engine_domain::Limits,
    pub(super) profile: jig_protocol_store::Limits,
    pub(super) checked: jig_protocol_store::Checked,
}

fn opening_memory_store_checked(
    root: &temper_engine_domain::Limits,
    profile: &jig_protocol_store::Limits,
    checked: &jig_protocol_store::Checked,
    models: &[jig_domain_core::Model],
) -> crate::store::Store {
    let limits = checked.limits();
    let mut store = crate::store::Store::new(root, checked, models, &seeds());
    store.fixture_admission = Some(Box::new(StoreAdmission { root: *root, profile: *profile, checked: *checked }));
    store.host.component = jig_protocol_store::Store::over(
        checked,
        temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).expect("application sizes"),
        models,
        jig_protocol_store::Stores {
            store: skein_kv::Store::memory(&limits.store),
            secrets: skein_kv::Store::memory(&limits.secrets),
        },
    );
    assert!(store.host.component.wires(&crate::store::WIRES));
    store.prepared_schemas(prepared_schemas());
    store.host.ask(jig_protocol_store::Request::Open {
        purpose: jig_protocol_store::Purpose::Serve,
        owner: OWNER,
        root: jig_protocol_store::Root { token: OWNER, fd: skein_io::kernel::Fd::new(1) },
        installation: seeds().installation,
    });
    store
}

pub fn landed_row() -> temper_engine_domain_forge::Stored {
    temper_engine_domain_forge::Stored::Landed { commit: [9; 32], task: 3 }
}

pub fn commit(store: &mut crate::store::Store, number: u64, writes: Box<[temper_engine_domain::Write]>) {
    // Appending a fixture row must retain the real first-start counters, as well
    // as its settings rows. Empty stores still receive the minimal test header.
    let owner = Token::new(993);
    store.host.ask(jig_protocol_store::Request::Get {
        owner,
        key: jig_protocol_store::Get::Jig(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)),
    });
    let mut header = None;
    for _ in 0..store.host.above.len() {
        let event = store.host.above.pop().expect("store event");
        if let jig_protocol_store::Event::Got { owner: found, .. } = &event
            && *found == owner
        {
            let jig_protocol_store::Event::Got { row, .. } = event else { unreachable!("matched get") };
            if let Some(jig_protocol_store::Row::Jig(jig_domain_core::Record::Core(
                jig_domain_core::CoreRecord::Deployment(found),
            ))) = row
            {
                header = Some(found);
            }
        } else {
            store.host.above.push(event);
        }
    }
    let number = match header {
        Some(header) => number.max(header.commits.checked_add(1).unwrap()),
        None => number,
    };
    let mut header = header.unwrap_or(jig_domain_core::Deployment {
        id: [19; 16],
        restart_wait_ms: None,
        wait_floors: None,
        budgets: jig_domain_core::settings::Budgets::On,
        projects: 0,
        tasks: 0,
        people: 0,
        sign_ins: 0,
        messages: 0,
        runs: 0,
        calls: 0,
        connector_rows: 0,
        applications: 0,
        commits: number,
    });
    header.commits = number;
    let mut all = skein_lib::List::with_capacity(
        u32::try_from(writes.len().checked_mul(2).unwrap().checked_add(1).unwrap()).unwrap(),
    );
    all.push(temper_engine_domain::Write::Save(temper_engine_domain::Record::Core(jig_domain_core::Record::Core(
        jig_domain_core::CoreRecord::Deployment(header),
    ))))
    .unwrap();
    for write in writes {
        if let temper_engine_domain::Write::Save(temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(
            jig_domain_tasks::Stored::Live(row),
        ))) = &write
        {
            all.push(temper_engine_domain::Write::Save(temper_engine_domain::Record::Core(
                jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::LiveCold {
                    number: row.number,
                    spec: Box::new(row.spec.clone()),
                    contract: row.contract.clone(),
                    authority: row.authority.clone(),
                    instructions: match row.instructions() {
                        Some(words) => Some(Box::from(words)),
                        None => None,
                    },
                }),
            )))
            .unwrap();
        }
        all.push(write).unwrap();
    }
    store
        .down(temper_engine_domain::StoreRequest::Commit { number, writes: all.into_boxed() })
        .expect("fixture store request admitted");
}

pub fn load(
    store: &mut crate::store::Store,
    range: temper_engine_domain::Range,
) -> Box<[temper_engine_domain::Record]> {
    let mut collected = skein_lib::Queue::uncapped();
    let mut after = None;
    // Every page advances through the fixture's finite, unchanged records.
    loop {
        store
            .down(temper_engine_domain::StoreRequest::Load {
                owner: OWNER,
                range: range.clone(),
                after: after.clone(),
                most: 4,
                bytes: 65_536,
            })
            .expect("fixture store request admitted");
        for _ in 0_u32..store.host.above.len() {
            crate::store::route::up(&mut store.routes, store.host.above.pop().expect("store event"), &mut store.routed);
        }
        let Some(crate::store::route::Up::Root(event)) = store.routed.pop() else { panic!("loaded root event") };
        let temper_engine_domain::Event::Store(temper_engine_domain::StoreInput::Loaded { rows, next, .. }) = *event
        else {
            panic!("loaded page")
        };
        assert!(store.routed.is_empty());
        for row in rows {
            collected.push(row);
        }
        if next.is_none() {
            break;
        }
        assert_ne!(next, after, "the page cursor advances");
        after = next;
    }
    let mut rows = skein_lib::List::with_capacity(collected.len());
    while let Some(row) = collected.pop() {
        rows.push(row).unwrap();
    }
    rows.into_boxed()
}

pub fn seeds() -> settings::Seeds {
    settings::Seeds {
        deployment: [7; 16],
        installation: [9; 16],
        seed: 7,
        crypto: Secret::new(Box::new([7; 32])),
        first_link: settings::FirstLink::Drawn,
        link_secret: None,
        local_secret: None,
    }
}

/// The worker digests the engine document names.
pub fn fill_files(settings: &mut settings::Engine) {
    settings.files.entries = skein_lib::List::with_capacity(2);
}
pub fn started_with_two_forges() -> crate::Service {
    start_with_store_options(&[(1, 100)], None, true, false)
}
pub fn started() -> crate::Service {
    started_with_projects(&[(1, 100)])
}
pub fn started_with_approval(approval: bool) -> crate::Service {
    let mut settings = engine();
    settings.jig.clients.approval = approval;
    start_configured(settings, &[(1, 100)], None, false, false)
}
pub fn started_with_projects(projects: &[(u32, u64)]) -> crate::Service {
    start_with_store(projects, None)
}
pub fn start_with_store(projects: &[(u32, u64)], stored: Option<crate::store::Store>) -> crate::Service {
    start_with_store_options(projects, stored, false, false)
}
fn start_with_store_options(
    projects: &[(u32, u64)],
    stored: Option<crate::store::Store>,
    two_forges: bool,
    under_box: bool,
) -> crate::Service {
    start_configured(engine(), projects, stored, two_forges, under_box)
}
// The durable first start and service fixtures use the same configuration.
pub(super) fn start_settings(mut settings: settings::Engine, projects: &[(u32, u64)]) -> settings::Engine {
    settings.jig.limits.core.people.operations = 2;
    settings.jig.limits.core.tasks.tasks = 2;
    settings.jig.limits.core.tasks.exemptions = 2;
    settings.jig.limits.core.tasks.project_tasks = 2;
    settings.jig.limits.core.tasks.tree_tasks = 2;
    settings.jig.limits.core.tasks.batch = 1;
    settings.jig.limits.core.tasks.holdings = 2;
    settings.jig.limits.core.tasks.run_inbox = 2;
    settings.jig.limits.core.people.people = 2;
    settings.jig.limits.core.people.sign_ins = 2;
    settings.jig.limits.core.people.pending = 2;
    settings.jig.limits.core.people.waiters = 2;
    settings.jig.limits.core.people.inbox_tasks = 4;
    settings.jig.limits.core.fleet.workers = 2;
    settings.jig.limits.core.fleet.attempts = 2;
    settings.jig.limits.core.fleet.calls = 2;
    settings.jig.limits.core.fleet.slots = 4;
    settings.limits.root.journal.deliveries = 128;
    settings.limits.root.journal.held = 384;
    settings.limits.root.journal.writes = 8192;
    settings.jig.limits.clients.streams = 2;
    settings.jig.limits.clients.watches_per_stream = temper_engine_domain::WATCHES_PER_STREAM;
    settings.jig.limits.clients.exchanges = 4;
    settings.jig.limits.clients.exchanges_per_client = 2;
    let first = settings.jig.projects.into_iter().next().unwrap();
    let mut configured = skein_lib::List::with_capacity(u32::try_from(projects.len()).unwrap());
    for (number, budget) in projects {
        let mut project = jig_protocol_config::Project {
            name: project_name(*number),
            number: *number,
            roles: first.roles.clone(),
            templates: first.templates.clone(),
            policy: first.policy.clone(),
        };
        project.policy.period_spend = *budget;
        for role in &mut project.policy.roles {
            role.period_spend = *budget;
        }
        configured.push(project).unwrap();
    }
    settings.jig.projects = configured.into_boxed();
    fill_files(&mut settings);
    settings
}
pub fn start_configured(
    mut settings: settings::Engine,
    projects: &[(u32, u64)],
    stored: Option<crate::store::Store>,
    two_forges: bool,
    under_box: bool,
) -> crate::Service {
    let mut runtime = forge_runtime();
    let mut sources = forges();
    if two_forges {
        let mut second = forges().into_iter().next().unwrap();
        second.number = 2;
        if let jig_protocol_config::Address::Host { port, .. } = &mut second.api {
            *port = 3001;
        }
        let first = forges().into_iter().next().unwrap();
        sources = Box::new([first, second]);
        let first = runtime.into_boxed().into_iter().next().unwrap();
        let second = crate::ForgeRuntime {
            log_family: None,
            log_origins: skein_lib::List::with_capacity(0),
            number: 2,
            address: ([127, 0, 0, 1], 3001).into(),
            transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
        };
        runtime = skein_lib::List::with_capacity(2);
        runtime.push(first).unwrap();
        runtime.push(second).unwrap();
    }
    if under_box && let temper_forge_setup::setup::Mode::Owned(owned) = owned_setup(1).entry.mode {
        settings.setups = Box::new([(
            1,
            temper_forge_setup::setup_file::SetupFile::Owned(temper_forge_setup::machine::OwnedMachine {
                sign_in: None,
                listen: owned.listen,
                remote: b"http://127.0.0.1:9".as_slice().into(),
                person: owned.person,
                public: owned.public,
                fetch: owned.fetch,
                forgejo: owned.forgejo,
                runner: owned.runner,
            }),
        )]);
    }
    settings = start_settings(settings, projects);
    let root = limits::engine(&settings.jig.limits, &settings.limits).unwrap();
    let seed = ForgeSeed::new(&root, &settings.jig);
    let store = match stored {
        Some(store) => store,
        None => {
            memory_opened(opening_memory_store_checked(&root, &settings.jig.limits.store, &seed.checked, &seed.models))
        }
    };
    let io = crate::startup::checks::engine_io(&settings.jig.limits.io);
    let endpoints = crate::forge::settings(
        &sources,
        runtime,
        settings.webhooks.clone(),
        &mut jig_protocol_config::Problems::empty(),
    )
    .unwrap();
    let mut service = crate::Service::prepared(
        settings,
        &seeds(),
        None,
        endpoints,
        io,
        if under_box { Some(128) } else { None },
        None,
    )
    .unwrap();

    let engine = service.engine.as_mut().expect("engine");
    engine.store = store;
    // Seeding the first forge begins the start before the first service turn.
    engine.env.wall = FIRST_START_WALL;
    for source in sources {
        let mut record = forge_record(source.number);
        if under_box {
            record.mode = temper_engine_domain_forge::Mode::Owned;
            record.asked = true;
        }
        record.place.api.host = b"forge.example".as_slice().into();
        record.place.api.port = if source.number == 1 { 3000 } else { 3001 };
        if let Some(endpoint) = service.engine.as_ref().unwrap().forge.endpoints.get(&source.number)
            && let skein_io::Addr::Ip(address) = endpoint.address
        {
            service.engine.as_mut().unwrap().forge.names.insert(record.place.api.host.clone(), address.ip()).unwrap();
        }
        keep_forge(&mut service, record);
        let token = if two_forges {
            if source.number == 1 { FIRST_FORGE_TOKEN } else { SECOND_FORGE_TOKEN }
        } else {
            FORGE_TOKEN
        };
        seed_forge_rows(&mut service, source.number, token, &seed);
    }
    service
}

pub mod bundle;
mod checks;
mod clients;
pub mod directory;
pub mod http;
mod server;
pub use server::{answered, header, listening, request, server, server_call, server_head, server_response};

pub fn turn(service: &mut crate::Service) {
    crate::iterate(service, skein_lib::Time::from_nanos(1), FIRST_START_WALL);
    clients::kernel(service);
}
pub fn restart(service: &mut crate::Service) {
    for _ in 0_u32..256 {
        turn(service);
        if !service.work_pending(skein_lib::Time::from_nanos(1)) {
            break;
        }
    }
    assert!(service.engine.as_ref().expect("engine").domain.ready(), "restart ready");
    assert_eq!(service.end(), None);
}
pub fn ready() -> crate::Service {
    let mut service = started();
    restart(&mut service);
    // The operator has read the drafter's start report before these stories begin.
    discard_drafter_notes(service.notes());
    service
}

pub fn discard_drafter_notes(notes: &mut skein_lib::Queue<crate::Note>) {
    for _ in 0..notes.len() {
        let note = notes.pop().expect("counted operator note");
        if let crate::Note::DrafterNotes { .. } = note {
            continue;
        }
        notes.push(note);
    }
}
pub fn period(number: u64) -> temper_engine_domain::Event {
    temper_engine_domain::Event::Party(temper_engine_domain::PartyInput::Period {
        project: 1,
        period: number,
        budget: 100,
        next: None,
    })
}
pub fn get(service: &mut crate::Service, key: jig_domain_core::Key) -> Option<jig_domain_core::Record> {
    let engine = service.engine.as_mut().expect("engine");
    let owner = Token::new(991);
    engine.store.host.ask(jig_protocol_store::Request::Get { owner, key: jig_protocol_store::Get::Jig(key) });
    for _ in 0_u32..engine.store.host.above.len() {
        let event = engine.store.host.above.pop().unwrap();
        if let jig_protocol_store::Event::Got { row, .. } = event {
            return match row {
                Some(jig_protocol_store::Row::Jig(record)) => Some(record),
                None => None,
                Some(jig_protocol_store::Row::Application { .. }) => panic!("jig record"),
            };
        }
        engine.store.host.above.push(event);
    }
    panic!("store get answered")
}

pub fn wire_limits() -> temper_protocol_worker_wire::v1::Limits {
    crate::translate::limits(&temper_limits_fixtures::small()).unwrap()
}
pub fn repository(repository: u32, owner: &[u8], name: &[u8]) -> temper_engine_domain::ForgeRepository {
    temper_engine_domain::ForgeRepository {
        copy: None,
        expected: None,
        prefixes: Box::new([]),
        delivers: false,
        save: Some(b"temper/7/s7".as_slice().into()),
        tag: temper_engine_domain_forge::tag(1, repository),
        provider: skein_forge::api::Repository { forge: 1, repository },
        name: name.into(),
        host: b"forge.example".as_slice().into(),
        owner: owner.into(),
        start: temper_engine_domain::ForgeStart::Base(b"main".as_slice().into()),
        push: Some(b"temper/task-7".as_slice().into()),
        landing: None,
        delivered: None,
        pin: None,
        identity: 1,
    }
}
pub fn assignment_with(repository: temper_engine_domain::ForgeRepository) -> temper_engine_domain::Assignment {
    let settings = engine();
    let task = task_record(7);
    temper_engine_domain::Assignment {
        requester: task.requester,
        confined: false,
        in_work: false,
        charter: 1,
        task: 7,
        attempt: 2,
        conversation: 2,
        identity: jig_protocol_charter::run_identity(&[7; 16], 7, 2),
        live: jig_domain_host::LiveAsk::NONE,
        run: Box::new(temper_engine_domain::RunCharter {
            carried_models: temper_engine_domain::CarriedModels::All,
            revision: 1,
            ended_by: jig_domain_tasks::EndedBy::Result,
            conversation: false,
            sources: Box::new([Some(1)]),
            accounts: Box::new([jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 }]),
            placement: jig_domain_fleet::PlacementConstraint {
                channel: Token::new(1),
                kind: jig_domain_fleet::HostKind::Worker,
            },
            policy: settings.jig.charters[0].policy.clone(),
            contract: task.contract,
            authority: task.authority,
            budget: 20,
        }),
        messages: Box::new([]),
        saved: Box::new([]),
        workstream: 7,
        workspace: temper_engine_domain::ForgeWorkspace {
            repositories: Box::new([repository]),
            ..temper_engine_domain::ForgeWorkspace::default()
        },
        transcript: Box::new([]),
        answered: Box::new([]),
        settled: Box::new([]),
        parts: Box::new([]),
        grants: Box::new([]),
    }
}
pub type FittedAssignment = (temper_engine_domain::Assignment, Box<temper_engine_domain::FittedCharter>);

pub fn fit_assignment(
    assignment: temper_engine_domain::Assignment,
    sections: Box<[temper_engine_domain::BriefSection]>,
    settings: &settings::Engine,
) -> FittedAssignment {
    use temper_engine_domain as root;

    let mut gathered_text_bytes = 0_u64;
    for section in &sections {
        if let root::BriefBody::Text(text) = &section.body {
            gathered_text_bytes = gathered_text_bytes.checked_add(skein_lib::len_u64(text.len())).unwrap();
        }
    }
    let bindings = settings::charter_bindings(&settings.jig);
    let routes = bindings.context_routes.select(&assignment.run, &assignment.grants);
    let charter = root::charter::from_assignment(&assignment, sections);
    let charter = root::charter_fit::fit(charter, &routes, &bindings, assignment_limits(settings).charter_bytes)
        .expect("the synthetic assignment fits");
    (assignment, Box::new(root::FittedCharter { charter, routes, gathered_text_bytes }))
}

pub fn values_with_identity(number: u32, token: &[u8]) -> crate::values::Values {
    let mut values = crate::values::Values::new(2, 4096);
    values.identities = crate::values::Identities::with_capacity(1);
    let mut identity = configured_engine().identities.into_iter().next().unwrap();
    identity.token = Secret::new(token.into());
    let value = crate::translate::identity(&identity, &wire_limits()).unwrap();
    values.identities.put(number, value);
    values
}
pub fn application_grant(account: u32, generation: u64) -> Grant {
    Grant { form: Form::Application, account, generation, valid: skein_lib::Duration::from_secs(30) }
}
pub fn decoded_identity(value: &Secret) -> temper_protocol_worker_wire::v1::Identity {
    temper_protocol_worker_wire::v1::Identity::decode(&wire_limits(), &mut skein_lib::Reader::new(value.expose()))
        .unwrap()
}

pub fn assignment_limits(settings: &settings::Engine) -> temper_engine_domain::AssignmentLimits {
    limits::assignment(&settings.jig.limits, &settings.limits, settings.agent_charter_bytes)
}

pub fn encoding(settings: &settings::Engine) -> crate::assignment::Encoding {
    let mut entries = skein_lib::List::with_capacity(u32::try_from(settings.jig.llm.endpoints.len()).unwrap());
    for endpoint in &settings.jig.llm.endpoints {
        entries
            .push(smith_protocol_channel::Endpoint {
                name: endpoint.name.clone(),
                number: endpoint.number,
                dialect: endpoint.dialect,
            })
            .unwrap();
    }
    crate::assignment::Encoding {
        limits: wire_limits(),
        endpoints: smith_protocol_channel::Endpoints::new(entries),
        context_routes: crate::assignment::ContextRoutes::configured(&settings.jig.llm.endpoints),
    }
}
pub fn answer(ending: jig_domain_host::Ending) -> jig_domain_host::LinkUp {
    jig_domain_host::LinkUp::Answer {
        run: Token::new(7),
        attempt: Token::new(2),
        answer: jig_domain_host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: 0,
            spent: 0,
            ending,
        },
    }
}

pub fn workers() -> crate::workers::Workers {
    let settings = engine();
    let encoding = encoding(&settings);
    let limits = crate::workers::limits(&settings).unwrap();
    crate::workers::Workers::new(&settings.jig, encoding, forges(), &settings.limits, &limits, settings.schemas)
        .unwrap()
}

pub fn settle_root(
    service: &mut crate::Service,
    delivered: &mut skein_lib::Queue<temper_engine_domain::Delivery>,
) -> Option<FittedAssignment> {
    settle_root_with_party(service, delivered, &mut skein_lib::Queue::uncapped())
}

#[expect(clippy::too_many_lines, reason = "the fixture routes all root outputs exhaustively")]
pub fn settle_root_with_party(
    service: &mut crate::Service,
    delivered: &mut skein_lib::Queue<temper_engine_domain::Delivery>,
    party: &mut skein_lib::Queue<temper_engine_domain::Delivery>,
) -> Option<FittedAssignment> {
    use temper_engine_domain as root;
    let engine = service.engine.as_mut().expect("engine");
    let mut assignment = None;
    for _ in 0_u32..256 {
        if let Some(event) = engine.events.pop() {
            engine.step(event);
        }
        root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        if engine.requests.is_empty() {
            engine.step(root::Event::Resume);
            root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        }
        for _ in 0..engine.requests.len() {
            let request = engine.requests.pop().unwrap();
            match request {
                root::Request::Worker(root::WorkerRequest::Deliver(root::Delivery::Assigned {
                    assignment: run,
                    fitted,
                    ..
                })) => assignment = Some((*run, fitted)),
                // A deferred ask answer is still internal here. Route it back through the
                // domain so that the fixture observes the numbered LinkDown::Asked.
                root::Request::Worker(root::WorkerRequest::Deliver(delivery)) => {
                    if let root::Delivery::Host(host) = &delivery
                        && let root::HostDelivery::Asked { .. } = host.as_ref()
                    {
                        crate::route::request(engine, root::Request::Worker(root::WorkerRequest::Deliver(delivery)));
                    } else {
                        let mut decoded = delivery;
                        if let root::Delivery::Host(host) = decoded {
                            decoded = match crate::tools::send_host(host, engine.env.limits.assignment.message_bytes) {
                                Ok((channel, down)) => root::Delivery::Link { channel, down },
                                Err(host) => root::Delivery::Host(host),
                            };
                        }
                        delivered.push(decoded);
                    }
                }
                root::Request::Party(root::PartyRequest::Deliver(root::Delivery::WebReply { to, reply }))
                    if to == skein_lib::ReplyTo::new(Token::new(31_052)) =>
                {
                    assert_eq!(
                        reply,
                        jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::SettingsChanged { revision: 2 })
                    );
                }
                root::Request::Party(root::PartyRequest::Deliver(delivery)) => party.push(delivery),
                root::Request::Party(_) | root::Request::Start { .. } | root::Request::StartRefused { .. } => {}
                request @ root::Request::Worker(_) => crate::route::request(engine, request),
                request @ (root::Request::Store(_)
                | root::Request::Account(_)
                | root::Request::ToChild(_)
                | root::Request::LimitSettingsCommitted { .. }) => {
                    crate::route::request(engine, request);
                }
                root::Request::Setup { .. }
                | root::Request::ForgeKept(_)
                | root::Request::ForgeGone { .. }
                | root::Request::ChoosePlace { .. }
                | root::Request::BoxGroup { .. }
                | root::Request::PlaygroundActs { .. }
                | root::Request::ResetAct { .. }
                | root::Request::BoxRemove { .. }
                | root::Request::Connect { .. }
                | root::Request::Replace { .. }
                | root::Request::Manifest { .. }
                | root::Request::AdoptAccess { .. }
                | root::Request::WelcomeRepository { .. }
                | root::Request::Reachable { .. }
                | root::Request::LinkStart { .. }
                | root::Request::LinkFinish { .. }
                | root::Request::Install { .. }
                | root::Request::Accept { .. }
                | root::Request::EraseCarried { .. }
                | root::Request::MakingCopied { .. }
                | root::Request::SetUp { .. }
                | root::Request::Bound { .. }
                | root::Request::Forge { .. }
                | root::Request::Busy(_)
                | root::Request::Unsettled(_)
                | root::Request::Restarting { .. }
                | root::Request::LayPlayground(_)
                | root::Request::Drained
                | root::Request::Stop => {
                    panic!("unexpected chat request")
                }
            }
        }
        engine.store.iterate();
        crate::engine::answer(engine);
        if let Some(accounts) = &mut engine.accounts {
            crate::accounts::iterate(
                accounts,
                engine.env.now,
                engine.env.wall,
                &mut engine.values,
                &mut engine.events,
                &mut engine.store,
            );
        }
        engine.domain.reclaim();
        if engine.domain.quiescent() && engine.events.is_empty() && engine.store.idle() {
            return assignment;
        }
    }
    panic!("chat settled");
}
// A restored deployment key over the completed record fixture. Ordinary
// cold-start fixtures stay empty for startup proofs.
pub(super) fn restored_key() -> crate::Service {
    restored_with_key(engine(), completed_store())
}

pub(super) fn restored_with_key(settings: settings::Engine, mut store: crate::store::Store) -> crate::Service {
    use jig_domain_accounts::{Holder, Kind, Stored};
    use jig_protocol_store::{SecretOwner, Secrets};
    use temper_engine_domain::{Record, Write};

    // The completed store can accept the key directly, without a records-fixture reopen.
    let mut writes = skein_lib::List::with_capacity(3);
    for row in [
        Stored::Account {
            list: None,
            number: 1,
            provider: 1,
            holder: Holder::Deployment,
            place: 0,
            uses: None,
            subject: Box::new([]),
            display: Box::new([]),
        },
        Stored::Source { account: 1, number: 0, place: 0, kind: Kind::Key, name: Box::new([]), held: None },
        Stored::Next { number: 2 },
    ] {
        writes.push(Write::Save(Record::Core(jig_domain_core::Record::Accounts(row)))).unwrap();
    }
    commit(&mut store, 1, writes.into_boxed());
    let _later = store.secrets(
        Token::new(crate::tokens::ACCOUNTS),
        Secrets::Replace {
            owner: SecretOwner::Source,
            number: 0,
            value: jig_protocol_store::SecretValue::Key(Secret::new(b"fixture-key".as_slice().into())),
            replaces: None,
        },
    );
    while store.host.above.pop().is_some() {}
    let mut service = start_configured(settings, &[(1, 100)], Some(store), false, false);
    restart(&mut service);
    service
}

pub fn signed_worker() -> crate::Service {
    signed_worker_on(Token::new(7))
}
fn signed_worker_on(channel: Token) -> crate::Service {
    let mut service = restored_key();
    sign_in_worker(&mut service, channel);
    service
}

pub(super) fn sign_in_worker(service: &mut crate::Service, channel: Token) {
    use temper_engine_domain as root;
    service.engine.as_mut().expect("engine").step(root::Event::Party(root::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: skein_lib::ReplyTo::new(Token::new(100)),
        identity: jig_domain_people::Identity {
            key: jig_domain_people::IdentityKey { provider: 1, subject: b"owner-a".as_slice().into() },
            login: b"owner".as_slice().into(),
            name: b"Owner".as_slice().into(),
        },
    }));
    settle_root(service, &mut skein_lib::Queue::with_capacity(32));
    // These stories exercise running work with the old fixture's run ceiling.
    // Keep stock at startup, then change the setting through the service's party path.
    let settings = engine();
    let mut rules = settings.jig.rules;
    rules.maximum_run_spend = 100;
    service.engine.as_mut().expect("engine").step(root::Event::Party({
        let change = Box::new(jig_domain_core::settings::Change {
            against: 1,
            items: Box::new([jig_domain_core::settings::Item {
                setting: jig_domain_core::settings::Setting::Rules,
                edit: jig_domain_core::settings::Edit::Set(jig_domain_core::settings::Value::Rules(Box::new(rules))),
            }]),
            running: jig_domain_core::settings::Running::Stays,
        });
        root::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: skein_lib::ReplyTo::new(Token::new(31_052)),
                    sign_in: 1,
                    key: [52; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [52; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::default(),
        }
    }));
    settle_root(service, &mut skein_lib::Queue::with_capacity(32));
    service.engine.as_mut().expect("engine").step(root::Event::Worker(root::WorkerInput::Link {
        channel,
        link: root::Link::Hello {
            worker: 0,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                slots: 1,
                stop_bound: skein_lib::Duration::from_millis(100),
                workstreams: Box::new([]),
                hosting: Box::new([]),
                bounds: Bounds {
                    program_endpoints: Box::new([]),
                    endpoints: Box::new([EndpointBound { endpoint: 1, window: 8192, output: 1024 }]),
                    turns: 800,
                    spend: 1000,
                    time: skein_lib::Duration::from_secs(28_800),
                    waiting: skein_lib::Duration::from_secs(60),
                    checks: skein_lib::Duration::from_secs(1),
                    message_bytes: 512,
                    inbox: 8,
                    unacknowledged: 32,
                    reply_bytes: None,
                },
            },
        },
    }));
    settle_root(service, &mut skein_lib::Queue::with_capacity(32));
    service.engine.as_mut().expect("engine").step(root::Event::Worker(root::WorkerInput::Link {
        channel,
        link: root::Link::Up { up: host::LinkUp::Logins { logins: Box::new([]) }, parts: root::Parts::none() },
    }));
    settle_root(service, &mut skein_lib::Queue::with_capacity(32));
}
pub fn claimed_chat() -> (crate::Service, temper_engine_domain::Assignment) {
    claimed_chat_on(Token::new(7))
}
pub fn claimed_chat_on(channel: Token) -> (crate::Service, temper_engine_domain::Assignment) {
    let (service, (assignment, _)) = fitted_chat_on(channel);
    (service, assignment)
}

pub(super) fn fitted_chat_on(channel: Token) -> (crate::Service, FittedAssignment) {
    let mut service = signed_worker_on(channel);
    let run = claim_chat(&mut service);
    (service, run)
}

pub(super) fn claim_chat(service: &mut crate::Service) -> FittedAssignment {
    claim_chat_with_words(service, b"question")
}

pub(super) fn claim_chat_with_words(service: &mut crate::Service, words: &[u8]) -> FittedAssignment {
    use temper_engine_domain as root;
    service.engine.as_mut().expect("engine").step(root::Event::Party(root::PartyInput::Act {
        act: Box::new({
            let intent = chat(1, words);
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: skein_lib::ReplyTo::new(Token::new(101)),
                    sign_in: 1,
                    key: [31; 16],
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
    settle_root(service, &mut skein_lib::Queue::with_capacity(32)).expect("chat assigned")
}

pub use temper_worker_service_fixtures::{AGENT_JSON, agent, worker_agent};

pub fn clients() -> crate::clients::Clients {
    let engine = engine();
    crate::clients::Clients::new(
        &jig_protocol_config::Directories::working(),
        &engine.jig,
        &engine.clients,
        &seeds(),
        &engine.limits,
        None,
        None,
        &[],
    )
    .unwrap()
}
mod startup;
pub use startup::{APPLICATION, Json, demo, demo_service, document, files, value};
pub fn forge_runtime() -> skein_lib::List<crate::ForgeRuntime> {
    let mut runtime = skein_lib::List::with_capacity(1);
    runtime
        .push(crate::ForgeRuntime {
            log_family: None,
            log_origins: skein_lib::List::with_capacity(0),
            number: 1,
            address: core::net::SocketAddr::from(([127, 0, 0, 1], 3000)),
            transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
        })
        .unwrap();
    runtime
}
mod forge;
pub use forge::{ForgeFace, hook};

pub fn people_member(words: &[u8], spend: u64) -> jig_domain_people::Member {
    use jig_domain_people as people;
    people::Member {
        cadence: None,
        charter: None,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        executor: people::TaskExecutor::Agent { charter: 17 },
        words: words.into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
        budget: people::Budget::Named,
        deadline: people::Deadline::Named,
        named: Box::new([]),
        contract: people::Contract::Report { words: 16 },
        authority: people::Authority {
            tools: 0,
            models: None,
            grants: Box::new([]),
            delegation: people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            spend,
            deadline: None,
            notes: 0,
            note_resources: Box::new([]),
        },
        wake: Some(people::WakePolicy {
            words: people::WakeRule::Immediate,
            notices: people::WakeRule::Never,
            news: people::WakeRule::Never,
            results: people::ResultsWake::Never,
            questions: false,
            answers: false,
            timers: false,
        }),
        dependencies: Box::new([]),
        tracked: None,
        label: 0,
        flags: people::Flags::PLAIN,
        llm: None,
    }
}

pub fn chat(project: u32, words: &[u8]) -> jig_domain_people::PartyIntent {
    use jig_domain_people as people;
    let mut member = people_member(words, 0);
    member.budget = people::Budget::AsAllowed { cap: None };
    member.authority.tools = 1;
    member.authority.notes = 0;
    member.contract = people::Contract::Report { words: 32 };
    member.flags = people::Flags {
        ended_by: people::EndedBy::Result,
        conversation: true,
        listed: false,
        retention: people::Retention::Kept,
    };
    member.label = 1;
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(project),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
    )
}

// Public setup configuration only; the transport story never runs these binaries.
pub fn owned_setup(forge: u16) -> settings::Setup {
    use temper_forge_setup::setup::{Account, Entry, Fetch, Mode, Owned};
    settings::Setup {
        entry: Entry {
            forge,
            directory: b"/data/forge".as_slice().into(),
            bot: Account { login: b"temper".as_slice().into(), email: b"temper@example.test".as_slice().into() },
            asked: true,
            mode: Mode::Owned(Owned {
                public: None,
                fetch: Fetch { forgejo: false, runner: false, mirror: None },
                forgejo: b"/bin/forgejo".as_slice().into(),
                runner: None,
                listen: ([127, 0, 0, 1], 9).into(),
                person: Account { login: b"owner".as_slice().into(), email: b"owner@example.test".as_slice().into() },
            }),
        },
        handover: None,
    }
}

#[expect(clippy::disallowed_macros, reason = "test fixture supplies unique numbered project names")]
fn project_name(number: u32) -> Box<str> {
    alloc::format!("project-{number}").into_boxed_str()
}

/// Seed low application rows with Keep and carried rows through the store's allocator.
pub fn application_request(number: u64, value: Secret) -> jig_protocol_store::Secrets {
    if number >= temper_protocol_records::CARRIED {
        jig_protocol_store::Secrets::Carry { kind: jig_protocol_store::CarriedKind::Value, value }
    } else {
        jig_protocol_store::Secrets::Keep {
            owner: jig_protocol_store::SecretOwner::Application,
            number,
            value: jig_protocol_store::SecretValue::Application(value),
        }
    }
}

/// Reopen a fixture's durable maps as a fresh process, including a fresh mark gate.
pub fn reopened_store(mut store: crate::store::Store, root: &temper_engine_domain::Limits) -> crate::store::Store {
    let settings = engine();
    let models = jig_protocol_config::core(&settings.jig, [7; 16], 7).settings.models;
    let profile = settings.jig.limits.store;
    let checked = match &store.fixture_admission {
        Some(admission) if admission.root == *root && admission.profile == profile => admission.checked,
        Some(_) | None => crate::store::limits(root, &root.forge, &profile).expect("fixture store limits"),
    };
    store.fixture_admission = Some(Box::new(StoreAdmission { root: *root, profile, checked }));
    let maps = store.host.component.into_stores();
    store.host.component = jig_protocol_store::Store::over(
        &checked,
        temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).expect("fixture families"),
        &models,
        maps,
    );
    assert!(store.host.component.wires(&crate::store::WIRES));
    store.prepared_schemas(prepared_schemas());
    store.host.ask(jig_protocol_store::Request::Open {
        purpose: jig_protocol_store::Purpose::Serve,
        owner: OWNER,
        root: jig_protocol_store::Root { token: OWNER, fd: skein_io::kernel::Fd::new(1) },
        installation: seeds().installation,
    });
    let Some(jig_protocol_store::Event::Opened { pending: false, .. }) = store.host.above.pop() else {
        panic!("reopened fixture")
    };
    // These fixture handoffs do not consume census reports.
    let Some(jig_protocol_store::Event::Census { .. }) = store.host.above.pop() else { panic!("opened census") };
    store.secret_requests = 0;
    store.forge_loads = skein_lib::List::with_capacity(128);
    store
}

pub fn mark_store(store: &mut crate::store::Store) {
    if store.host.mark_durable() {
        return;
    }
    commit(store, 1, Box::new([temper_engine_domain::Write::Wires]));
    let Some(jig_protocol_store::Event::Committed { .. }) = store.host.above.pop() else {
        panic!("fixture start mark")
    };
}
pub fn marked_store() -> crate::store::Store {
    let mut store = memory_store();
    mark_store(&mut store);
    store
}

pub fn restarting_from(previous: crate::engine::Engine) -> crate::Service {
    let reopened = reopened_store(previous.store, &previous.env.limits);
    start_with_store(&[(1, 100)], Some(reopened))
}

/// Admit a runtime forge through the root's kept-record request.
pub fn keep_forge(service: &mut crate::Service, record: temper_engine_domain_forge::ForgeRecord) {
    let engine = service.engine.as_mut().expect("engine");
    restore_forge(engine, record.clone());
    crate::route::request(engine, temper_engine_domain::Request::ForgeKept(Box::new(record)));
}
pub fn restore_forge(engine: &mut crate::engine::Engine, record: temper_engine_domain_forge::ForgeRecord) {
    temper_engine_domain::step(
        &mut engine.domain,
        &engine.env,
        temper_engine_domain::Event::Restart { pending: engine.store.pending_generation },
    );
    temper_engine_domain::step(
        &mut engine.domain,
        &engine.env,
        temper_engine_domain::Event::Forge(Box::new(temper_engine_domain_forge::Event::Restore {
            record: temper_engine_domain_forge::Stored::Forge(record),
        })),
    );
}
/// A connected fixture forge, with no access in the document.
pub fn forge_record(number: u16) -> temper_engine_domain_forge::ForgeRecord {
    use temper_engine_domain_forge as forge;
    forge::ForgeRecord {
        person: None,
        git_program: None,
        link_client: None,
        number,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Connected,
        state: forge::ForgeState::Kept,
        place: forge::Place {
            api: forge::Address {
                host: b"forge.example".as_slice().into(),
                port: if number == 1 { 3000 } else { 3001 },
                tls: None,
            },
            git: b"https://forge.example".as_slice().into(),
            web: None,
        },
        bot: forge::Bot {
            login: b"temper".as_slice().into(),
            name: b"temper".as_slice().into(),
            email: b"temper@forge.example".as_slice().into(),
        },
        read_only: false,
        asked: false,
        first: None,
    }
}

/// Runtime fixture inputs, translated into kept records before the service is driven.
#[derive(Debug)]
pub struct ConfiguredEngine {
    pub engine: settings::Engine,
    pub forges: Box<[settings::Forge]>,
    pub identities: Box<[settings::Identity]>,
    pub setup: Box<[settings::Setup]>,
    /// Forges whose setup host must supply records before connecting.
    pub without_records: Box<[u16]>,
}
impl core::ops::Deref for ConfiguredEngine {
    type Target = settings::Engine;
    fn deref(&self) -> &Self::Target {
        &self.engine
    }
}
impl core::ops::DerefMut for ConfiguredEngine {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.engine
    }
}
pub fn configured_engine() -> ConfiguredEngine {
    ConfiguredEngine {
        engine: engine(),
        forges: forges(),
        setup: Box::new([]),
        without_records: Box::new([]),
        identities: Box::new([settings::Identity {
            number: 1,
            forge: 1,
            token: Secret::new(FORGE_GIT_TOKEN.into()),
            login: b"temper".as_slice().into(),
            author: settings::Author {
                name: b"temper".as_slice().into(),
                email: b"temper@forge.example".as_slice().into(),
            },
        }]),
    }
}
pub fn configured_endpoints(
    config: &ConfiguredEngine,
    runtime: skein_lib::List<crate::ForgeRuntime>,
) -> Result<skein_forge_connection::Settings, jig_protocol_config::Problems> {
    let mut found = jig_protocol_config::Problems::empty();
    crate::forge::settings(&config.forges, runtime, config.webhooks.clone(), &mut found).ok_or(found)
}
/// Make all fixture forges through `ForgeKept`; access lives in its secret rows.
pub fn configured_service(
    config: ConfiguredEngine,
    seeds: &settings::Seeds,
    accounts: Option<crate::AccountsRuntime>,
    runtime: skein_lib::List<crate::ForgeRuntime>,
) -> Result<crate::Service, jig_protocol_config::Problems> {
    configured_service_with_store(config, seeds, accounts, runtime, None)
}
pub(crate) fn configured_service_with_store(
    config: ConfiguredEngine,
    seeds: &settings::Seeds,
    accounts: Option<crate::AccountsRuntime>,
    runtime: skein_lib::List<crate::ForgeRuntime>,
    store: Option<crate::store::Store>,
) -> Result<crate::Service, jig_protocol_config::Problems> {
    let endpoints = configured_endpoints(&config, runtime)?;
    match store {
        Some(store) => configured_prepared_with_store(config, seeds, accounts, endpoints, None, Some(store)),
        None => configured_prepared(config, seeds, accounts, endpoints, None),
    }
}
pub fn configured_prepared(
    config: ConfiguredEngine,
    seeds: &settings::Seeds,
    accounts: Option<crate::AccountsRuntime>,
    endpoints: skein_forge_connection::Settings,
    box_bytes: Option<u32>,
) -> Result<crate::Service, jig_protocol_config::Problems> {
    configured_prepared_with_store(config, seeds, accounts, endpoints, box_bytes, None)
}
pub(crate) fn setup_machine(engine: &mut settings::Engine, entries: &[settings::Setup]) {
    use temper_forge_setup::{
        machine::{FakeMachine, OwnedMachine},
        setup_file::SetupFile,
    };
    let mut files = skein_lib::List::uncapped();
    for (forge, file) in &engine.setups {
        files.push((*forge, file.clone())).unwrap();
    }
    for setup in entries {
        let mut present = false;
        for (forge, _) in &engine.setups {
            present |= *forge == setup.entry.forge;
        }
        if present {
            continue;
        }
        let file = match &setup.entry.mode {
            temper_forge_setup::setup::Mode::Owned(owned) => SetupFile::Owned(OwnedMachine {
                sign_in: None,
                listen: owned.listen,
                remote: b"http://127.0.0.1:9".as_slice().into(),
                person: owned.person.clone(),
                public: owned.public.clone(),
                fetch: owned.fetch.clone(),
                forgejo: owned.forgejo.clone(),
                runner: owned.runner.clone(),
            }),
            temper_forge_setup::setup::Mode::Fake(fake) => SetupFile::Fake(FakeMachine {
                listen: fake.listen,
                remote: b"http://127.0.0.1:9".as_slice().into(),
                git: fake.git.clone(),
            }),
            temper_forge_setup::setup::Mode::Managed { .. } => continue,
        };
        files.push((setup.entry.forge, file)).unwrap();
    }
    engine.setups = files.into_boxed();
}
pub(crate) fn configured_prepared_with_store(
    mut config: ConfiguredEngine,
    seeds: &settings::Seeds,
    accounts: Option<crate::AccountsRuntime>,
    endpoints: skein_forge_connection::Settings,
    box_bytes: Option<u32>,
    store: Option<crate::store::Store>,
) -> Result<crate::Service, jig_protocol_config::Problems> {
    use temper_engine_domain_forge as domain;
    setup_machine(&mut config.engine, &config.setup);
    let io = config.engine.jig.limits.io;
    let root = limits::engine(&config.engine.jig.limits, &config.engine.limits).unwrap();
    let seed = ForgeSeed::new(&root, &config.engine.jig);
    let empty = crate::forge::prepare(&config.engine, skein_lib::List::with_capacity(0))?;
    let mut service = crate::Service::prepared(config.engine, seeds, accounts, empty, io, box_bytes, None)?;
    service.engine.as_mut().unwrap().store = match store {
        Some(store) => store,
        None => records_store(),
    };
    for endpoint in endpoints.forges.into_boxed() {
        let engine = service.engine.as_mut().unwrap();
        if let skein_io::Addr::Ip(address) = endpoint.address {
            for source in &config.forges {
                if source.number == endpoint.number
                    && address != crate::forge::HELD_ADDRESS
                    && let jig_protocol_config::Address::Host { name, .. } = &source.api
                {
                    engine.forge.names.insert(name.clone(), address.ip()).unwrap();
                }
            }
        }
        engine.forge.endpoints.insert(endpoint.number, endpoint).unwrap();
    }
    let retained = load(&mut service.engine.as_mut().unwrap().store, temper_engine_domain::Range::Forge);
    for source in config.forges {
        let record = configured_forge(&source, &config.identities, &config.setup);
        let engine = service.engine.as_mut().unwrap();
        let mut ended = false;
        for row in &retained {
            if let temper_engine_domain::Record::Forge { row } = row
                && let domain::Stored::Forge(retained) = row.as_ref()
                && retained.number == record.number
                && retained.state != domain::ForgeState::Kept
            {
                ended = true;
            }
        }
        if !ended {
            commit(
                &mut engine.store,
                1,
                Box::new([temper_engine_domain::Write::Save(temper_engine_domain::Record::Forge {
                    row: Box::new(domain::Stored::Forge(record.clone())),
                })]),
            );
            assert!(engine.store.host.above.pop().is_some());
        }
        keep_forge(&mut service, record);
        service.engine.as_mut().unwrap().setup.fixture_locals(&config.setup);
        if !config.without_records.contains(&source.number) && source.kind == settings::Kind::Forgejo {
            seed_forge_rows(&mut service, source.number, FORGE_TOKEN, &seed);
        }
    }
    Ok(service)
}

pub(crate) fn configured_forge(
    source: &settings::Forge,
    identities: &[settings::Identity],
    setups: &[settings::Setup],
) -> temper_engine_domain_forge::ForgeRecord {
    use temper_engine_domain_forge as domain;
    let mut record = forge_record(source.number);
    record.kind = match source.kind {
        settings::Kind::Forgejo => domain::Kind::Forgejo,
        settings::Kind::GitHub => domain::Kind::GitHub,
    };
    record.place = domain::Place {
        api: match &source.api {
            jig_protocol_config::Address::Host { name, port } => {
                domain::Address { host: name.clone(), port: *port, tls: None }
            }
            jig_protocol_config::Address::Addr(skein_io::Addr::Ip(address)) => {
                domain::Address { host: crate::system::socket_host(*address), port: address.port(), tls: None }
            }
            jig_protocol_config::Address::Addr(skein_io::Addr::InProcess(_)) => panic!("fixture IP"),
        },
        git: source.git.clone(),
        web: source.web.clone(),
    };
    record.place.api.tls = match &source.transport {
        settings::Transport::Plaintext => None,
        settings::Transport::Tls { server_name, .. } => Some(server_name.clone()),
    };
    record.read_only = source.app_read_only;
    for identity in identities {
        if identity.number != source.identity {
            continue;
        }
        record.bot = domain::Bot {
            login: identity.login.clone(),
            name: identity.author.name.clone(),
            email: identity.author.email.clone(),
        };
    }
    if record.kind == domain::Kind::GitHub && record.bot.login.is_empty() {
        record.bot = domain::Bot {
            login: b"x-access-token".as_slice().into(),
            name: b"app-fixture[bot]".as_slice().into(),
            email: b"9+app-fixture[bot]@users.noreply.github.com".as_slice().into(),
        };
    }
    for setup in setups {
        if setup.entry.forge == source.number {
            record.mode = match setup.entry.mode {
                temper_forge_setup::setup::Mode::Owned(_) => domain::Mode::Owned,
                temper_forge_setup::setup::Mode::Fake(_) => domain::Mode::Fake,
                temper_forge_setup::setup::Mode::Managed { .. } => domain::Mode::Managed,
            };
            record.bot.login = setup.entry.bot.login.clone();
            record.bot.email = setup.entry.bot.email.clone();
            record.asked = setup.entry.asked;
        }
    }
    record
}

/// Store inputs for fixture secrets.
#[derive(Debug)]
struct ForgeSeed {
    checked: jig_protocol_store::Checked,
    application: jig_protocol_store::sizes::Application,
    models: Box<[jig_domain_core::Model]>,
}
impl ForgeSeed {
    fn new(root: &temper_engine_domain::Limits, config: &jig_protocol_config::Engine) -> Self {
        Self {
            checked: crate::store::admit(root, &root.forge, &config.limits.store, None)
                .expect("fixture store admission"),
            application: temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).unwrap(),
            models: jig_protocol_config::core(config, [7; 16], 7).settings.models,
        }
    }
    fn component(&self, maps: jig_protocol_store::Stores) -> jig_protocol_store::Store {
        jig_protocol_store::Store::over(&self.checked, self.application, &self.models, maps)
    }
    fn empty(&self) -> jig_protocol_store::Store {
        let limits = self.checked.limits();
        self.component(jig_protocol_store::Stores {
            store: skein_kv::Store::memory(&limits.store),
            secrets: skein_kv::Store::memory(&limits.secrets),
        })
    }
}

fn seed_forge_rows(service: &mut crate::Service, forge: u16, token: &[u8], seed: &ForgeSeed) {
    use temper_protocol_records as records;
    let engine = service.engine.as_mut().unwrap();
    // Directory-admission fixtures reach the store before any forge can connect.
    if !engine.store.opened {
        return;
    }
    let api = match engine.workers.forges.get(forge) {
        Some(source) => source.api.clone(),
        None => {
            let mut api = None;
            for record in &engine.forge_records.pending {
                if record.number == forge {
                    api = Some(jig_protocol_config::Address::Host {
                        name: record.place.api.host.clone(),
                        port: record.place.api.port,
                    });
                    break;
                }
            }
            api.expect("fixture forge record")
        }
    };
    let origin = forge_records::origin(skein_forge_connection::settings::Kind::Forgejo, &api).encode();
    let secret_requests = engine.store.secret_requests;
    let original = if engine.store.host.mark_durable() {
        None
    } else {
        // Seed secrets through Keep without changing the main store's startup state.
        let component = core::mem::replace(&mut engine.store.host.component, seed.empty());
        let mut maps = component.into_stores();
        open_seeded(&mut engine.store);
        mark_store(&mut engine.store);
        exchange_secrets(&mut engine.store, &mut maps.secrets, seed);
        Some(maps)
    };
    for (item, bytes) in [
        (records::Item::Origin, origin.as_ref()),
        (records::Item::User, 42_u64.to_le_bytes().as_slice()),
        (records::Item::ApiToken, token),
        (records::Item::GitToken, FORGE_GIT_TOKEN),
    ] {
        let number = records::number(forge, item);
        let value = Secret::new(records::encode(item, bytes).unwrap().into_boxed_slice());
        engine.forge_records.rows.push(number, value.clone(), temper_limits_fixtures::small().records.value_bytes);
        assert!(engine.store.secrets(Token::new(999), application_request(number, value)).is_none());
        assert!(engine.store.host.above.pop().is_some());
    }
    if let Some(mut maps) = original {
        exchange_secrets(&mut engine.store, &mut maps.secrets, seed);
        engine.store.host.component = seed.component(maps);
        open_seeded(&mut engine.store);
        engine.store.secret_requests = secret_requests;
    }
}

/// Exchange only secrets, preserving the main store's durable start state.
fn exchange_secrets(store: &mut crate::store::Store, secrets: &mut skein_kv::Store, seed: &ForgeSeed) {
    let component = core::mem::replace(&mut store.host.component, seed.empty());
    let mut maps = component.into_stores();
    core::mem::swap(&mut maps.secrets, secrets);
    store.host.component = seed.component(maps);
    open_seeded(store);
}
fn open_seeded(store: &mut crate::store::Store) {
    assert!(store.host.component.wires(&crate::store::WIRES));
    store.prepared_schemas(prepared_schemas());
    store.host.ask(jig_protocol_store::Request::Open {
        purpose: jig_protocol_store::Purpose::Serve,
        owner: OWNER,
        root: jig_protocol_store::Root { token: OWNER, fd: skein_io::kernel::Fd::new(1) },
        installation: seeds().installation,
    });
    let Some(jig_protocol_store::Event::Opened { .. }) = store.host.above.pop() else {
        panic!("seeded fixture reopened")
    };
    // These fixture handoffs do not consume census reports.
    let Some(jig_protocol_store::Event::Census { .. }) = store.host.above.pop() else { panic!("opened census") };
}

/// Replace the fake durable store while retaining the fixture's kept forge records.
pub fn replace_store(service: &mut crate::Service, mut store: crate::store::Store) {
    let engine = service.engine.as_mut().unwrap();
    let rows = load(&mut engine.store, temper_engine_domain::Range::Forge);
    let target_rows = load(&mut store, temper_engine_domain::Range::Forge);
    let mut writes = skein_lib::List::with_capacity(u32::try_from(rows.len()).unwrap());
    for row in rows {
        if let temper_engine_domain::Record::Forge { row } = row
            && let temper_engine_domain_forge::Stored::Forge(record) = *row
        {
            let mut ended = false;
            for target in &target_rows {
                if let temper_engine_domain::Record::Forge { row } = target
                    && let temper_engine_domain_forge::Stored::Forge(target) = row.as_ref()
                    && target.number == record.number
                    && target.state != temper_engine_domain_forge::ForgeState::Kept
                {
                    ended = true;
                }
            }
            if ended {
                continue;
            }
            writes
                .push(temper_engine_domain::Write::Save(temper_engine_domain::Record::Forge {
                    row: Box::new(temper_engine_domain_forge::Stored::Forge(record)),
                }))
                .unwrap();
        }
    }
    if !writes.is_empty() {
        commit(&mut store, 1, writes.into_boxed());
        assert!(store.host.above.pop().is_some());
    }
    engine.store = store;
}

pub fn checked_endpoints(
    config: &ConfiguredEngine,
    runtime: skein_lib::List<crate::ForgeRuntime>,
) -> Result<skein_forge_connection::Settings, jig_protocol_config::Problems> {
    let settings = configured_endpoints(config, runtime)?;
    if let Err(why) = skein_forge_connection::limits::check(
        &config.limits.forge_component,
        &crate::forge::shared(&config.limits, &config.jig.limits.io),
        &settings,
    ) {
        let mut problems = jig_protocol_config::Problems::empty();
        crate::forge::problems(crate::forge::indexed(why, &config.forges), &mut problems);
        return Err(problems);
    }
    Ok(settings)
}

/// Send a carried forge request through the authenticated client bytes.
pub fn forge_connecting(
    service: &mut crate::Service,
    bearer: &[u8],
    key: u8,
    request: temper_client_protocol_wire::v1::Request,
    bundle: Secret,
) {
    let answer = carried_forge_answer(service, bearer, key, request, bundle);
    assert_eq!(answer, temper_client_protocol_wire::v1::Outcome::Connecting);
}

pub fn carried_forge_answer(
    service: &mut crate::Service,
    bearer: &[u8],
    key: u8,
    request: temper_client_protocol_wire::v1::Request,
    bundle: Secret,
) -> temper_client_protocol_wire::v1::Outcome {
    use jig_client_protocol_wire as j;
    use skein_lib::Reader;
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let record = wire::requesting(&w::Requesting { request });
    let engine = service.engine.as_mut().unwrap();
    let family = j::FamilyRequest { scope: j::Scope::Deployment, record };
    let mut bytes = skein_lib::Writer::new(
        usize::try_from(family.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    family.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let keyed = j::Keyed {
        key: [key; 16],
        owner: j::Owner::Family(j::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        request: bytes.finish(),
        value: Some(bundle),
    };
    let mut bytes = skein_lib::Writer::new(
        usize::try_from(keyed.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    keyed.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let mut peer = http::Peer::new(engine, b"POST", b"/jig/v1/request", &bytes.finish(), Some(bearer));
    peer.pump(engine, true);
    let at = skein_lib::bytes::find(peer.received(), b"\r\n\r\n").unwrap().checked_add(4).unwrap();
    let j::KeyedAnswer::FinalAnswer(answer) =
        j::KeyedAnswer::decode(&engine.clients.env.limits.wire, &mut Reader::new(&peer.received()[at..])).unwrap()
    else {
        panic!("family terminal")
    };
    w::Answer::decode(&w::CEILINGS, &mut Reader::new(answer.record.as_ref())).unwrap().outcome
}

mod kernel;
pub use kernel::Kernel;

pub use startup::engine_part;
