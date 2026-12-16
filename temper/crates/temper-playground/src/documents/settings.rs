//! Stock settings in ctl's JSON vocabulary (temper/docs/design/playground.md, 3).
use serde_json::{Value, json};

/// The selected story crosses startup typed. A legacy playground flag still
/// supplies the Widget fixture for worlds that don't select a screenplay.
#[must_use]
pub fn playground(deployment: &super::Configuration) -> Option<temper_service::settings::Demo> {
    if let Some(demo) = &deployment.demo {
        return Some(demo.clone());
    }
    if deployment["world_settings"]["playground"] != true {
        return None;
    }
    let scripts = temper_fake::demo::widget_scripts().expect("binary scripts");
    Some(temper_service::settings::Demo {
        provider: 1,
        key_file: b"/setup/demo/llm.key".as_slice().into(),
        story: temper_engine_domain_forge::playground_story::Story::widget(),
        cues: scripts.asked.into_vec().into_iter().map(|script| script.cue).collect(),
    })
}
fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("stock text")
}
fn model(value: &jig_domain_core::Model) -> Value {
    json!({"dialect":value.dialect,"endpoint":value.endpoint,"program":value.program.as_deref().map(text),
        "name":text(&value.name),"window":value.window,"output":value.output,"input_price":value.input_price,
        "cached_price":value.cached_price,"cache_write_price":value.cache_write_price,"output_price":value.output_price,
        "price_unit":value.price_unit,"efforts":value.efforts.iter().map(|effort| text(effort)).collect::<Vec<_>>(),"effort":value.effort.as_deref().map(text)})
}
/// Use the binary's stock defaults, with this deployment's models.
#[must_use]
pub fn stock(deployment: &super::Configuration) -> Value {
    let engine = configuration(deployment);
    let defaults = temper_service::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let c = defaults
        .charters
        .iter()
        .find(|charter| charter.number == u32::from(super::CHARTER_NUMBER))
        .expect("stock chat");
    assert!(c.documents.is_empty(), "stock charter has no documents");
    let p = &c.policy;
    let charter = json!({"number":c.number,"rest":c.rest,"documents":[],"instructions":text(&p.instructions),"model":model(&p.model),"alternatives":p.alternatives.iter().map(model).collect::<Vec<_>>(),
        "waiting":p.waiting.as_nanos(),"resume":p.resume,"turns":p.turns,"time":p.time.as_nanos(),"reserve_turns":p.reserve_turns,"reserve_time":p.reserve_time.as_nanos(),
        "inspect":p.inspect,"modify":p.modify,"shell":p.shell,"agents":p.agents,"call_timeout":p.call_timeout.as_nanos(),"hosts":match c.hosts { jig_domain_core::fleet::Kinds::Workers=>"workers",jig_domain_core::fleet::Kinds::Engine=>"engine",jig_domain_core::fleet::Kinds::Both=>"both" },"spend":c.spend});
    let t = &defaults.templates[0];
    let jig_domain_core::people::TemplateExecutor::Charter(executor) = t.executor else {
        panic!("stock chat executor")
    };
    let jig_domain_core::tasks::Contract::Report { words } = t.contract else { panic!("stock chat report") };
    let jig_domain_core::people::TemplateBudget::AsAllowed { cap } = t.budget else { panic!("stock chat budget") };
    assert_eq!(t.deadline, jig_domain_core::people::TemplateDeadline::None);
    assert!(t.llm.is_none());
    let template = json!({"number":t.number,"shown":text(&t.shown),"executor":{"charter":executor},"contract":{"report":{"words":words}},"shallower":t.shallower,
        "budget":{"as_allowed":{"cap":cap}},"deadline":"none","tracked":t.tracked,"label":t.label,"grace":t.grace.map(skein_lib::Duration::as_nanos),"llm":null,
        "flags":{"conversation":t.flags.conversation,"listed":t.flags.listed,"retention":match t.flags.retention { jig_domain_core::tasks::Retention::Kept=>"kept",jig_domain_core::tasks::Retention::ForgottenOnceRead=>"forgotten_once_read" },
        "ended_by":match t.flags.ended_by { jig_domain_core::tasks::EndedBy::Requester=>"requester",jig_domain_core::tasks::EndedBy::Standing=>"standing",jig_domain_core::tasks::EndedBy::Result | jig_domain_core::tasks::EndedBy::Closer(_)=>"result" }}});
    json!({"charter":charter,"template":template})
}
/// A setting update in ctl's JSON vocabulary.
#[must_use]
pub fn item(kind: &str, number: u32, value: Value) -> Value {
    let mut item = json!({"setting":{"kind":kind,"number":number}});
    item["set"] = value;
    item
}

/// Parse only startup configuration; the caller supplies typed defaults afterwards.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "world-only inputs build a typed catalogue independently of the deployment document"
)]
pub fn configuration(deployment: &super::Configuration) -> jig_protocol_config::Engine {
    let mut value = deployment["engine"].clone();
    strip_engine(&mut value);
    for member in ["charters", "templates", "policies", "rules"] {
        value.as_object_mut().expect("engine").remove(member);
    }
    if value.get("llm").is_none() {
        value["llm"] = if deployment["world_settings"]["llm"].is_object() {
            deployment["world_settings"]["llm"].clone()
        } else {
            super::world_document()["world_settings"]["llm"].clone()
        };
    }
    if value["llm"].get("models").is_none() {
        let original = if deployment["world_settings"]["llm"]["models"].is_array() {
            deployment["world_settings"]["llm"].clone()
        } else if deployment["world_settings"]["playground"] == true {
            serde_json::from_slice(crate::stories::A_CATALOGUE).expect("story catalogue")
        } else {
            super::world_document()["world_settings"]["llm"].clone()
        };
        value["llm"]["models"] = original["models"].clone();
        for provider in value["llm"]["providers"].as_array_mut().expect("providers") {
            let source = original["providers"]
                .as_array()
                .expect("world providers")
                .iter()
                .find(|source| source["number"] == provider["number"])
                .expect("world provider");
            provider["models"] = source["models"].clone();
        }
    }
    let configured = value["llm"]["models"].as_array().expect("world models").clone();
    for provider in value["llm"]["providers"].as_array_mut().expect("world providers") {
        if provider.get("models").is_none() {
            provider["models"] = configured
                .iter()
                .filter(|model| model["endpoint"] == provider["endpoint"])
                .map(|model| model["name"].clone())
                .collect::<Vec<_>>()
                .into();
        }
    }
    let mut inline = value.clone();
    inline["charters"] = json!([]);
    inline["templates"] = json!([]);
    inline["policies"] = json!([]);
    inline["rules"] = json!({"ceiling":{"tools":0,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":1,"deadline_unix_seconds":null},"notes":0,"note_resources":[]},"period_spend":0,"minimum_run_spend":0,"maximum_run_spend":1,"implies":[],"requirements":[]});
    let own = parse_engine(&inline, jig_protocol_config::Defaults::Document, &deployment.jig);
    value["llm"].as_object_mut().expect("llm").remove("models");
    for provider in value["llm"]["providers"].as_array_mut().expect("providers") {
        let mut endpoint = None;
        for candidate in &own.llm.providers {
            if provider["number"].as_u64() == Some(u64::from(candidate.number)) {
                for model in &own.llm.models {
                    if candidate.number == model.model.provider {
                        endpoint = own
                            .llm
                            .endpoints
                            .iter()
                            .find(|endpoint| endpoint.number == model.model.endpoint)
                            .map(|endpoint| text(&endpoint.name).to_owned());
                        break;
                    }
                }
            }
        }
        let object = provider.as_object_mut().expect("provider");
        object.remove("models");
        if !object.contains_key("endpoint") {
            object.insert("endpoint".into(), json!(endpoint.expect("provider's endpoint")));
        }
    }
    let mut engine = parse_engine(&value, jig_protocol_config::Defaults::Passed, &deployment.jig);
    engine.llm.models = own.llm.models;
    let policy_values = deployment["world_settings"]["policies"].as_array().map_or_else(
        || json!([]),
        |policies| {
            let mut policies = policies.clone();
            for policy in &mut policies {
                policy.as_object_mut().expect("policy").remove("name");
            }
            json!(policies)
        },
    );
    let policy_bytes = serde_json::to_vec(&policy_values).expect("world policy settings");
    let policy_document = jig_protocol_config::document(
        &policy_bytes,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 65_536, depth: 32 },
    )
    .expect("world policy JSON");
    let mut problems = jig_protocol_config::Problems::empty();
    let policies = jig_protocol_config::policies(
        &policy_document,
        0,
        &jig_protocol_config::Path::root(),
        &engine.limits,
        &engine.llm.models(),
        &mut problems,
    )
    .expect("world policies");
    assert!(problems.is_empty(), "world policies: {problems:?}");
    engine.projects = policies
        .iter()
        .map(|policy| jig_protocol_config::Project {
            number: policy.number,
            name: format!("project-{}", policy.number).into_boxed_str(),
            policy: policy.policy.clone(),
            roles: policy.roles.clone(),
            templates: policy.templates.clone(),
        })
        .collect();
    for owner in &mut engine.owners {
        owner.project = 1;
    }
    engine
}
fn parse_engine(
    value: &Value,
    defaults: jig_protocol_config::Defaults,
    limits: &jig_protocol_config::Limits,
) -> jig_protocol_config::Engine {
    let bytes = serde_json::to_vec(value).expect("engine JSON");
    let document = jig_protocol_config::document(
        &bytes,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 65_536, depth: 32 },
    )
    .expect("engine document");
    jig_protocol_config::engine_over(
        &document,
        0,
        &jig_protocol_config::Directories::working(),
        defaults,
        &temper_service::startup::fixed(&jig_protocol_config::Directories::working()).expect("world constants"),
        limits,
    )
    .expect("world configuration")
}

/// Separate the imported world's policy values from seeds that name their settings.
pub fn stage_policies(value: &mut serde_json::Value) {
    let original: Value = serde_json::from_slice(super::channel::POLICIES).expect("world policies");
    let mut policies =
        value["engine"].as_object_mut().expect("engine").remove("projects").unwrap_or_else(|| original.clone());
    for (index, policy) in policies.as_array_mut().expect("policies").iter_mut().enumerate() {
        if policy["policy"].is_number() {
            policy["policy"] = original[0]["policy"].clone();
            policy["roles"] = original[0]["roles"].clone();
        }
        policy["number"] = (index + 1).into();
    }
    value["world_settings"]["policies"] = policies;
}

/// The world's forge defaults are independent of the startup document.
#[must_use]
pub fn forge(deployment: &Value) -> Box<[temper_engine_domain_forge::settings::Stock]> {
    let flags = &deployment["world_settings"];
    let landing = &flags["landing"];
    let deployment = landing_rules(&landing["deployment"]);
    let mut projects = skein_lib::Map::with_capacity(
        u32::try_from(landing["projects"].as_array().map_or(0, Vec::len)).expect("world projects"),
    );
    if let Some(entries) = landing["projects"].as_array() {
        for entry in entries {
            let project = u32::try_from(entry["project"].as_u64().expect("world project")).expect("project number");
            projects.insert(project, landing_rules(&entry["rules"])).expect("world project rules");
        }
    }
    let mut stock = temper_engine_domain::landing_stock(
        &deployment,
        &projects,
        u32::try_from(flags["forge_charter"].as_u64().unwrap_or(2)).expect("world change charter"),
        4,
    )
    .into_vec();
    if flags["settings"].is_object() {
        stock.extend(kind_defaults(&serde_json::to_vec(&flags["settings"]).expect("world settings file")));
    }
    stock.into_boxed_slice()
}
fn landing_rules(values: &Value) -> Box<[temper_engine_domain::LandingRule]> {
    use temper_engine_domain::{Approval, Freshness, Gate, LandingRule};
    let mut rules = Vec::new();
    if let Some(values) = values.as_array() {
        for rule in values {
            let pattern = &rule["pattern"];
            let word = pattern["value"].as_str().expect("world pattern end").as_bytes().into();
            let mut gates = Vec::new();
            for gate in rule["gates"].as_array().expect("world gates") {
                gates.push(Gate {
                    number: u32::try_from(gate["number"].as_u64().expect("gate number")).expect("gate number"),
                    blocking: gate["blocking"].as_bool().expect("gate blocking"),
                    freshness: if gate["freshness"] == "clean" { Freshness::Clean } else { Freshness::Exact },
                });
            }
            let mut approvals = Vec::new();
            for approval in rule["approvals"].as_array().expect("world approvals") {
                approvals.push(Approval {
                    role: u32::try_from(approval["role"].as_u64().expect("approval role")).expect("role number"),
                    people: u32::try_from(approval["people"].as_u64().expect("approval people")).expect("people count"),
                    freshness: if approval["freshness"] == "clean" { Freshness::Clean } else { Freshness::Exact },
                });
            }
            rules.push(LandingRule {
                sets: rule["sets"]
                    .as_array()
                    .map(|sets| {
                        sets.iter()
                            .map(|set| u8::try_from(set.as_u64().expect("world path set")).expect("path set number"))
                            .collect()
                    })
                    .unwrap_or_default(),
                connector: 1,
                kind: 4,
                pattern: jig_domain_core::authority::Pattern {
                    segments: pattern["segments"]
                        .as_array()
                        .expect("world segments")
                        .iter()
                        .map(|segment| segment.as_str().expect("world segment").as_bytes().into())
                        .collect(),
                    last: if pattern["last"] == "exact" {
                        jig_domain_core::authority::Last::Exact(word)
                    } else {
                        jig_domain_core::authority::Last::Open(word)
                    },
                },
                enforce: rule["enforce"].as_bool().expect("world rule enforce"),
                ci: rule["ci"].as_bool().expect("world rule CI"),
                up_to_date: rule["up_to_date"].as_bool().expect("world rule up to date"),
                pull_request: true,
                gates: gates.into_boxed_slice(),
                approvals: approvals.into_boxed_slice(),
            });
        }
    }
    rules.into_boxed_slice()
}

/// Remove jig's inline catalogue from a document passed with a world's defaults.
pub fn strip_models(deployment: &mut Value) {
    strip_fixed(deployment);

    let Some(llm) = deployment["engine"].as_object_mut().expect("engine").remove("llm") else { return };
    if deployment["world_settings"].is_object() {
        deployment["world_settings"]["llm"] = llm;
    }
}

/// Typed application defaults for a world's settings file, including landing kinds 4 and 5.
#[must_use]
pub fn kind_defaults(bytes: &[u8]) -> Box<[temper_engine_domain_forge::settings::Stock]> {
    use settings_form::view::{Setting, SettingEdit, SettingValue};
    let items = settings_form::file::decode(bytes, &settings_form::Limits::standard()).expect("world settings file");
    let mut stock = Vec::new();
    for item in items.into_boxed() {
        let Setting::Application { kind, scope, number } = item.setting else { panic!("application fixture setting") };
        let SettingEdit::Set(set) = item.edit else { panic!("fixture default set") };
        let SettingValue::Application(bytes) = set.value else { panic!("application fixture value") };
        let value = temper_engine_smith::kinds::decode(
            kind,
            &bytes,
            &temper_engine_smith::kinds::Bounds { segments: 16, segment_bytes: 4096, gates: 64, approvals: 64 },
        )
        .expect("typed fixture setting");
        stock.push(temper_engine_domain_forge::settings::Stock { kind, scope, number, value });
    }
    stock.into_boxed_slice()
}

/// Remove members fixed by temper from imported jig fixture documents.
pub fn strip_fixed(deployment: &mut Value) {
    if let Some(workers) = deployment.get_mut("workers").and_then(Value::as_array_mut) {
        for worker in workers {
            let worker = worker.as_object_mut().expect("worker");
            worker.remove("graces");
            worker.remove("programs");
        }
    }
    if let Some(application) = deployment.get_mut("application").and_then(Value::as_object_mut) {
        application.remove("workers");
        application.remove("machine");
        application.remove("welcome");
        application.remove("demo");
    }
    strip_engine(&mut deployment["engine"]);
}
fn strip_engine(engine: &mut Value) {
    let engine = engine.as_object_mut().expect("engine");
    for member in ["deployment", "providers", "connectors", "acts", "projects"] {
        engine.remove(member);
    }
    if let Some(clients) = engine.get_mut("clients").and_then(Value::as_object_mut) {
        for member in ["heartbeat_ms", "link", "approval"] {
            clients.remove(member);
        }
    }
}

/// The worlds' typed seeds, independent of the startup document.
pub fn seed_configuration(engine: &mut jig_protocol_config::Engine, document: &super::Configuration) {
    if document["world_settings"]["adopt_only"] == true {
        engine.acts = Box::new([jig_domain_core::people::ActGrant {
            connector: 1,
            may: Box::new([jig_domain_core::people::ActKind::Adopt]),
        }]);
    }
    if document["world_settings"]["empty_projects"] == true || document["world_settings"]["playground"] == true {
        return;
    }
    let mut document = document.clone();
    if document["world_settings"]["policies"].is_null() {
        document["world_settings"] = super::world_document()["world_settings"].clone();
    }
    let projects = configuration(&document).projects;
    seed_projects(engine, projects);
}
/// Install a world's typed seed projects and its owners before constructing the core.
pub fn seed_projects(engine: &mut jig_protocol_config::Engine, projects: Box<[jig_protocol_config::Project]>) {
    let owners = engine
        .owners
        .iter()
        .flat_map(|owner| {
            projects.iter().map(|project| jig_domain_core::people::InitialOwner {
                project: project.number,
                identity: owner.identity.clone(),
            })
        })
        .collect();
    engine.projects = projects;
    if !engine.projects.is_empty() {
        engine.owners = owners;
    }
}
