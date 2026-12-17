//! Agent fixtures come from the stock figures' writer, not a retained document.
//!
//! temper/docs/design/testing/README.md, 5.
use serde_json::Value;
use std::path::Path;
use temper_client_protocol_wire::v1::Record;
use temper_config_shell::Programs;

pub mod providers;

/// An agent's configuration as the shell resolves it, with the TLS kit's root answering for the machine's
/// bundle: the stock figures name TLS endpoints, and reading and decoding the host's certificate bundle (a
/// quarter of a billion instructions a call, and the host's own bytes) tells a test nothing about the figures.
///
/// # Panics
/// Where the configuration does not decode or resolve.
#[must_use]
pub fn parse_agent(bytes: &[u8]) -> smith_agent_shell::config::Configuration {
    smith_agent_shell::config::decode(bytes)
        .expect("fixture configuration decodes")
        .resolve_with_roots(&mut std::io::sink(), |_, _| {
            Ok(skein_shell::Roots {
                certificates: Box::new([Box::from(skein_tls_kit::pki::ROOT)]),
                path: "/fixture/roots.pem".into(),
                other_blocks: 0,
                malformed: 0,
            })
        })
        .expect("fixture configuration resolves")
}
/// The stock agent's figures, read from the stock's own writer once a process for each shape: a start
/// that takes it clones the value rather than parse the init document and the stock providers again.
#[must_use]
pub fn stock(boxed: bool) -> Value {
    static PLAIN: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    static BOXED: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let held = if boxed { &BOXED } else { &PLAIN };
    held.get_or_init(|| written_stock(boxed)).clone()
}
fn written_stock(boxed: bool) -> Value {
    let mut document: Value = serde_json::from_slice(&temper_config_shell::init_document(boxed)).expect("init start");
    document["engine"]["clients"]["provider"] = Value::Null;
    let mut agent = given_values(
        &document,
        &temper_engine_service_stock::stock::agents(),
        std::path::Path::new("/fixture/data"),
        boxed,
        &temper_engine_service_stock::providers(),
        &Programs::default(),
    );
    agent["programs"] = serde_json::json!({"claude_code":{"path":"/fixture/claude","directory":"/fixture/programs"}});
    agent
}
#[must_use]
pub fn configuration(document: &Value) -> Value {
    configuration_at(document, Path::new("/fixture/data"))
}

/// Compose an in-memory fixture with the box's default programs at its own data root.
#[must_use]
pub fn configuration_at(document: &Value, data: &Path) -> Value {
    let providers =
        document.get("world_providers").map_or_else(temper_engine_service_stock::providers, providers::values);
    with_figures(document, &temper_engine_service_stock::stock::agents(), data, &providers)
}
/// Compose prospective figures from a world's typed provider configuration.
#[must_use]
pub fn with_providers(document: &Value, providers: &[jig_protocol_config::ProviderSetting]) -> Value {
    with_figures(document, &temper_engine_service_stock::stock::agents(), Path::new("/fixture/data"), providers)
}
/// Compose Smith's document over explicit agents and providers, without reading startup copies.
#[must_use]
pub fn with_figures(
    document: &Value,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    data: &std::path::Path,
    providers: &[jig_protocol_config::ProviderSetting],
) -> Value {
    with_figures_in(document, agents, data, providers, &Programs::default())
}

/// Compose Smith's document with the fixture's explicit programs.
#[must_use]
pub fn with_figures_in(
    document: &Value,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    data: &Path,
    providers: &[jig_protocol_config::ProviderSetting],
    programs: &Programs,
) -> Value {
    given_values(document, agents, data, true, providers, programs)
}
fn given_values(
    document: &Value,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    data: &std::path::Path,
    boxed: bool,
    providers: &[jig_protocol_config::ProviderSetting],
    programs: &Programs,
) -> Value {
    let bytes = serde_json::to_vec(&document["engine"]).expect("engine JSON");
    let mut engine = fixture_engine(&bytes);
    let fixed = if boxed {
        Box::new([temper_engine_service_stock::stock::scripted(([127, 0, 0, 1], 8370).into())]) as Box<[_]>
    } else {
        Box::new([])
    };
    let defaults = temper_engine_service_stock::stock::defaults(&engine.llm, 32);
    let running = if boxed { crate::providers::without_scripted(providers) } else { providers.into() };
    jig_protocol_config::pass_providers(&mut engine, defaults, &running, fixed).expect("fixture providers");
    written_agent(document, &engine, agents, data, programs)
}

fn fixture_engine(bytes: &[u8]) -> jig_protocol_config::Engine {
    let parsed = jig_protocol_config::document(
        bytes,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 1_048_576, depth: 32 },
    )
    .expect("engine document");
    jig_protocol_config::engine(
        &parsed,
        0,
        &jig_protocol_config::Directories::working(),
        jig_protocol_config::Defaults::PassedProviders,
        &temper_engine_service_startup::startup::fixed(&jig_protocol_config::Directories::working())
            .expect("fixture constants"),
    )
    .expect("engine configuration")
}

fn written_agent(
    document: &Value,
    engine: &jig_protocol_config::Engine,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    data: &Path,
    programs: &Programs,
) -> Value {
    let own = temper_engine_service_vocabulary::limits::stock();
    let figures = temper_engine_service_vocabulary::figures::Composer::new(engine, &own).compose(agents);
    // The fixture supplies no inherited PATH or HOME. Explicit [environment] is retained in the start.
    let environment: Vec<_> = document["application"]["environment"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            (
                entry["name"].as_str().expect("environment name").as_bytes().into(),
                entry["value"].as_str().expect("environment value").as_bytes().into(),
            )
        })
        .collect();
    let bytes = temper_worker_shell::agent::figures::configuration_in(
        &figures,
        programs.claude.as_deref(),
        &programs.directory_in(data),
        &environment,
    )
    .expect("agent writer");
    serde_json::from_slice(&bytes).expect("written agent JSON")
}

/// Resolve a fixture with shared roots, or a split config/data/cache layout.
#[must_use]
pub fn directories(directory: &std::path::Path) -> temper_shell::directories::Directories {
    use std::os::unix::ffi::OsStrExt;
    let data = data(directory);
    let cache = if directory.ends_with("config") { directory.with_file_name("cache") } else { directory.into() };
    let arguments: Vec<Box<[u8]>> = [
        b"--config".as_slice(),
        directory.as_os_str().as_bytes(),
        b"--data",
        data.as_os_str().as_bytes(),
        b"--cache",
        cache.as_os_str().as_bytes(),
    ]
    .into_iter()
    .map(Box::from)
    .collect();
    temper_shell::directories::resolve(&arguments, &[], b"/").expect("fixture directories").0
}

/// Read a fixture's start from its shape's file.
#[must_use]
pub fn start(directory: &std::path::Path) -> Value {
    serde_json::from_slice(&configuration_file(directory).0.document).expect("fixture start document")
}

/// Read the agent's prospective configuration without retaining a configuration-directory agent file.
#[must_use]
pub fn read(directory: &std::path::Path) -> Value {
    let (read, _) = configuration_file(directory);
    let document = serde_json::from_slice(&read.document).expect("fixture start document");
    at_in(&document, &data(directory), &read.file.programs)
}
#[must_use]
pub fn at(document: &Value, directory: &std::path::Path) -> Value {
    at_in(document, directory, &Programs::default())
}

fn at_in(document: &Value, directory: &Path, programs: &Programs) -> Value {
    let agents = agent_figures(directory);
    let providers = document
        .get("world_providers")
        .map_or_else(|| providers::values(&providers::read(directory)), providers::values);
    with_figures_in(document, &agents, directory, &providers, programs)
}
/// The native fixture's retained agents, or stock when no copy was laid.
#[must_use]
pub fn agent_figures(directory: &std::path::Path) -> temper_client_protocol_wire::v1::AgentFigures {
    use temper_client_protocol_wire::v1 as w;
    std::fs::read(directory.join("agents.setting"))
        .ok()
        .and_then(|bytes| {
            let mut reader = skein_lib::Reader::new(&bytes);
            w::AgentFigures::decode(&w::CEILINGS, &mut reader).ok()
        })
        .unwrap_or_else(temper_engine_service_stock::stock::agents)
}

/// The fixture's data directory, beside a split `config` directory or shared with it.
#[must_use]
pub fn data(config: &std::path::Path) -> std::path::PathBuf {
    data_with(config, std::path::Path::is_dir)
}

/// Resolve a fixture's data root with its directory fact supplied.
#[must_use]
pub fn data_with(config: &std::path::Path, is_directory: impl FnOnce(&std::path::Path) -> bool) -> std::path::PathBuf {
    let sibling = config.parent().unwrap_or(config).join("data");
    if config.ends_with("config") && is_directory(&sibling) { sibling } else { config.into() }
}
fn configuration_file(directory: &std::path::Path) -> (temper_config_shell::Read, temper_config_shell::Shape) {
    use temper_config_shell::{Shape, read};
    let dirs = directories(directory);
    for shape in [Shape::Standalone, Shape::EngineAlone, Shape::WorkerAlone] {
        if let Ok(read) = read(&dirs, shape) {
            return (read, shape);
        }
    }
    panic!("fixture file must have a deployment shape");
}

/// Apply a fixture's agent changes to the file and the kind-21 startup copy.
pub fn install(directory: &std::path::Path, agent: &Value) {
    let (read, shape) = configuration_file(directory);
    let mut document = serde_json::from_slice(&read.document).expect("fixture start document");
    apply(&mut document, &data(directory), agent, &read.file.programs);
    std::fs::write(directory.join(temper_config_shell::FILE), temper_config_shell::render(&read.file, shape))
        .expect("fixture file");
}
/// Update a fixture already being edited, keeping the store copy beside its data.
pub fn apply(document: &mut Value, data: &Path, agent: &Value, programs: &Programs) {
    let providers = providers::take(document).unwrap_or_else(|| providers::values(&providers::read(data)));
    compose_setting_in(document, agent, &providers, data, programs).lay(data);
}

/// The agent's prospective setting and the corresponding providers, before either is written.
pub struct Setting {
    pub figures: temper_client_protocol_wire::v1::AgentFigures,
    pub providers: Box<[jig_protocol_config::ProviderSetting]>,
}
impl Setting {
    /// Encode the kind-21 `agents.setting` copy, whether or not a story lays it.
    #[must_use]
    pub fn bytes(&self) -> Box<[u8]> {
        use temper_client_protocol_wire::v1::CEILINGS;
        let mut bytes =
            skein_lib::Writer::new(skein_lib::usize_of(self.figures.measure(&CEILINGS).expect("within ceilings")));
        self.figures.write(&CEILINGS, &mut bytes).expect("setting bytes");
        bytes.finish()
    }

    /// Retain the two copies that a fixture's native start reads.
    pub fn lay(&self, directory: &std::path::Path) {
        std::fs::write(directory.join("agents.setting"), self.bytes()).expect("fixture setting copy");
        providers::remember(directory, &self.providers);
    }
}

/// Compose the typed startup copies for an in-memory start with default programs.
#[must_use]
pub fn compose_setting(
    document: &mut Value,
    agent: &Value,
    providers: &[jig_protocol_config::ProviderSetting],
    data: &Path,
) -> Setting {
    compose_setting_in(document, agent, providers, data, &Programs::default())
}

/// Compose the typed startup copies from an agent edit and the preceding providers.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one agent edit supplies the figure and provider copies together")]
pub fn compose_setting_in(
    document: &mut Value,
    agent: &Value,
    providers: &[jig_protocol_config::ProviderSetting],
    data: &Path,
    programs: &Programs,
) -> Setting {
    use skein_lib::List;
    use temper_client_protocol_wire::v1 as w;
    if let Some(refusal) = agent_edit_refusal(document, agent, data, programs) {
        panic!("{refusal}");
    }
    let mut providers = providers::without_scripted(providers).into_vec();
    let mut endpoints = Vec::new();
    let mut limits = List::with_capacity(w::CEILINGS.agent_figures_endpoints);
    for endpoint in agent["endpoints"].as_array().expect("agent endpoints") {
        let mut engine = endpoint.clone();
        let object = engine.as_object_mut().expect("endpoint object");
        object.remove("limits");
        object.entry("headers").or_insert_with(|| serde_json::json!([]));
        for (old, new) in [("connect", "connect_ms"), ("handshake", "handshake_ms"), ("trust_der", "trust")] {
            if let Some(value) = object.remove(old) {
                object.insert(new.into(), value);
            }
        }
        let address = endpoint["address"].as_str().expect("agent address");
        // Smith names its protocol provider; the engine retains the logical provider's name.
        let mut previous = None;
        for provider in &providers {
            for candidate in &provider.endpoints {
                if endpoint["name"].as_str().is_some_and(|name| name.as_bytes() == candidate.name.as_ref()) {
                    previous = Some(String::from_utf8(candidate.provider.to_vec()).expect("provider name"));
                }
            }
        }
        if let Some(previous) = previous {
            engine["provider"] = previous.into();
        }
        engine["address"] = if address.parse::<std::net::SocketAddr>().is_ok() {
            serde_json::json!({"socket":address})
        } else {
            let (host, port) = address.rsplit_once(':').expect("host:port");
            serde_json::json!({"host":host, "port":port.parse::<u16>().expect("port")})
        };
        if endpoint["name"] != "demo" || endpoint["number"] != 3 {
            endpoints.push(engine);
        }
        let given = &endpoint["limits"];
        let limit = w::AgentLimits {
            window: u32::try_from(given["window"].as_u64().expect("window")).expect("u32"),
            output: u32::try_from(given["output"].as_u64().expect("output")).expect("u32"),
            reasoning_item: u32::try_from(given["reasoning_item"].as_u64().expect("reasoning")).expect("u32"),
            head_ms: given["head"].as_u64().expect("head"),
            idle_ms: given["idle"].as_u64().expect("idle"),
            oversized: if given["oversized_reasoning"] == "drop" { w::Oversized::Drop } else { w::Oversized::Fail },
        };
        limits
            .push(w::AgentEndpointLimits {
                endpoint: endpoint["name"].as_str().expect("endpoint name").as_bytes().into(),
                limits: limit,
            })
            .expect("uncapped fixture limits");
    }
    let mut profile = List::with_capacity(w::CEILINGS.agent_figures_profile);
    for group in ["declared", "policy"] {
        if let Some(values) = agent["profile"][group].as_object() {
            for (name, value) in values {
                profile
                    .push(w::AgentFigure {
                        name: format!("{group}.{name}").into_bytes().into(),
                        value: value.as_u64().expect("scalar"),
                    })
                    .expect("uncapped profile");
            }
        }
    }
    let figures = w::AgentFigures {
        profile,
        endpoints: limits,
        fallback: temper_engine_service_stock::stock::agents().fallback.clone(),
    };
    providers.retain(|provider| {
        endpoints.iter().any(|endpoint| {
            endpoint["provider"].as_str().is_some_and(|name| name.as_bytes() == provider.provider.name.as_ref())
        })
    });
    for provider in &mut providers {
        let mut value = provider_json(provider);
        value["endpoints"] = endpoints
            .iter()
            .filter(|endpoint| {
                endpoint["provider"].as_str().is_some_and(|name| name.as_bytes() == provider.provider.name.as_ref())
            })
            .map(|endpoint| {
                let mut value = endpoint.clone();
                value.as_object_mut().expect("endpoint").remove("provider");
                value
            })
            .collect::<Vec<_>>()
            .into();
        let names: Vec<_> =
            value["endpoints"].as_array().expect("endpoints").iter().map(|endpoint| endpoint["name"].clone()).collect();
        if !names.contains(&value["endpoint"]) {
            value["endpoint"] = names[0].clone();
        }
        if !names.contains(&value["direct"]) {
            value.as_object_mut().expect("provider").remove("direct");
        }
        let bytes = serde_json::to_vec(&value).expect("provider JSON");
        let document = jig_protocol_config::document(
            &bytes,
            &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 1_048_576, depth: 32 },
        )
        .expect("provider document");
        *provider = jig_protocol_config::llm::provider_setting(
            &document,
            0,
            &jig_protocol_config::Path::root(),
            &mut jig_protocol_config::Problems::empty(),
        )
        .expect("provider value");
    }
    document["engine"].as_object_mut().expect("engine").remove("llm");
    Setting { figures, providers: providers.into_boxed_slice() }
}

/// Report the first edited member that differs from the worker's writer outside `endpoints` and `profile`.
/// The agent edit is a fixture's JSON object.
#[must_use]
pub fn agent_edit_refusal(document: &Value, agent: &Value, data: &Path, programs: &Programs) -> Option<String> {
    let edits = agent.as_object().expect("agent edit object");
    if edits.keys().all(|member| matches!(member.as_str(), "endpoints" | "profile")) {
        return None;
    }
    // The compared members do not depend on figures. Use init's engine, without
    // parsing fixture-specific engine inputs that belong to the world's admission.
    let init: Value = serde_json::from_slice(&temper_config_shell::init_document(false)).expect("init start");
    let engine = fixture_engine(&serde_json::to_vec(&init["engine"]).expect("init engine JSON"));
    let written = written_agent(document, &engine, &temper_engine_service_stock::stock::agents(), data, programs);
    for (member, edited) in edits {
        if matches!(member.as_str(), "endpoints" | "profile") {
            continue;
        }
        let Some(path) = first_difference(member.clone(), Some(edited), written.get(member)) else {
            continue;
        };
        let refusal = format!("agent edit: {path}: the box does not take this from the agent");
        let remedy = match path.as_str() {
            "programs.claude_code.directory" => Some("[programs] directory"),
            "programs.claude_code.path" => Some("[programs] claude"),
            _ if member == "environment" => Some("[environment]"),
            _ => None,
        };
        return Some(match remedy {
            Some(member) => format!("{refusal}; give {}'s {member}", temper_config_shell::FILE),
            None => refusal,
        });
    }
    None
}

fn first_difference(path: String, edited: Option<&Value>, written: Option<&Value>) -> Option<String> {
    if edited == written {
        return None;
    }
    match (edited, written) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            for key in a.keys().chain(b.keys().filter(|key| !a.contains_key(*key))) {
                if let Some(path) = first_difference(format!("{path}.{key}"), a.get(key), b.get(key)) {
                    return Some(path);
                }
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            for index in 0..a.len().max(b.len()) {
                if let Some(path) = first_difference(format!("{path}[{index}]"), a.get(index), b.get(index)) {
                    return Some(path);
                }
            }
        }
        (Some(Value::Object(members)), None) | (None, Some(Value::Object(members))) => {
            if let Some((key, value)) = members.iter().next() {
                return first_difference(format!("{path}.{key}"), Some(value), None);
            }
        }
        (Some(Value::Array(items)), None) | (None, Some(Value::Array(items))) => {
            if let Some(value) = items.first() {
                return first_difference(format!("{path}[0]"), Some(value), None);
            }
        }
        _ => {}
    }
    Some(path)
}

fn provider_json(provider: &jig_protocol_config::ProviderSetting) -> Value {
    let bytes = temper_service_shell::providers::render(core::slice::from_ref(provider));
    serde_json::from_slice::<Value>(&bytes).expect("provider JSON")["providers"][0].clone()
}

/// The same decoder and launcher substitution the product uses for prospective configuration.
#[must_use]
pub fn prepared(config: &std::path::Path) -> temper_worker_shell::agent::Prepared {
    let bytes = serde_json::to_vec(&read(config)).expect("prospective agent JSON");
    temper_worker_shell::agent::prepare_bytes(bytes.into_boxed_slice()).expect("prospective agent metadata")
}
