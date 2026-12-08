//! Configuration bytes, private files and scripts shared by the stories.
#[cfg(test)]
pub(crate) mod durable;
use crate::world::Settings;
use jig_channel_kit::fixtures as channel;
use skein_lib::{Duration, Secret};
pub(crate) use temper_playground::documents::{
    CHAT_WAIT_MS, CLIENTS, FORGE, FORGE_CONNECTOR, PRODUCER_SPEND, REPOSITORY, WORKER_USER, agent_limits,
};
pub use temper_playground::documents::{HOOK_SECRET, KEY as LLM_TOKEN};
pub use temper_playground::fakes::{API_TOKEN, GIT_TOKEN};
pub(crate) use temper_playground::fakes::{forge_limits, peer_limits};
use temper_playground::{documents, fakes};
pub const SEED: u64 = 7;
pub const ANSWER: &[u8] = b"World answer";
#[must_use]
pub fn two_forge_records() -> Vec<temper_engine_domain_forge::Stored> {
    [1, 2]
        .into_iter()
        .map(|task| temper_engine_domain_forge::Stored::Names { task, resources: Box::default() })
        .collect()
}
pub const BRANCH_HEAD: u64 = 2;
pub const MOVED_BASE: u64 = 3;
pub(crate) const MERGE_BRANCH: &[u8] = b"temper/1/c2";
pub(crate) const PROJECT: u32 = 1;
pub(crate) const AGENT_KIND: u16 = 2;
pub(crate) const CALL_TOKENS: u64 = 1;
pub(crate) const PERSON_WAIT: Duration = Duration::from_secs(5);
pub(crate) const FORGE_STATUSES: u32 = 8;
pub(crate) const CI_SILENT: u32 = 0;
pub(crate) const CI_PASSES: u32 = 1000;
pub(crate) const CI_RERUNS: u32 = 0;
pub(crate) const MOVING_USER: u64 = 2;
pub(crate) const ADOPTION_REPLY_STEP: usize = 9;
#[must_use]
pub fn calm(seed: u64) -> Settings {
    Settings { seed, config: skein_sim::Config::calm(), memory: skein_world::Memory::Unchecked }
}
pub(crate) fn client_limits() -> temper_client_shell_terminal::limits::Limits {
    let mut limits = temper_client_shell_terminal::limits::native();
    limits.connections.body_bytes = 262_144;
    limits.client.client.domain.fields = 8;
    limits.client.client.domain.parts = 4;
    limits.client.client.domain.reads = 8;
    limits.client.client.domain.text = 128;
    limits.client.client.domain.long_text = 128;
    limits.client.client.domain.turn_text = 128;
    limits.client.client.domain.document_bytes = 65_536;
    limits.client.client.domain.requests.bytes = 262_144;
    limits.client.client.domain.ask_bytes =
        limits.client.client.domain.requests.bytes / u64::from(limits.client.client.domain.requests.requests);
    limits
}
pub(crate) fn document() -> documents::Configuration {
    let mut value = world_document();
    documents::settings::strip_models(&mut value);
    value.as_object_mut().expect("deployment").remove("world_settings");
    value
}
// The stock recipes refer to these executor numbers even when the world uses a small project policy.
fn way_executors(value: &mut serde_json::Value) {
    for project in value["world_settings"]["policies"].as_array_mut().expect("world policies") {
        for path in ["/policy/ceiling", "/policy/roles/0/authority"] {
            let authority = project.pointer_mut(path).expect("world authority");
            let kinds = authority["delegation"]["kinds"].as_array_mut().expect("executor kinds");
            kinds.retain(|kind| !(kind["kind"] == "charter" && kind["number"] == 1));
            for number in [2, 4, 11, 17] {
                let kind = serde_json::json!({"kind":"charter","number":number});
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
        }
    }
}
pub(crate) fn world_document() -> documents::Configuration {
    let mut value = documents::world_document_with(|value| {
        // Repository fixtures use the stock implementer, not the removed chat charter.
        value["world_settings"]["forge_charter"] = AGENT_KIND.into();
        crate::stories::configure(value);
        if crate::stories::uses_stock() {
            documents::chat_policy(value);
        }
    });
    // The native client admits eight exchanges beside its event stream.
    value.jig_over_all([
        ("clients.streams", 2),
        ("clients_http.streams", 2),
        ("clients_http.calls", 9),
        ("clients.exchanges", 9),
    ]);
    if let Some(words) = crate::stories::copy_chat_words() {
        let authority = jig_domain_people::authority_bytes(&copy_chat_authority(&value)).expect("stock authority");
        // The copy's opening member carries its home repository and its copy holding.
        let owned = words.len() + size_of::<jig_domain_people::Parameter>() + size_of::<jig_domain_people::Symbol>();
        let needed = authority + skein_lib::len_u64(owned);
        value.jig_over("people.amendment_bytes", needed.max(value.jig_value("people.amendment_bytes")));
    } else if !crate::stories::uses_stock() && !crate::stories::playground() {
        // A delegate offer's accepted member carries the resolved recipes and its documents pin.
        value.jig_over("people.amendment_bytes", 4096);
    }
    crate::push::configure(&mut value);
    crate::lower::configure(&mut value);
    crate::lower::github::configure(&mut value);
    crate::m15::configure(&mut value);
    crate::public::configure(&mut value);
    way_executors(&mut value);
    let bound = temper_engine_service::stock::counts().1;
    value.jig_over_all([("authority.executors", bound), ("tasks.executor_kinds", bound)]);
    if crate::stories::model_list() {
        value["world_settings"]["llm"]["providers"][0]["keep"] = serde_json::json!(["*"]);
        value["world_settings"]["llm"]["providers"][0]["endpoint"] =
            value["world_settings"]["llm"]["endpoints"][0]["name"].clone();
    }
    value
}
fn copy_chat_authority(document: &documents::Configuration) -> jig_domain_people::Authority {
    let llm = jig_protocol_config::Llm { endpoints: Box::new([]), models: Box::new([]), providers: Box::new([]) };
    let result_bytes = u32::try_from(document.jig_value("tasks.result_bytes")).expect("result bytes");
    let defaults = temper_service::stock::defaults(&llm, result_bytes);
    let policy = &defaults.policies.get(&1).expect("stock policy").policy;
    let owner = policy.roles.iter().find(|role| role.number == jig_domain_people::Role::Owner.number()).expect("owner");
    let mut authority = jig_domain_core::authority_to_people(&owner.authority).expect("stock owner authority");
    authority.models = None;
    authority
}

#[test]
fn copy_chat_fixture_fits_the_opening_member_at_its_bound() {
    use jig_domain_people as people;
    const WORDS: &[u8] = b"Hello";
    crate::stories::set(crate::world::Story::CopyChat { words: WORDS, read_then_wait: false });
    let document = world_document();
    let member = people::Member {
        charter: None,
        recipe: None,
        recipes: None,
        executor: people::TaskExecutor::Agent { charter: u32::from(documents::CHARTER_NUMBER) },
        words: WORDS.into(),
        parameters: Box::new([people::Parameter::Resource {
            name: 1,
            connector: FORGE_CONNECTOR,
            resource: temper_engine_domain_forge::tag(1, REPOSITORY),
        }]),
        inputs: Box::default(),
        contract: people::Contract::Report { words: 128 },
        authority: copy_chat_authority(&document),
        budget: people::Budget::Named,
        deadline: people::Deadline::Named,
        wake: None,
        dependencies: Box::default(),
        named: Box::default(),
        symbols: Box::new([people::Symbol {
            connector: FORGE_CONNECTOR,
            symbol: temper_engine_domain_forge::COPY_SYMBOL,
        }]),
        tracked: None,
        label: 0,
        flags: people::Flags::PLAIN,
        llm: None,
        cadence: None,
    };
    assert_eq!(document.jig_value("people.amendment_bytes"), people::member_bytes(&member).expect("copy chat payload"));
}

/// Attach the fixture's repository as a home before starting a named way.
pub(crate) fn adopt_home() -> [crate::ctl::Command; 3] {
    use crate::ctl::Command;
    [
        Command::new(&[
            b"forge",
            b"connect",
            b"forgejo-admin",
            b"/setup/admin.token",
            b"--api",
            b"127.0.0.1:3000",
            b"--git",
            b"http://127.0.0.1:3000",
            b"--key",
            b"work-forge",
        ]),
        Command::new(&[b"forge", b"list", b"--until", b"connected:1"]),
        Command::new(&[
            b"repository",
            b"adopt",
            b"--project",
            b"1",
            b"--owner",
            b"acme",
            b"--name",
            b"app",
            b"--landing",
            b"main",
            b"--key",
            b"work-home",
        ]),
    ]
}
pub(crate) fn files() -> temper_service::settings::Files {
    let mut files = documents::files();
    crate::push::files(&mut files);
    if crate::stories::held_change() && crate::stories::first_start() {
        files
            .entries
            .push((b"forge-1/admin_token".as_slice().into(), Secret::new(crate::restart_control::ADMIN_TOKEN.into())))
            .expect("fixture handover");
    }
    files
}
pub(crate) fn seeds() -> temper_service::settings::Seeds {
    let seed = channel::seeds();
    temper_service::settings::Seeds {
        deployment: seed.deployment,
        seed: seed.seed,
        crypto: seed.crypto,
        installation: seed.installation,
        first_link: temper_service::settings::FirstLink::Drawn,
        link_secret: None,
        local_secret: None,
    }
}
pub(crate) fn provider() -> skein_fake_peers::llm::Peer {
    use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
    scripted_provider(Box::new([Script {
        pace: None,
        cue: Box::default(),
        turns: Box::new([Turn {
            lines: Box::new([
                Line::Text { text: ANSWER.into() },
                Line::Call {
                    name: b"finish".as_slice().into(),
                    arguments: br#"{"form":"report","text":"World answer","fields":{}}"#.as_slice().into(),
                },
            ]),
            finish: Finish::ToolCalls,
            tokens: 1,
        }]),
    }]))
}
pub(crate) fn read_then_wait_provider() -> skein_fake_peers::llm::Peer {
    read_then_wait(None)
}
pub(crate) fn read_then_wait(hold: Option<&[u8]>) -> skein_fake_peers::llm::Peer {
    use skein_fake_llm_domain::api::{Finish, Line, Piece, Script, Turn};
    let answer = match hold {
        None => Line::Text { text: ANSWER.into() },
        Some(name) => Line::Pieces { pieces: Box::new([Piece { text: ANSWER.into(), hold: Some(name.into()) }]) },
    };
    scripted_provider(Box::new([Script {
        pace: None,
        cue: Box::default(),
        turns: Box::new([
            Turn {
                lines: Box::new([Line::Call {
                    name: b"read".as_slice().into(),
                    arguments: br#"{"path":"README.md"}"#.as_slice().into(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([
                    answer,
                    Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() },
                ]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
        ]),
    }]))
}
/// Temper's flat host schemas and a mounted workspace fit this fake's request.
pub(crate) fn scripted_provider(scripts: Box<[skein_fake_llm_domain::api::Script]>) -> skein_fake_peers::llm::Peer {
    let mut peer = fakes::scripted_provider(scripts, 17);
    if crate::stories::model_list() {
        peer.set_list(Some(br#"{"data":[{"id":"fake"},{"id":"gpt-future"}]}"#.as_slice().into()), None);
    }
    peer
}
/// Adoption defaults do not vary with a seed or a deployment phase.
pub(crate) fn adoption_given() -> temper_service::stock::Given {
    use temper_service::stock::Given;
    static GIVEN: std::sync::OnceLock<Given> = std::sync::OnceLock::new();
    match GIVEN.get_or_init(|| crate::stories::given(&document())) {
        Given::Stock => Given::Stock,
        Given::Running { given, providers, fixed } => given.with_providers(providers.clone(), fixed.clone()),
        Given::Own { jig, forge } => {
            let mut policies = skein_lib::Map::with_capacity(jig.policies.capacity());
            for (number, policy) in &jig.policies {
                policies.insert(*number, policy.clone()).expect("adoption policies");
            }
            Given::Own {
                jig: jig_domain_core::settings::Defaults {
                    brought: jig.brought.clone(),
                    limits: jig.limits.clone(),
                    providers: jig.providers.clone(),
                    workers: Box::new([]),
                    charters: jig.charters.clone(),
                    templates: jig.templates.clone(),
                    policies,
                    rules: jig.rules.clone(),
                    models: jig.models.clone(),
                },
                forge: forge.clone(),
            }
        }
    }
}
/// The adoption story has the same codec bounds across seeds, cuts and cold starts.
pub(crate) fn adoption_codec() -> jig_protocol_store::codec::View {
    static CODEC: std::sync::OnceLock<jig_protocol_store::codec::View> = std::sync::OnceLock::new();
    *CODEC.get_or_init(codec)
}
pub(crate) fn codec() -> jig_protocol_store::codec::View {
    let limits = jig_test_service_limits(&engine().limits);
    jig_protocol_store::codec::limits(&limits.root.engine).expect("codec")
}
/// The configured models' names the people records name models by (jig's protocol/store/records.md, 1).
pub(crate) fn store_names() -> &'static [jig_domain_core::settings::ModelName] {
    static NAMES: std::sync::OnceLock<Box<[jig_domain_core::settings::ModelName]>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| jig_protocol_store::codec::names(&engine().llm.models()))
}
fn engine() -> jig_protocol_config::Engine {
    let configuration = document();
    let bytes = serde_json::to_vec(&configuration).expect("fixture document");
    let size = u32::try_from(bytes.len()).expect("fixture document");
    let doc = jig_protocol_config::document(
        &bytes,
        &jig_protocol_config::DocumentLimits { bytes: size, tokens: size, depth: 32 },
    )
    .expect("document");
    temper_engine_service::startup::engine_over(
        &doc,
        doc.member(0, b"engine").expect("engine"),
        &jig_protocol_config::Directories::working(),
        &crate::stories::given(&configuration),
        &mut configuration.jig.clone(),
    )
    .expect("engine")
}
fn jig_test_service_limits(overrides: &jig_protocol_config::Limits) -> jig_test_service::limits::Limits {
    jig_test_service::limits::small(overrides)
}

/// Provision a deployment source through the native client before each fresh story.
pub(crate) fn account_steps() -> Box<[skein_fake_person::Step<temper_client_domain::Address>]> {
    use skein_fake_person::{Find, Step};
    use skein_ui::Role;
    Box::new([
        Step::Go { address: temper_client_domain::Address::ConnectModel { way: None } },
        Step::See { find: Find::named(Role::Link, b"Use deployment accounts"), within: PERSON_WAIT },
        Step::Press { find: Find::named(Role::Link, b"Use deployment accounts") },
        Step::Press { find: Find::named(Role::Link, b"Add key") },
        Step::Type { find: Find::named(Role::TextField, b"Key (pasted once)"), words: documents::KEY.into() },
        Step::Press { find: Find::named(Role::Button, b"Add key") },
        Step::See { find: Find::text(b"Added your"), within: PERSON_WAIT },
    ])
}

pub mod core_after_project;
pub mod ctl_chat;
