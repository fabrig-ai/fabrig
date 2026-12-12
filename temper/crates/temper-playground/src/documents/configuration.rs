//! A composition's document and typed figures (configuration/limit-settings.md, 8).
use serde_json::Value;
use temper_service::limits;

/// Only the document serializes; the figures cross the in-process start typed.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(transparent)]
pub struct Configuration {
    pub document: Value,
    /// The composition's forge address, carried in-process with its start.
    #[serde(skip)]
    pub forge: core::net::SocketAddr,
    /// A selected story and its local scripted provider, never serialized into deployment bytes.
    #[serde(skip)]
    pub demo: Option<temper_service::settings::Demo>,
    #[serde(skip)]
    pub(crate) git_route: Option<skein_fake_forge_http::git::Limits>,
    #[serde(skip)]
    pub(crate) agent: Option<HostedAgent>,
    #[serde(skip)]
    pub jig: jig_protocol_config::Limits,
    #[serde(skip)]
    pub limits: limits::Limits,
    #[serde(skip)]
    workspaces_given: bool,
    #[serde(skip)]
    operations_given: bool,
    #[serde(skip)]
    jig_given: Vec<String>,
}
/// The browser supplies the same declaration to the worker and its hosted agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HostedAgent {
    pub profile: smith_agent_service::profile::Profile,
    pub address: core::net::SocketAddr,
    pub longest_reply: skein_lib::Duration,
}
impl HostedAgent {
    pub fn configuration(self) -> smith_agent_service::Config {
        let mut configuration = super::agent_configuration_at(&self.profile, self.address);
        // The laid transcript and the worker resolve the same scripted endpoint.
        configuration.channel_endpoints = super::channel::endpoints(b"demo");
        let [endpoint] = configuration.domain.limits.as_mut() else { unreachable!("one scripted endpoint") };
        // Leave time for the simulated connection and framing beyond the script's delay.
        endpoint.head = endpoint.head.max(self.longest_reply.saturating_add(skein_lib::Duration::from_secs(1)));
        configuration
    }

    pub fn settings(self) -> temper_service::settings::Agent {
        let configuration = self.configuration();
        let mut agent = super::agent_from_configuration(&self.profile, &configuration);
        agent.bounds.message_bytes = WHITEBOARD_MESSAGE_BYTES;
        agent.bounds.inbox = WHITEBOARD_INBOX;
        agent
    }
}
impl Configuration {
    #[must_use]
    pub fn stock(document: Value) -> Self {
        Self::with_live_goals(document, temper_service_core::derived::LIVE_GOALS)
    }

    fn with_live_goals(document: Value, live_goals: u32) -> Self {
        let (jig, limits) = limits::base(
            live_goals,
            temper_service_core::derived::TOOL_PAYLOAD_FLOOR,
            temper_service_core::derived::STOCK,
        )
        .expect("world's stock-derived limits");
        let mut world = Self {
            document,
            forge: super::FORGE,
            demo: None,
            git_route: None,
            agent: None,
            jig,
            limits,
            workspaces_given: false,
            operations_given: false,
            jig_given: Vec::new(),
        };
        world.derive_places();
        world
    }
    /// Import a jig world's figures before its document becomes temper's.
    #[must_use]
    pub fn from_jig(document: Value) -> Self {
        let base = Self::stock(Value::Null);
        Self::from_jig_over(document, &base.jig, &base.limits)
    }
    #[must_use]
    pub fn from_jig_over(mut document: Value, base: &jig_protocol_config::Limits, limits: &limits::Limits) -> Self {
        let mut jig = *base;
        let mut own = *limits;
        let mut jig_given = Vec::new();
        if let Some(engine) = document.get_mut("engine").and_then(Value::as_object_mut) {
            if let Some(value) = engine.remove("limits") {
                for (name, value) in value["overrides"].as_object().expect("jig fixture overrides") {
                    // Watch rooms are derived from streams in temper.
                    if name == "views.watchers" || name == "views.watchers_per_party" {
                        continue;
                    }
                    jig_protocol_config::overrides::apply(
                        &mut jig,
                        name.as_bytes(),
                        value.as_u64().expect("jig fixture figure"),
                    )
                    .expect("jig fixture limit");
                    jig_given.push(name.clone());
                }
            }
            if let Some(memory) = engine.remove("memory_bytes") {
                own.root.transcript_memory = memory.as_u64().expect("jig fixture budget");
            }
        }
        let mut workspaces_given = false;
        let mut operations_given = false;
        if document.get("engine").is_some()
            && let Some(application) = document.get_mut("application").and_then(Value::as_object_mut)
            && let Some(value) = application.remove("limits")
        {
            for (name, value) in value["overrides"].as_object().expect("temper fixture overrides") {
                workspaces_given |= name == "checkout.workspaces";
                operations_given |= name == "git_component.operations";
                limits::apply(&mut own, name.as_bytes(), value.as_u64().expect("temper fixture figure"))
                    .expect("temper fixture limit");
            }
        }
        if let Some(workers) = document.get_mut("workers").and_then(Value::as_array_mut) {
            for worker in workers {
                for member in ["memory_bytes", "limits", "agent"] {
                    worker.as_object_mut().expect("fixture worker").remove(member);
                }
            }
        }
        let mut world = Self {
            document,
            forge: super::FORGE,
            demo: None,
            git_route: None,
            agent: None,
            jig,
            limits: own,
            workspaces_given,
            operations_given,
            jig_given,
        };
        world.resolve_jig();
        world.derive_places();
        world
    }
    #[must_use]
    pub fn jig_limits_document(&self) -> Value {
        let mut values = serde_json::Map::new();
        for name in &self.jig_given {
            values.insert(name.clone(), Value::from(self.jig_value(name)));
        }
        serde_json::json!({"overrides":values})
    }
    #[must_use]
    pub fn jig_value(&self, name: &str) -> u64 {
        (jig_protocol_config::names::find(name.as_bytes()).expect("jig figure").value)(&self.jig)
    }
    #[must_use]
    pub fn temper_value(&self, name: &str) -> u64 {
        (limits::find(name.as_bytes()).expect("temper figure").value)(&self.limits)
    }
    pub fn jig_over(&mut self, name: impl AsRef<str>, value: impl TryInto<u64>) {
        let value = value.try_into().unwrap_or_else(|_| panic!("world's jig figure"));
        self.give_jig(name.as_ref(), value);
        self.resolve_jig();
    }
    /// Jig figures given in order and resolved once, for a list that reads no
    /// figure between them: each resolution checks every family's codec bounds.
    pub fn jig_over_all<'a>(&mut self, figures: impl IntoIterator<Item = (&'a str, u64)>) {
        for (name, value) in figures {
            self.give_jig(name, value);
        }
        self.resolve_jig();
    }
    fn give_jig(&mut self, name: &str, value: u64) {
        jig_protocol_config::overrides::apply(&mut self.jig, name.as_bytes(), value).expect("world's jig limit");
        if !self.jig_given.iter().any(|given| given == name) {
            self.jig_given.push(name.to_owned());
        }
    }
    fn resolve_jig(&mut self) {
        self.jig_given.sort();
        let rows: Vec<_> = self
            .jig_given
            .iter()
            .map(|name| jig_domain_core::settings::Override {
                name: name.as_bytes().into(),
                value: (jig_protocol_config::names::find(name.as_bytes()).expect("known world figure").value)(
                    &self.jig,
                ),
                reason: b"world figure".as_slice().into(),
            })
            .collect();
        if let Ok(jig) = jig_protocol_config::overrides::with_overrides(&self.jig, &rows) {
            self.jig = jig;
        }
    }
    pub fn temper_over(&mut self, name: impl AsRef<str>, value: impl TryInto<u64>) {
        let value = value.try_into().unwrap_or_else(|_| panic!("world's temper figure"));
        let name = name.as_ref();
        self.workspaces_given |= name == "checkout.workspaces";
        self.operations_given |= name == "git_component.operations";
        limits::apply(&mut self.limits, name.as_bytes(), value).expect("world's temper limit");
    }
    /// A hosted world's engine supplies the same hub bounds as its current agent.
    pub fn agent_bounds(&mut self, agent: &temper_service::settings::Agent) {
        self.jig_over(
            "core.call_answer_bytes",
            self.jig.core.call_answer_bytes.max(agent.tool_payload).max(agent.limits.bodies.host_ask_input),
        );
        self.jig_over("hub.accounts", agent.host_limits.accounts);
        self.jig_over("hub.run_calls", agent.host_limits.calls);
        self.jig_over("hub.inbox", self.jig.hub.inbox.max(agent.bounds.inbox));
        self.jig_over("hub.event_bytes", agent.bounds.message_bytes);
        super::turn_bounds::apply(self, agent.limits.bodies.turn_body);
    }
    /// Reset carrier figures to the stock derivation before a world's agent-specific turn.
    pub fn use_stock_carriers(&mut self) {
        let sources = temper_service_core::derived::STOCK.with_payload(self.limits.tool_payload);
        temper_service_core::derived::engine(&mut self.jig, sources).expect("world carriers");
        limits::derive(&mut self.limits, sources).expect("world carriers");
    }
    /// A world's unoverridden places follow its worker's slots, as at a start.
    pub fn derive_places(&mut self) {
        if let Some(slots) = self.document.pointer("/workers/0/slots").and_then(Value::as_u64) {
            if !self.workspaces_given {
                self.limits.checkout.workspaces = u32::try_from(slots).expect("worker slots");
            }
            if !self.operations_given {
                self.limits.git_component.operations = self.limits.checkout.workspaces;
            }
        }
    }
}
impl core::ops::Deref for Configuration {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.document
    }
}
impl core::ops::DerefMut for Configuration {
    fn deref_mut(&mut self) -> &mut Value {
        &mut self.document
    }
}

const WHITEBOARD_INBOX: u32 = 24;
const WHITEBOARD_MESSAGE_BYTES: u32 = 8 << 10;

/// Whiteboard's limits, sized for its laid arrival and both tours (temper/docs/design/playground.md, 8).
#[must_use]
pub(crate) fn whiteboard(
    document: Value,
    address: core::net::SocketAddr,
    longest_reply: skein_lib::Duration,
) -> Configuration {
    // Goal and change pairs from two ready milestone goals plus cursor and
    // translations can overlap with a brief; retain the earlier rows too.
    let mut world = Configuration::with_live_goals(document, 12);
    world.git_route = Some(whiteboard_forge_wire(world.limits.checkout.workspaces).git());
    world.jig_over_all([
        // 18 pieces, six chats, the Triager, and each piece's inner change,
        // producers, reviewers, landings, repairs and Home status work.
        ("tasks.tasks", 128),
        ("tasks.exemptions", 128),
        ("tasks.project_tasks", 128),
        ("tasks.tree_tasks", 128),
        ("tasks.delegates", 32),
        ("people.inbox_tasks", 256),
        ("people.operations", 33),
        // Offline has five goals; comments has four. Branch plus join inputs
        // fit even with the two predecessors of the offline question.
        ("tasks.batch", 8),
        ("tasks.batch_bytes", 1 << 20),
        ("tasks.dependencies", 8),
        ("tasks.message_bytes", u64::from(WHITEBOARD_MESSAGE_BYTES)),
        ("tasks.result_bytes", u64::from(WHITEBOARD_MESSAGE_BYTES)),
        ("tasks.run_inbox", u64::from(WHITEBOARD_INBOX)),
        ("notes.scopes", 64),
        ("notes.party_bytes", 256),
        ("brief.brief_bytes", 32 << 10),
        ("core.run_bytes", 64 << 10),
    ]);
    world.temper_over("forge.client.entries", 8);
    // Arrival debits 607 calls in its busiest 10 s window; leave room for paced tours.
    world.temper_over("forge.client.rate", 800);
    // The durable writes in a landing include both the change and its goal;
    // the recent Changes document and landing log should not discard history.
    for (name, value) in [
        ("forge.entries", 8_u64),
        ("forge.issues", 8),
        ("root.brief.briefs", 8),
        ("forge.brief_sections", 8 * 10 * 2),
        ("root.loads.loads", 8),
        ("forge.changes_landed", 32),
        ("forge.landings_kept", 32),
    ] {
        world.temper_over(name, value);
    }
    let mut profile = super::agent_profile();
    // The pair and repair scripts can read or write several files in one reply.
    profile.declared.calls_per_response = 4;
    profile.declared.tool_payload = 12 << 10;
    let agent = HostedAgent { profile, address, longest_reply };
    world.agent = Some(agent);
    let journal = world.limits.root.journal.transcript_bytes;
    world.agent_bounds(&agent.settings());
    // The journal also admits complete wrapped task rows, not just turns.
    world.limits.root.journal.transcript_bytes = world.limits.root.journal.transcript_bytes.max(journal);
    // Leave room for slot-counted rows on native replay and for several turns
    // in the read prefix and in a visitor's transcript read.
    let loads = world.limits.root.loads;
    world.temper_over("root.loads.bytes", 2 * u64::from(loads.bytes));
    world.temper_over("root.loads.reply_bytes", 2 * u64::from(loads.reply_bytes));
    world.temper_over("root.loads.read_bytes", 8 * u64::from(loads.transcript_bytes));
    world
}

/// The HTTP peer and its hosted Git client must admit the same arrays. The
/// largest file union alone has 64 paths; Git also returns object ancestry.
pub(crate) fn whiteboard_forge_wire(workspaces: u32) -> skein_fake_forge_forgejo::Limits {
    let mut wire = temper_fake::forge::git_limits();
    wire.connections = workspaces.checked_add(2).expect("Git workspaces beside two forge API calls");
    wire.calls = wire.connections;
    wire.documents.inner = 256;
    wire
}

/// The retained figures of story A, supplied typed beside its document.
#[must_use]
pub fn story_a(document: Value) -> Configuration {
    let (charters, executors) = temper_service::stock::counts();
    let mut world = Configuration::stock(document);
    world.limits.root.transcript_memory = 1_152_921_504_606_846_976_u64;
    world.jig_over_all([
        ("authority.executors", executors),
        ("authority.grants", 16_u64),
        ("authority.projects", 2_u64),
        ("authority.segments", 8_u64),
        ("brief.briefs", 1_u64),
        ("brief.sections", 8_u64),
        ("core.call_answer_bytes", 2048_u64),
        ("core.load_bytes", 8192_u64),
        ("core.load_slots", 8_u64),
        ("core.policy_bytes", 8192_u64),
        ("core.resume_bytes", 998_048_u64),
        ("core.run_bytes", 32_768_u64),
        ("core.templates", 7_u64),
        ("documents.chips", 1_u64),
        ("documents.lines", 12_u64),
        ("documents.rows", 2_u64),
        ("documents.text_bytes", 128_u64),
        ("fleet.attempts", 1_u64),
        ("fleet.calls", 1_u64),
        ("fleet.turns", 8_u64),
        ("hub.transcript_bytes", 3_992_192_u64),
        ("hub.turn_bytes", 998_044_u64),
        ("hub.turn_queue_bytes", 7_984_352_u64),
        ("notes.entries_per_scope", 2_u64),
        ("notes.party_entries", 2_u64),
        ("notes.recalled", 2_u64),
        ("notes.scopes", 32_u64),
        // A Create owns the person’s words and the stock policy’s full authority.
        ("people.amendment_bytes", 2048_u64),
        ("people.holdings", 2_u64),
        ("people.inbox_tasks", 8_u64),
        ("people.operations", 2_u64),
        ("people.pending", 5_u64),
        ("people.people", 1_u64),
        ("people.projects", 2_u64),
        ("people.sign_ins", 2_u64),
        ("people.waiters", 2_u64),
        ("people.words", 512_u64),
        ("tasks.authority_bytes", 75_u64),
        ("tasks.authority_grants", 15_u64),
        ("tasks.batch", 1_u64),
        ("tasks.charter_documents", 0_u64),
        ("tasks.charters", charters),
        ("tasks.delegates", 1_u64),
        ("tasks.dependencies", 2_u64),
        ("tasks.executor_kinds", executors),
        ("tasks.exemptions", 2_u64),
        ("tasks.funders", 4_u64),
        ("tasks.hold_bytes", 256_u64),
        ("tasks.message_bytes", 512_u64),
        ("tasks.project_goals", 1_u64),
        ("tasks.project_tasks", 4_u64),
        ("tasks.parameters", 5_u64),
        ("tasks.contract_choices", 2_u64),
        ("tasks.result_bytes", 128_u64),
        ("tasks.spec_bytes", 2048_u64),
        ("tasks.tasks", 4_u64),
        ("tasks.tree_tasks", 6_u64),
        ("views.runs", 1_u64),
        ("views.text_bytes", 1024_u64),
        ("tasks.inbox_bytes", 4096_u64),
        ("tasks.run_inbox", 8_u64),
    ]);
    world.temper_over("checkout.message_bytes", 4096_u64);
    world.temper_over("checkout.name_bytes", 256_u64);
    world.temper_over("checkout.repositories", 2_u64);
    world.temper_over("forge.name_bytes", 64_u64);
    world.temper_over("forge.resources_per_task", 3_u64);
    world.temper_over("git_component.stdout_bytes", 131_072_u64);
    world.temper_over("root.journal.transcript_bytes", 998_048_u64);
    world.temper_over("root.loads.bytes", 998_292_u64);
    world.temper_over("root.loads.read_bytes", 1_996_088_u64);
    world.temper_over("root.loads.reply_bytes", 998_292_u64);
    world.temper_over("root.loads.transcript_bytes", 998_044_u64);
    world.temper_over("forge.client.answer_bytes", 65_536_u64);
    world.temper_over("forge.client.op_bytes", 512_u64);
    world.temper_over("forge_component.body_bytes", 16_384_u64);
    world.agent_bounds(&super::agent());
    world.derive_places();
    world
}
