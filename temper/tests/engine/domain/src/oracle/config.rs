//! Fixture-owned restart configuration (temper/docs/design/domain/root.md, 11).
use jig_domain_core as core;
use temper_engine_domain as engine;

/// Own the fixture's settings tables without rebuilding stock or sharing mutable state.
#[must_use]
pub fn copy_defaults(defaults: &core::settings::Defaults) -> core::settings::Defaults {
    defaults.clone()
}

/// Copy startup inputs before the domain consumes them; no state is read from the domain.
#[must_use]
pub fn copy(config: &engine::Config) -> engine::Config {
    let c = &config.core;
    let s = &c.settings;
    let mut kinds_stock = config.kinds_stock.clone();
    size_landing_stock(&mut kinds_stock);
    engine::Config {
        host_part: config.host_part,
        kinds_stock,
        period_span: config.period_span,
        core: core::Config {
            fixed_providers: c.fixed_providers.clone(),
            parts: config.core.parts.clone(),
            jobs: c.jobs.clone(),
            charter_capabilities: None,
            charter_room: None,
            charter_admission: None,
            budgets: config.core.budgets,
            kept_starts: Box::new([]),
            procedure_takes: Box::new([]),
            person_answers: false,
            answering_charters: Box::new([]),
            deployment: c.deployment,
            seed: c.seed,
            build: c.build.clone(),
            workers_in_process: c.workers_in_process,
            own_worker: c.own_worker,
            hub_turns: c.hub_turns,
            owners: c.owners.clone(),
            grants: c.grants.clone(),
            kinds: c.kinds.clone(),
            defaults: copy_defaults(&c.defaults),
            settings: core::Settings {
                agent_kind_marks: s.agent_kind_marks.clone(),
                private_tools: s.private_tools.clone(),
                endpoints: s.endpoints.clone(),
                deployment_provider: s.deployment_provider,
                models: s.models.clone(),
                resume_bytes: s.resume_bytes,
                tail_bytes: s.tail_bytes,
                tools: s.tools,
                llm_providers: s.llm_providers.clone(),
                key_bytes: s.key_bytes,
                redirect_bytes: s.redirect_bytes,
            },
            reserved: &[],
            seed_projects: c
                .seed_projects
                .iter()
                .map(|p| core::SeedProject { number: p.number, name: p.name.clone(), policy: p.policy.clone() })
                .collect(),
            connectors: c.connectors.clone(),
        },
        landing_held: config.landing_held,
        forge: config.forge.clone(),
        identities: config.identities.clone(),
        forges: config.forges.clone(),
        under_box: config.under_box,
        machine: config.machine.clone(),
        playground: config.playground.clone(),
    }
}

/// Typed settings that a world stores as its start's defaults.
pub fn set_landing(config: &mut engine::Config, project: u32, landing: temper_landing_fixtures::ProjectLanding) {
    use temper_engine_domain_forge::settings as s;
    let (landing, gates) = landing.values();
    let mut stock: Vec<_> =
        config.kinds_stock.iter().filter(|v| v.scope != project || (v.kind != 4 && v.kind != 5)).cloned().collect();
    for (kind, value) in [(4, s::Value::Landing(landing)), (5, s::Value::Gates(gates))] {
        stock.push(s::Stock {
            kind,
            scope: project,
            number: 1,
            value: s::SizedValue { size: temper_engine_smith::kinds::size(&value), value },
        });
    }
    config.kinds_stock = stock.into_boxed_slice();
}
/// Size the editable fixture defaults from their final values before opening a root.
pub fn size_landing_stock(stock: &mut [temper_engine_domain_forge::settings::Stock]) {
    for item in stock {
        if item.kind == 4 || item.kind == 5 {
            item.value.size = temper_engine_smith::kinds::size(&item.value.value);
        }
    }
}

pub fn landing(config: &mut engine::Config, project: u32) -> &mut temper_engine_domain_forge::settings::ProjectLanding {
    use temper_engine_domain_forge::settings as s;
    let index = config.kinds_stock.iter().position(|v| v.kind == 4 && v.scope == project);
    let index = index.unwrap_or_else(|| {
        let mut stock = config.kinds_stock.to_vec();
        let value = s::Value::Landing(s::ProjectLanding::default());
        stock.push(s::Stock {
            kind: 4,
            scope: project,
            number: 1,
            value: s::SizedValue { size: temper_engine_smith::kinds::size(&value), value },
        });
        config.kinds_stock = stock.into_boxed_slice();
        config.kinds_stock.len() - 1
    });
    let s::Value::Landing(value) = &mut config.kinds_stock[index].value.value else { panic!("kind 4 landing") };
    value
}
