//! Configuration values and committed overrides.
use temper_service::stock;

use crate::support;
use std::path::{Path, PathBuf};
use support::configuration_fixture::DOCUMENT;
use temper_agent_fixtures::agent_edit_refusal;
use temper_box_shell::directories::jig_directories;
use temper_client_protocol_wire::v1::Record as CodecRecord;
use temper_config_shell::{FILE, Programs};

mod creating;
mod turn_landing;

#[test]
fn an_agent_edit_cannot_change_the_programs_directory() {
    let data = Path::new("/fixture/data");
    let start = support::configuration::start(&support::configuration::file(), temper_config_shell::Shape::Standalone);
    let providers = temper_service::stock::providers();
    let mut agent = temper_agent_fixtures::with_figures(&start, &temper_service::stock::agents(), data, &providers);
    let programs = Programs::default();
    assert_endpoint_and_profile_edits_are_not_refused(&start, agent.clone(), data, &programs);
    agent["programs"]["claude_code"]["directory"] = "/fixture/live-logins".into();
    let refusal = agent_edit_refusal(&start, &agent, data, &programs).expect("programs directory edit is refused");
    assert_eq!(
        refusal,
        format!(
            "agent edit: programs.claude_code.directory: the box does not take this from the agent; give {FILE}'s [programs] directory"
        ),
    );
}

#[test]
fn an_agent_edit_cannot_change_the_environment() {
    let data = Path::new("/fixture/data");
    let mut file = support::configuration::file();
    file.environment.push(("FIXTURE".into(), "from-file".into()));
    let start = support::configuration::start(&file, temper_config_shell::Shape::Standalone);
    let providers = temper_service::stock::providers();
    let mut agent = temper_agent_fixtures::with_figures(&start, &temper_service::stock::agents(), data, &providers);
    let programs = Programs::default();
    assert_endpoint_and_profile_edits_are_not_refused(&start, agent.clone(), data, &programs);
    agent["environment"][0]["value"] = "from-agent".into();
    let refusal = agent_edit_refusal(&start, &agent, data, &programs).expect("environment value edit is refused");
    assert_eq!(
        refusal,
        format!(
            "agent edit: environment[0].value: the box does not take this from the agent; give {FILE}'s [environment]"
        ),
    );
}

fn assert_endpoint_and_profile_edits_are_not_refused(
    start: &serde_json::Value,
    mut agent: serde_json::Value,
    data: &Path,
    programs: &Programs,
) {
    agent["endpoints"][0]["address"] = "127.0.0.1:19001".into();
    agent["profile"]["policy"]["max_turns"] = 5.into();
    assert_eq!(agent_edit_refusal(start, &agent, data, programs), None);
}

#[test]
fn the_terminal_adds_the_launchpads_room_to_the_browsers() {
    // The launchpad's room (temper/docs/design/client/tui/pages/launchpad.md, 2).
    const LAUNCHPAD: u32 = 17;
    let mut web = temper_client_shell_web::limits::client();
    let terminal = temper_client_domain::Limits {
        kept: temper_client_domain::KeptChats::NONE,
        ..temper_client_shell_terminal::limits::native().client
    };
    web.launchpad += LAUNCHPAD;
    web.client.domain.watches += LAUNCHPAD;
    web.client.domain.handles += LAUNCHPAD;
    assert_eq!(web, terminal, "all other client bounds match");
}

#[test]
fn the_owned_example_fits_the_native_client() {
    let value: serde_json::Value = serde_json::from_slice(support::owned::EXAMPLE).expect("owned example JSON");
    let bytes = serde_json::to_vec(&value["engine"]).expect("engine JSON");
    let document = jig_protocol_config::document(&bytes, &DOCUMENT).expect("engine document");
    // Parsing a fixture without a deployment; only its limits are used.
    let mut figures = temper_playground::documents::Configuration::stock(value.clone());
    figures.jig_over("documents.text_bytes", 512);
    figures.jig_over("documents.rows", 2);
    let engine = temper_service::startup::engine_over(
        &document,
        0,
        &jig_protocol_config::Directories::working(),
        &temper_service::stock::Given::Stock,
        &mut figures.jig,
    )
    .expect("engine configuration");
    let native = temper_client_shell_terminal::limits::native().client.client.domain;
    assert!(engine.limits.core.documents.rows <= native.rows);
    assert!(engine.limits.core.documents.lines <= native.rows);
    let paths = engine
        .limits
        .core
        .authority
        .segments
        .max(engine.limits.core.tasks.hold_segments)
        .max(engine.limits.core.tasks.authority_segments);
    assert!(paths <= native.segments);
    assert!(engine.limits.core.documents.text_bytes <= native.text);
    assert!(engine.limits.core.authority.grants <= native.authority);
    assert!(engine.limits.core.tasks.authority_grants <= native.authority);
    assert_owned_limits(&value["engine"]);
}

fn assert_owned_limits(engine: &serde_json::Value) {
    assert!(engine.get("limits").is_none());
    assert!(engine.get("memory_bytes").is_none());
}

#[test]
fn the_retained_cluster_overrides_name_no_charter_documents() {
    // The copy-chat and coder charters, the deployment landing rule, two workers and the agents' policy.
    const ITEMS: usize = 6;
    // The process story fills whole settings from the owner's reads before decoding.
    let overrides: serde_json::Value =
        serde_json::from_slice(support::cluster::SETTINGS).expect("cluster overrides JSON");
    let items = overrides["items"].as_array().expect("cluster setting overrides");
    assert_eq!(items.len(), ITEMS);
    for (index, number) in [(0, 17), (1, 2)] {
        let item = &items[index];
        assert_eq!(item["setting"], serde_json::json!({"kind":"charter","number":number}));
        assert_eq!(item["set"]["documents"], serde_json::json!([]));
    }
}

pub(super) fn process_engine() -> jig_protocol_config::Engine {
    let (_, executors) = stock::counts();
    let mut value = support::configuration(Path::new("/fixture/process"), &support::Forge::Unreached);
    // Forge::Unreached omits Forgejo's overrides; include its whole-authority bounds here.
    value.jig_over("authority.grants", 15);
    value.jig_over("tasks.authority_grants", 15);
    value.jig_over("authority.executors", executors);
    value.jig_over("tasks.executor_kinds", executors);
    value.jig_over("notes.scopes", 18);
    let bytes = serde_json::to_vec(&value["engine"]).expect("engine JSON");
    let document = jig_protocol_config::document(&bytes, &DOCUMENT).expect("engine document");
    // Parsing a fixture without a deployment; only its limits are used.
    temper_service::startup::engine_over(
        &document,
        0,
        &jig_protocol_config::Directories::working(),
        &temper_service::stock::Given::Stock,
        &mut value.jig,
    )
    .expect("engine configuration")
}

#[test]
fn the_process_document_holds_the_agent_after_the_store_restores_stock() {
    use skein_lib::{List, Secret};
    use temper_service::{
        settings::{Files, Seeds},
        startup,
    };

    let root = Path::new("/fixture/process-stock-turn");
    let recipe = support::recipe(root, &support::Forge::Unreached);
    let bytes = &recipe.read_start().document;
    let document = recipe.start_document();
    // Compose stock agents(), not the fixture's pre-serve agents.setting.
    let configuration = serde_json::to_vec(&temper_agent_fixtures::configuration(&document)).expect("stock agent JSON");
    let agent = support::prepare_agent(configuration.into()).agent;
    let directories = jig_directories(&support::configuration::directories(root));
    let named = startup::named(bytes, &directories).expect("named fixture files");
    let mut entries = List::with_capacity(u32::try_from(named.files.len()).expect("file count"));
    for file in named.files {
        entries.push((file.path, Secret::new(Box::new([b'7'; 64])))).expect("named file count");
    }
    let seeds = Seeds {
        first_link: temper_service::settings::FirstLink::Drawn,
        link_secret: None,
        local_secret: None,
        deployment: [7; 16],
        installation: [8; 16],
        seed: 7,
        crypto: Secret::new(Box::new([9; 32])),
    };
    let mut checked = startup::checked_start_with(
        bytes,
        &directories,
        &Files { entries },
        Some(&agent),
        &seeds,
        List::with_capacity(0),
        None,
        &temper_service::stock::Given::Stock,
        None,
        &[],
    )
    .unwrap_or_else(|why| panic!("{}", String::from_utf8_lossy(&startup::lines(&why))));
    let core = checked.engine_mut().jig.limits.core;
    assert_eq!(core.tasks.message_bytes, 106_462);
    assert_eq!(core.people.words, core.tasks.message_bytes);
}

#[test]
fn the_process_workers_figures_follow_the_agents_setting() {
    use temper_client_protocol_wire::v1 as w;

    for (case, forge) in [("forgejo", fixture_forgejo()), ("unreached", support::Forge::Unreached)] {
        let root = PathBuf::from(format!("/fixture/process-worker-figures-{case}"));
        let recipe = support::recipe(&root, &forge);
        let mut document = recipe.start_document();
        let mut providers = recipe.agent_setting().providers.clone();
        let mut agent: serde_json::Value = serde_json::from_slice(&recipe.agent.bytes).expect("prospective agent JSON");
        let directories = jig_directories(&support::configuration::directories(&root));
        for payload in [63_740, 8192] {
            agent["profile"]["declared"]["tool_payload"] = payload.into();
            let setting = temper_agent_fixtures::compose_setting_in(
                &mut document,
                &agent,
                &providers,
                &root,
                &recipe.read_start().file.programs,
            );
            let setting_bytes = setting.bytes();
            providers = setting.providers;
            let agents = w::AgentFigures::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&setting_bytes))
                .expect("agents figures");
            let document = serde_json::to_vec(&document).expect("deployment JSON");
            let part = temper_service::startup::box_worker(
                &document,
                &directories,
                &temper_service::stock::Given::Stock,
                &agents,
                Some(4),
                &[],
            )
            .expect("box composition")
            .expect("box worker");
            let bytes = temper_worker_shell::agent::figures::configuration(
                part.figures.as_ref().expect("composed figures"),
                None,
                &root,
                &[],
            )
            .expect("agent document");
            let agent = support::prepare_agent(bytes).agent;
            // A smaller agent also needs a smaller temper-limits tool_payload;
            // otherwise the engine's stock payload wins the carrier maximum.
            let (jig, own) = temper_service::limits::base(
                temper_service::limits::stock().live_goals,
                payload,
                temper_service_core::derived::Sources::agent(&agent.declaration()),
            )
            .expect("derived engine figures");
            assert_eq!(jig.core.people.words, payload - 2);
            let part = temper_service::startup::box_worker_with_limits(
                &document,
                &directories,
                &temper_service::stock::Given::Stock,
                &agents,
                Some(4),
                &[],
                Some(&agent.declaration()),
                (&jig, &own),
            )
            .expect("derived box composition")
            .expect("box worker");
            let limits = temper_service::worker_settings::root_limits(&part.worker, &agent, &part.limits);
            let mut problems = temper_worker_service::startup::Problems::empty();
            temper_worker_service::startup::worker::worker(&limits, &mut problems);
            assert!(
                problems.is_empty(),
                "{case}, payload {payload}: {}",
                String::from_utf8_lossy(&temper_worker_service::startup::lines(&problems))
            );
        }
    }
}

pub(super) fn fixture_forgejo() -> support::Forge<'static> {
    support::Forge::Throwaway {
        forgejo: Path::new("/fixture/forgejo"),
        api: "127.0.0.1:3000".parse().expect("fixture forge"),
        git: "http://127.0.0.1:3000/".into(),
    }
}

#[test]
fn the_native_forge_fixture_fits_its_store() {
    let recipe = support::recipe(Path::new("/fixture/native-forge-store"), &fixture_forgejo());
    let store = temper_service::startup::store_limits_with_limits(
        &recipe.read_start().document,
        &jig_protocol_config::Directories::working(),
        Some(&recipe.agent.agent.declaration()),
        &recipe.configuration.jig,
        &recipe.configuration.limits,
    )
    .unwrap_or_else(|why| panic!("fixture store: {}", String::from_utf8_lossy(&temper_service::startup::lines(&why))));
    eprintln!("native forge map value: {} bytes", store.store.store.value);
}

#[test]
fn the_process_http_mount_fits_the_native_clients_burst() {
    let engine = process_engine();
    let native = temper_client_shell_terminal::limits::native();
    // jig/docs/design/protocol/client/default-http.md, 4: streams occupy mounted calls too.
    let calls = native.connections.exchanges + engine.limits.clients_http.streams;
    assert!(
        engine.limits.clients_http.calls >= calls,
        "the process fixture must admit the native client's exchanges beside its streams"
    );
}

#[test]
fn the_process_and_client_world_documents_fit_their_clients() {
    let engine = process_engine();
    let client = temper_client_shell_terminal::limits::native().client;
    assert_documents_fit(&engine.limits.core, client.client.domain);
    let client_world = temper_client_world::fixtures::domain_limits();
    let front =
        temper_client_world::front::Joint::with_change_landing(temper_client_world::fixtures::SEED, &client_world);
    assert_documents_fit(&temper_engine_domain::core_limits(&front.engine.env.limits), client_world.client.domain);
}
fn assert_documents_fit(engine: &jig_domain_core::Limits, native: jig_client::DomainLimits) {
    assert!(engine.documents.rows <= native.rows, "the client can receive every document row");
    assert!(engine.documents.lines <= native.rows, "the client can receive every document's short list");
    let paths = engine.authority.segments.max(engine.tasks.hold_segments).max(engine.tasks.authority_segments);
    assert!(paths <= native.segments, "the client can receive every document path");
    assert!(engine.documents.text_bytes <= native.text, "the client can receive every document text");
    assert!(engine.documents.grants <= native.authority, "every grant fits");
    assert!(engine.documents.executors <= native.authority, "every executor fits");
    assert!(engine.documents.implications <= native.authority, "every implication fits");
    assert!(temper_engine_domain::WATCHES_PER_STREAM >= native.watches, "the stream fits the client's watches");
    assert!(temper_engine_domain::VIEWS.watchers_per_party >= native.watches, "the party fits the client's watches");
    assert!(temper_engine_domain::VIEWS.watchers >= native.watches, "the engine fits the client's watches");
}

#[test]
fn the_clusters_description_is_the_labs_canonical_form() {
    let bytes = std::fs::read(support::cluster::fixture().join("experiment.json")).expect("cluster description");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("cluster JSON");
    // Sort explicitly, including if a dependency enables serde_json's preserve_order.
    value.sort_all_objects();
    assert_eq!(bytes, (serde_json::to_string(&value).expect("canonical JSON") + "\n").as_bytes());
    let mut remaining = vec![&value];
    while let Some(item) = remaining.pop() {
        match item {
            serde_json::Value::Number(number) => assert!(
                number.as_i64().is_some_and(|n| (-(1_i64 << 53) + 1..=(1_i64 << 53) - 1).contains(&n)),
                "cluster integers must be within ±(2^53−1): {number}"
            ),
            serde_json::Value::Array(items) => remaining.extend(items),
            serde_json::Value::Object(items) => remaining.extend(items.values()),
            serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::String(_) => {}
        }
    }
    let cluster = cluster_documents(Path::new("/fixture/cluster-canonical-description"));
    for name in ["engine", "w1", "w2"] {
        let document = cluster_document(&cluster, name);
        assert!(document["engine"].get("memory_bytes").is_none());
        if let Some(workers) = document["workers"].as_array() {
            for worker in workers {
                assert!(worker.get("memory_bytes").is_none());
            }
        }
    }
}

pub(super) fn cluster_documents(root: &Path) -> support::cluster::Cluster {
    support::cluster::Cluster::documents(
        root,
        &[("forge", "address", "127.0.0.1:3"), ("llm", "address", "127.0.0.1:1"), ("engine", "workers", "127.0.0.1:2")],
    )
}

fn cluster_start(cluster: &support::cluster::Cluster, process: &str) -> Box<[u8]> {
    cluster.render_files(process).start.expect("cluster start").document
}

fn cluster_document(cluster: &support::cluster::Cluster, process: &str) -> serde_json::Value {
    serde_json::from_slice(&cluster_start(cluster, process)).expect("cluster document JSON")
}

fn cluster_engine(cluster: &support::cluster::Cluster) -> jig_protocol_config::Engine {
    let value = cluster_document(cluster, "engine");
    let bytes = serde_json::to_vec(&value["engine"]).expect("engine JSON");
    let document = jig_protocol_config::document(&bytes, &DOCUMENT).expect("engine document");
    temper_service::startup::engine(&document, 0, &jig_protocol_config::Directories::working())
        .expect("initial stock engine")
}

#[test]
fn the_clusters_documents_check_as_their_shapes() {
    use temper_service::startup::{self, Shape};
    let cluster = cluster_documents(Path::new("/fixture/cluster-documents"));
    let engine = cluster_document(&cluster, "engine");
    assert!(engine["engine"].get("limits").is_none());
    let engine_limits = cluster_engine(&cluster).limits;
    assert_eq!(engine_limits.core.fleet.grace.as_millis(), support::cluster::fleet_grace_ms());
    for (process, expected) in [("engine", Shape::EngineAlone), ("w1", Shape::WorkerAlone), ("w2", Shape::WorkerAlone)]
    {
        let root = cluster.dir(process);
        let directories = temper_real_loop_world::cluster::directories_in([
            &root.join("config"),
            &root.join("data"),
            &root.join("cache"),
        ]);
        let bytes = cluster_start(&cluster, process);
        let shape = startup::shape(&bytes, &jig_directories(&directories))
            .unwrap_or_else(|why| panic!("{process}: {}", String::from_utf8_lossy(&startup::lines(&why))));
        assert_eq!(shape, expected, "{process}");
        match shape {
            Shape::EngineAlone => {
                startup::named(&bytes, &jig_directories(&directories)).expect("checked engine alone");
            }
            Shape::WorkerAlone => {
                let mut part = startup::worker_part(&bytes, &jig_directories(&directories), None, &[])
                    .expect("checked worker alone");
                temper_worker_service::figures::apply(&mut part, support::cluster::figures(&engine))
                    .expect("applied engine figures");
                let worker = &part.worker.jig;
                let stop = jig_protocol_config::stop_bound(
                    &worker.graces,
                    worker.limits.as_ref().expect("configured worker limits").link.ping,
                    worker.limits.as_ref().expect("configured worker limits").link.silence,
                )
                .unwrap_or_else(|| {
                    panic!(
                        "testing/temper-box-kit/fixtures/cluster/{process}/{FILE}: workers[0].graces stop_bound overflows"
                    )
                });
                assert!(
                    stop < skein_lib::Duration::from_millis(support::cluster::fleet_grace_ms()),
                    "testing/temper-box-kit/fixtures/cluster/{process}/{FILE}: workers[0].graces stop_bound must be below engine/{FILE}: engine.limits.overrides.fleet.grace_ms"
                );
            }
            Shape::Standalone => panic!("cluster members are separate"),
        }
    }
}

#[test]
fn the_clusters_documents_can_list_every_offered_charter() {
    let cluster = cluster_documents(Path::new("/fixture/cluster-creating-charters"));
    let engine = cluster_engine(&cluster);
    let offered = engine.charters.iter().filter(|charter| charter.number != 10).count();
    assert!(
        engine.limits.core.documents.lines >= u32::try_from(offered).expect("offered charter count"),
        "the cluster's creating document must list all {offered} eligible stock charters before offering a chat"
    );
}

#[test]
fn the_clusters_workers_admit_the_initial_stock() {
    let cluster = cluster_documents(Path::new("/fixture/cluster-stock-admission"));
    let mut engine = cluster_engine(&cluster);
    engine.limits.core.tasks.message_bytes = 4094;
    engine.limits.core.tasks.result_bytes = 128;
    engine.limits.core.tasks.inbox_bytes = 4096;
    engine.limits.core.tasks.run_inbox = 8;
    let core = jig_protocol_config::core(&engine, [0; 16], 1);
    let needs = jig_domain_core::settings::fleet_needs::configured(&core, &engine.limits.core);
    for process in ["w1", "w2"] {
        let profile = support::owned::deployment_profile(
            &cluster.dir(process),
            &support::cluster::fixture().join(process).join(temper_config_shell::FILE),
        );
        assert_eq!(
            jig_domain_fleet::shortfall(&needs, &profile.agent.bounds, jig_domain_fleet::HostKind::Worker),
            None,
            "{process} must admit startup stock before the story applies its settings"
        );
    }
}

#[test]
fn the_turn_story_profile_declares_prepare_and_fits_its_store() {
    let root = Path::new("/fixture/turn-story-store");
    let recipe = support::recipe(root, &support::Forge::Unreached);
    let start = recipe.start_document();
    let providers = recipe.agent_setting().providers.clone();
    let agent = serde_json::from_slice(&recipe.agent.bytes).expect("prospective agent JSON");
    let programs = recipe.read_start().file.programs.clone();
    let mut value = recipe.configuration;
    let setting = support::batch_landing::compose_message_room(&mut value, agent, &providers, root, &programs);
    let agent = temper_agent_fixtures::with_figures(&start, &setting.figures, root, &setting.providers);
    let agent = support::prepare_agent(serde_json::to_vec(&agent).expect("agent JSON").into()).agent;
    value.agent_bounds(&agent);
    let document = serde_json::to_vec(&value).expect("deployment JSON");
    let _store = temper_service::startup::store_limits_with_limits(
        &document,
        &jig_protocol_config::Directories::working(),
        Some(&agent.declaration()),
        &value.jig,
        &value.limits,
    )
    .unwrap_or_else(|why| panic!("turn store: {}", String::from_utf8_lossy(&temper_service::startup::lines(&why))));
    let document = jig_protocol_config::document(&document, &DOCUMENT).expect("document");
    let at = jig_protocol_config::read::Object::new(&document, 0).unwrap().member(&document, b"engine").unwrap();
    let engine = temper_service::startup::engine_over(
        &document,
        at,
        &jig_protocol_config::Directories::working(),
        &temper_service::stock::Given::Stock,
        &mut value.jig,
    )
    .expect("engine");
    assert_eq!(temper_service::limits::prepare_jobs(&engine.limits).len(), 1);
}
