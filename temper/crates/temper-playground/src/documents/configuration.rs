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
impl Configuration {
    #[must_use]
    pub fn stock(document: Value) -> Self {
        let stock = limits::stock();
        let (jig, limits) = limits::base(stock.live_goals, stock.tool_payload, temper_service_core::derived::STOCK)
            .expect("stock limits");
        let mut world = Self {
            document,
            forge: super::FORGE,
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
        let mut world =
            Self { document, forge: super::FORGE, jig, limits: own, workspaces_given, operations_given, jig_given };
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

/// The retained figures of story A, supplied typed beside its document.
#[must_use]
pub fn story_a(document: Value) -> Configuration {
    let (charters, executors) = super::stock_counts::stock_counts();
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
