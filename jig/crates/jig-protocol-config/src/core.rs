//! Core startup values from the checked engine part (protocol/configuration-engine.md, 1, and protocol/configuration.md, 7).
use crate::{Address, Engine, ProviderKind};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as domain;
use jig_domain_core_vocabulary::accounts;
use skein_io::Addr;
use skein_lib::{List, Map};

/// Build the core's values after startup reads `files` and replaces each charter's
/// `policy.instructions` file name with its bounded contents. No file is read here.
#[must_use]
pub fn core(engine: &Engine, deployment: [u8; 16], seed: u64) -> domain::Config {
    let limits = &engine.limits.core;
    let mut seed_projects = List::with_capacity(limits.authority.projects);
    for project in &engine.projects {
        seed_projects
            .push(domain::SeedProject {
                number: project.number,
                name: project.name.clone(),
                policy: domain::ConfiguredPolicy {
                    name: None,
                    policy: project.policy.clone(),
                    permissions: project.roles.clone(),
                    templates: project.templates.clone(),
                },
            })
            .expect("checked seed project count");
    }
    let mut deployment_provider = None;
    for provider in &engine.providers {
        match provider.kind {
            ProviderKind::Deployment => deployment_provider = Some(provider.number),
            ProviderKind::Link | ProviderKind::Application => {}
        }
    }
    let mut llm_providers =
        List::with_capacity(u32::try_from(engine.llm.providers.len()).expect("checked providers fit u32"));
    for provider in &engine.llm.providers {
        let offers = accounts::Offers {
            sign_in: provider.sign_in.is_some(),
            key: provider.keys,
            programs: provider.programs.clone(),
        };
        let value = accounts::Provider {
            number: provider.number,
            name: provider.name.clone(),
            signed_in_plan: provider.signed_in_plan,
            manage_usage: provider.manage_usage.clone(),
            offers,
            list: provider.list.clone(),
        };
        llm_providers.push(value).expect("one per configured provider");
    }
    domain::Config {
        budgets: jig_domain_core_vocabulary::settings::Budgets::On,
        parts: Box::new([]),
        jobs: Box::new([]),
        charter_capabilities: None,
        charter_room: None,
        charter_admission: None,
        kept_starts: Box::new([]),
        procedure_takes: Box::new([]),
        person_answers: false,
        answering_charters: Box::new([]),
        deployment,
        seed: engine.deployment.seed.unwrap_or(seed),
        build: Box::from(""),
        workers_in_process: has_in_process_worker(engine),
        own_worker: None,
        hub_turns: engine.limits.hub.turns,
        owners: engine.owners.clone(),
        grants: engine.acts.clone(),
        kinds: Box::default(),
        fixed_providers: engine.fixed_llm_providers.clone(),
        defaults: domain::settings::Defaults {
            brought: engine.brought.clone(),
            limits: Box::default(),
            providers: match &engine.provider_defaults {
                Some(values) => values.clone(),
                None => crate::llm::provider_values(&engine.llm),
            },
            workers: Box::new([]),
            models: engine.llm.models.clone(),
            charters: engine.charters.clone(),
            templates: engine.templates.clone(),
            policies: configured_policies(engine),
            rules: engine.rules.clone(),
        },
        settings: domain::Settings {
            endpoints: endpoints(engine),
            agent_kind_marks: engine.agent_kind_marks.clone().unwrap_or_default(),
            agent_run_names: Box::new([]),
            deployment_provider: deployment_provider.expect("one checked deployment provider"),
            models: engine.llm.models(),
            resume_bytes: limits.resume_bytes,
            tail_bytes: limits.brief_core_budgets.tail,
            private_tools: Box::new([]),
            tools: domain::ToolFamilies::JIG,
            redirect_bytes: engine.limits.driver.client.uri_bytes,
            key_bytes: engine
                .limits
                .driver
                .client
                .document
                .token_bytes
                .min(engine.limits.clients.wire.keyed_value_some),
            llm_providers: accounts::Providers { providers: llm_providers.into_boxed() },
        },
        reserved: engine.reserved,
        seed_projects: seed_projects.into_boxed(),
        connectors: engine.connectors.clone(),
    }
}

fn has_in_process_worker(engine: &Engine) -> bool {
    for address in &engine.hosts.listener {
        match address {
            Address::Addr(Addr::InProcess(_)) => return true,
            Address::Addr(Addr::Ip(_)) | Address::Host { .. } => {}
        }
    }
    false
}

fn configured_policies(engine: &Engine) -> Map<u32, domain::ConfiguredPolicy> {
    let mut policies = Map::with_capacity(engine.limits.core.authority.projects);
    for policy in &engine.policies {
        let previous = policies
            .insert(
                policy.number,
                domain::ConfiguredPolicy {
                    name: policy.name.clone(),
                    policy: policy.policy.clone(),
                    permissions: policy.roles.clone(),
                    templates: policy.templates.clone(),
                },
            )
            .expect("checked configured policy count");
        assert!(previous.is_none(), "checked unique configured policy");
    }
    policies
}

fn endpoints(engine: &Engine) -> Box<[domain::EndpointFacts]> {
    let mut endpoints = List::with_capacity(u32::try_from(engine.llm.endpoints.len()).expect("endpoint count"));
    for endpoint in &engine.llm.endpoints {
        endpoints
            .push(domain::EndpointFacts {
                providers: {
                    let mut numbers =
                        List::with_capacity(u32::try_from(engine.llm.providers.len()).expect("provider count"));
                    for provider in &engine.llm.providers {
                        if provider.endpoint.as_deref() == Some(endpoint.name.as_ref()) {
                            numbers.push(provider.number).expect("provider count");
                        }
                    }
                    numbers.into_boxed()
                },
                direct: {
                    let mut numbers =
                        List::with_capacity(u32::try_from(engine.llm.providers.len()).expect("provider count"));
                    for provider in &engine.llm.providers {
                        if provider.direct.as_deref() == Some(endpoint.name.as_ref()) {
                            numbers.push(provider.number).expect("provider count");
                        }
                    }
                    numbers.into_boxed()
                },
                number: endpoint.number,
                dialect: endpoint.dialect,
                program: endpoint.program.clone(),
            })
            .expect("endpoint count");
    }
    endpoints.into_boxed()
}
